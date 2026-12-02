//! DASP interop: the Rust `DaspSocket` against the original Java one (reference/sedona/lib/
//! sedona.jar), both ways, through the harness `tests/java/DaspInterop.java`.
//!
//! The harness has two roles, and this file implements the same two roles with the Rust
//! port (`rust_server`, `rust_client`).  The client role prints one line per step (bad
//! user, bad password, connect + tuning, 40 request/responses in order, a burst larger than
//! the send window, a burst with dropped first transmissions, an idle period longer than
//! the receive timeout that only keep-alives survive, close by the server, send after
//! close, reconnect, close by the client); the server role prints `CLOSED <cause>` for each
//! session.  Every combination must print the transcript of Java client <-> Java server.
//!
//! Needs `java`/`javac` (21) on PATH: without them, or when the harness does not compile,
//! the Java tests fail (a missing JDK only skips them with `SEDONA_SOX_ALLOW_SKIP=1`).
//! Only ephemeral ports are used, so no VM lock.

mod common;

use sedona::util::user_util;
use sedona_sox::dasp::dasp_const::{DATAGRAM, KEEPALIVE};
use sedona_sox::dasp::{
    DaspAcceptor, DaspOptions, DaspSession, DaspSessionListener, DaspSocket, DaspTestHooks, DaspTestHooksBase,
};
use std::any::Any;
use std::collections::{BTreeSet, HashSet};
use std::io::{BufRead, BufReader};
use std::net::IpAddr;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

type Lines = Arc<Mutex<Vec<String>>>;

fn push(lines: &Lines, s: String) {
    println!("{}", s);
    lines.lock().unwrap().push(s);
}

////////////////////////////////////////////////////////////////
// Java side
////////////////////////////////////////////////////////////////

use common::repo_root;

/// Compile the harness once into a fresh temp dir.
fn harness_classes() -> Result<PathBuf, common::JavacError> {
    static DIR: OnceLock<Result<PathBuf, common::JavacError>> = OnceLock::new();
    DIR.get_or_init(|| {
        let tmp = std::env::var_os("TMPDIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/tmp"));
        let dir = tmp.join(format!("sedona-sox-dasp-interop-{}", std::process::id()));
        let root = repo_root();
        common::javac(
            &dir,
            &root.join("reference/sedona/lib/sedona.jar"),
            &root.join("crates/sedona-sox/tests/java/DaspInterop.java"),
        )?;
        Ok(dir)
    })
    .clone()
}

fn java_cmd(classes: &PathBuf) -> Command {
    let root = repo_root();
    let mut c = Command::new("java");
    c.arg(format!("-Dsedona.home={}", root.join("reference/sedona").display()))
        .arg("-cp")
        .arg(format!("{}:{}", classes.display(), root.join("reference/sedona/lib/sedona.jar").display()))
        .arg("DaspInterop");
    c
}

struct JavaServer {
    child: Child,
    port: i32,
    lines: Lines,
}

impl JavaServer {
    fn start(classes: &PathBuf, mode: &str, drop_every: i32) -> JavaServer {
        let mut child = java_cmd(classes)
            .args(["server", mode, &drop_every.to_string()])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("java");
        let stdout = child.stdout.take().unwrap();
        let lines: Lines = Arc::new(Mutex::new(Vec::new()));
        let (tx, rx) = std::sync::mpsc::channel();
        let l = lines.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(|l| l.ok()) {
                if let Some(p) = line.strip_prefix("PORT ") {
                    let _ = tx.send(p.trim().parse::<i32>().unwrap());
                } else {
                    push(&l, format!("[java server] {}", line));
                }
            }
        });
        let port = rx.recv_timeout(Duration::from_secs(30)).expect("java server port");
        JavaServer { child, port, lines }
    }

    /// Close stdin (the server closes its socket and exits); the CLOSED lines.
    fn stop(mut self) -> Vec<String> {
        drop(self.child.stdin.take());
        let _ = self.child.wait();
        std::thread::sleep(Duration::from_millis(100));
        let v = self.lines.lock().unwrap().clone();
        v.into_iter().map(|l| l.trim_start_matches("[java server] ").to_string()).collect()
    }
}

fn java_client(classes: &PathBuf, port: i32) -> Vec<String> {
    let out = java_cmd(classes).args(["client", &port.to_string()]).output().expect("java");
    let s = String::from_utf8_lossy(&out.stdout).to_string();
    for l in s.lines() {
        println!("[java client] {}", l);
    }
    eprintln!("{}", String::from_utf8_lossy(&out.stderr));
    s.lines().map(|l| l.to_string()).collect()
}

////////////////////////////////////////////////////////////////
// Rust side: the harness's Hooks
////////////////////////////////////////////////////////////////

#[derive(Default)]
struct HooksState {
    drop_every: i32,
    count: i32,
    keep_alives: i32,
    listening: bool,
    drops: HashSet<i32>,
}

struct Hooks {
    base: DaspTestHooksBase,
    server: bool,
    state: Mutex<HooksState>,
    lines: Lines,
}

impl Hooks {
    fn new(drop_every: i32, server: bool, lines: &Lines) -> Arc<Hooks> {
        Arc::new(Hooks {
            base: DaspTestHooksBase::new(),
            server,
            state: Mutex::new(HooksState { drop_every, ..Default::default() }),
            lines: lines.clone(),
        })
    }
    fn keep_alives(&self) -> i32 {
        self.state.lock().unwrap().keep_alives
    }
}

struct PrintClose(Lines);

impl DaspSessionListener for PrintClose {
    fn dasp_session_closed(&self, session: &DaspSession) {
        push(&self.0, format!("CLOSED {}", session.close_cause()));
    }
}

impl DaspTestHooks for Hooks {
    fn hooks_base(&self) -> &DaspTestHooksBase {
        &self.base
    }

    fn receive(&self, msg_type: i32, _seq_num: i32, _msg: &[u8]) -> bool {
        let mut s = self.state.lock().unwrap();
        if msg_type == KEEPALIVE {
            s.keep_alives += 1;
        }
        if self.server && !s.listening {
            if let Some(session) = (self as &dyn DaspTestHooks).session() {
                s.listening = true;
                *session.listener.lock().unwrap() = Some(Arc::new(PrintClose(self.lines.clone())));
            }
        }
        true
    }

    fn send(&self, msg_type: i32, seq_num: i32, _msg: &[u8]) -> bool {
        if msg_type != DATAGRAM {
            return true;
        }
        let mut s = self.state.lock().unwrap();
        if s.drops.contains(&seq_num) {
            return true; // retransmission
        }
        if s.drop_every <= 0 {
            return true;
        }
        s.count += 1;
        if s.count % s.drop_every == 0 {
            s.drops.insert(seq_num);
            return false;
        }
        true
    }
}

fn hooks_of(s: &DaspSession) -> Arc<Hooks> {
    let any: Arc<dyn Any + Send + Sync> = s.test.clone().unwrap();
    any.downcast::<Hooks>().unwrap()
}

////////////////////////////////////////////////////////////////
// Rust server role
////////////////////////////////////////////////////////////////

struct Acceptor {
    drop_every: i32,
    lines: Lines,
}

impl DaspAcceptor for Acceptor {
    fn credentials(&self, u: &str) -> Option<Vec<u8>> {
        (u == "bob").then(|| user_util::credentials("bob", "secret").to_vec())
    }
    fn options(&self) -> DaspOptions {
        let mut o = DaspOptions::new();
        o.put("dasp.receiveTimeout", "3000");
        o.put("dasp.sendRetry", "200");
        o.set_test(Hooks::new(self.drop_every, true, &self.lines));
        o
    }
}

fn echo(s: &DaspSession, payload: &[u8]) {
    let text = String::from_utf8_lossy(payload);
    let r = if text == "close" {
        s.close();
        Ok(())
    } else if text == "ka?" {
        s.send(format!("ka={}", hooks_of(s).keep_alives()).as_bytes())
    } else {
        s.send(payload)
    };
    if let Err(e) = r {
        e.print_stack_trace();
    }
}

struct RustServer {
    sock: Arc<DaspSocket>,
    lines: Lines,
}

impl RustServer {
    fn start(session_mode: bool, drop_every: i32) -> RustServer {
        let lines: Lines = Arc::new(Mutex::new(Vec::new()));
        let acceptor = Arc::new(Acceptor { drop_every, lines: lines.clone() });
        let mode = if session_mode { DaspSocket::SESSION_QUEUING } else { DaspSocket::SOCKET_QUEUING };
        let sock = DaspSocket::open(-1, Some(acceptor), mode).unwrap();
        if !session_mode {
            let s = sock.clone();
            std::thread::spawn(move || loop {
                match s.receive(200) {
                    Ok(Some(m)) => {
                        if let Some(sess) = m.session() {
                            echo(&sess, m.payload());
                        }
                    }
                    Ok(None) => {}
                    Err(e) => {
                        if s.is_closed() {
                            return;
                        }
                        e.print_stack_trace();
                    }
                }
                if s.is_closed() {
                    return;
                }
            });
        } else {
            let s = sock.clone();
            std::thread::spawn(move || {
                let mut seen: Vec<Arc<DaspSession>> = Vec::new();
                while !s.is_closed() {
                    for sess in s.sessions() {
                        if seen.iter().any(|x| Arc::ptr_eq(x, &sess)) {
                            continue;
                        }
                        seen.push(sess.clone());
                        std::thread::spawn(move || {
                            while !sess.is_closed() {
                                match sess.receive(200) {
                                    Ok(Some(m)) => echo(&sess, m.payload()),
                                    Ok(None) => {}
                                    Err(e) => {
                                        if !sess.is_closed() {
                                            e.print_stack_trace();
                                        }
                                    }
                                }
                            }
                        });
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
            });
        }
        RustServer { sock, lines }
    }

    fn port(&self) -> i32 {
        self.sock.port().unwrap()
    }

    fn stop(self) -> Vec<String> {
        self.sock.close();
        std::thread::sleep(Duration::from_millis(100));
        let v = self.lines.lock().unwrap().clone();
        v
    }
}

////////////////////////////////////////////////////////////////
// Rust client role
////////////////////////////////////////////////////////////////

fn client_options(hooks: Arc<Hooks>) -> DaspOptions {
    let mut o = DaspOptions::new();
    o.put("dasp.idealMax", "400");
    o.put("dasp.absMax", "500");
    o.put("dasp.receiveTimeout", "3000");
    o.put("dasp.sendRetry", "200");
    o.set_test(hooks);
    o
}

fn recv(c: &DaspSession, timeout: i64) -> Option<String> {
    c.receive(timeout).unwrap().map(|m| String::from_utf8_lossy(m.payload()).to_string())
}

fn exchange(c: &Arc<DaspSession>, prefix: &str, n: usize, hooks: &Hooks, drop_every: i32) -> String {
    {
        let mut s = hooks.state.lock().unwrap();
        s.drop_every = drop_every;
        s.count = 0;
    }
    let fc = c.clone();
    let p = prefix.to_string();
    let t = std::thread::Builder::new()
        .name("sender".into())
        .spawn(move || -> Result<(), String> {
            for i in 0..n {
                fc.send(format!("{}{}", p, i).as_bytes()).map_err(|e| e.to_java_string())?;
            }
            Ok(())
        })
        .unwrap();
    let mut expected: BTreeSet<String> = (0..n).map(|i| format!("{}{}", prefix, i)).collect();
    let mut got = 0;
    while !expected.is_empty() {
        match recv(c, 10000) {
            None => break,
            Some(r) => {
                if expected.remove(&r) {
                    got += 1;
                }
            }
        }
    }
    let r = t.join().unwrap();
    hooks.state.lock().unwrap().drop_every = 0;
    if let Err(e) = r {
        return format!("FAILED {}", e);
    }
    if expected.is_empty() {
        "ok".into()
    } else {
        format!("FAILED got {}", got)
    }
}

/// The `[xxxx -> yyyy]` ids of `DaspSession.toString` -> `[id -> id]`.
fn mask_ids(s: &str) -> String {
    match (s.find('['), s.find(']')) {
        (Some(a), Some(b)) if b > a => format!("{}[id -> id]{}", &s[..a], &s[b + 1..]),
        _ => s.to_string(),
    }
}

fn rust_client(port: i32) -> Vec<String> {
    let lines: Lines = Arc::new(Mutex::new(Vec::new()));
    let out = |s: String| push(&lines, s);
    let local: IpAddr = "127.0.0.1".parse().unwrap();
    let sock = DaspSocket::open(-1, None, DaspSocket::SESSION_QUEUING).unwrap();

    // bad credentials
    match sock.connect_with(local, port, "x", "y", Some(&client_options(Hooks::new(0, false, &lines)))) {
        Ok(_) => out("BADUSER connected!".into()),
        Err(e) => out(format!("BADUSER {}", e.to_java_string())),
    }
    match sock.connect_with(local, port, "bob", "bad", Some(&client_options(Hooks::new(0, false, &lines)))) {
        Ok(_) => out("BADPASS connected!".into()),
        Err(e) => out(format!("BADPASS {}", e.to_java_string())),
    }

    // connect
    let hooks = Hooks::new(0, false, &lines);
    let c = sock.connect_with(local, port, "bob", "secret", Some(&client_options(hooks.clone()))).unwrap();
    out(mask_ids(&format!(
        "CONNECTED {} closed={} idealMax={} absMax={} receiveTimeout={} remoteReceiveMax={}",
        c,
        c.is_closed(),
        c.ideal_max(),
        c.abs_max(),
        c.receive_timeout(),
        c.remote_receive_max()
    )));

    // request/response, in order
    let mut ok = true;
    for i in 0..40 {
        let s = format!("ping {}", i);
        c.send(s.as_bytes()).unwrap();
        let r = recv(&c, 5000);
        if r.as_deref() != Some(s.as_str()) {
            ok = false;
            out(format!("  INORDER got {:?} for {}", r, s));
        }
    }
    out(format!("INORDER 40 {}", if ok { "ok" } else { "FAILED" }));

    out(format!("BURST 50 {}", exchange(&c, "burst ", 50, &hooks, 0)));
    out(format!("DROPS 30 {}", exchange(&c, "drop ", 30, &hooks, 3)));

    // idle longer than the receive timeout: keep-alives keep the session up
    std::thread::sleep(Duration::from_millis(4500));
    c.send(b"ka?").unwrap();
    let ka = recv(&c, 5000);
    let server_ka = ka.map(|k| k[3..].parse::<i32>().unwrap()).unwrap_or(-1);
    out(format!(
        "IDLE closed={} serverKeepAlives>=3 {} clientKeepAlives>=3 {}",
        c.is_closed(),
        server_ka >= 3,
        hooks.keep_alives() >= 3
    ));

    // the server closes
    c.send(b"close").unwrap();
    for _ in 0..100 {
        if c.is_closed() {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    out(format!("REMOTECLOSE closed={} cause={}", c.is_closed(), c.close_cause()));
    match c.send(b"x") {
        Ok(()) => out("SENDAFTERCLOSE no error!".into()),
        Err(e) => out(format!("SENDAFTERCLOSE {}", e.to_java_string())),
    }

    // the client closes
    let c2 = sock.connect_with(local, port, "bob", "secret", Some(&client_options(Hooks::new(0, false, &lines)))).unwrap();
    c2.send(b"hello").unwrap();
    out(format!("RECONNECT {}", recv(&c2, 5000).unwrap_or_else(|| "null".into())));
    c2.close();
    out(format!("LOCALCLOSE closed={} cause={}", c2.is_closed(), c2.close_cause()));
    std::thread::sleep(Duration::from_millis(300));

    sock.close();
    out(format!("DONE sessions={}", sock.sessions().len()));
    let v = lines.lock().unwrap().clone();
    v
}

////////////////////////////////////////////////////////////////
// Tests
////////////////////////////////////////////////////////////////

const EXPECTED_CLIENT: &[&str] = &[
    "BADUSER sedona.dasp.DaspException: Connection denied  (err=0xe4)",
    "BADPASS sedona.dasp.DaspException: Connection denied  (err=0xe4)",
    "CONNECTED Client [id -> id] closed=false idealMax=400 absMax=500 receiveTimeout=3000 remoteReceiveMax=31",
    "INORDER 40 ok",
    "BURST 50 ok",
    "DROPS 30 ok",
    "IDLE closed=false serverKeepAlives>=3 true clientKeepAlives>=3 true",
    "REMOTECLOSE closed=true cause=remote endpoint sent close (-1)",
    "SENDAFTERCLOSE sedona.dasp.DaspException: DaspSession is closed: remote endpoint sent close (-1)",
    "RECONNECT hello",
    "LOCALCLOSE closed=true cause=close() api",
    "DONE sessions=0",
];

/// The server's CLOSED lines, sorted: the last two race (the server's own close sleeps
/// 50 ms between its two CLOSE messages, the client's reconnect can be quicker).
fn expected_server() -> Vec<String> {
    let mut v: Vec<String> = [
        "CLOSED not authenticated",
        "CLOSED not authenticated",
        "CLOSED close() api",
        "CLOSED remote endpoint sent close (-1)",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    v.sort();
    v
}

fn sorted(mut v: Vec<String>) -> Vec<String> {
    v.sort();
    v
}

fn check(client: Vec<String>, server: Vec<String>) {
    assert_eq!(client, EXPECTED_CLIENT.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    assert_eq!(sorted(server), expected_server());
}

macro_rules! need_java {
    () => {
        match harness_classes() {
            Ok(c) => c,
            Err(e) => {
                e.fail_or_skip();
                return;
            }
        }
    };
}

#[test]
fn java_client_java_server_baseline() {
    let classes = need_java!();
    let server = JavaServer::start(&classes, "socket", 4);
    let client = java_client(&classes, server.port);
    check(client, server.stop());
}

#[test]
fn rust_client_java_server_socket_queuing() {
    let classes = need_java!();
    let server = JavaServer::start(&classes, "socket", 4);
    let client = rust_client(server.port);
    check(client, server.stop());
}

#[test]
fn rust_client_java_server_session_queuing() {
    let classes = need_java!();
    let server = JavaServer::start(&classes, "session", 5);
    let client = rust_client(server.port);
    check(client, server.stop());
}

#[test]
fn java_client_rust_server_socket_queuing() {
    let classes = need_java!();
    let server = RustServer::start(false, 4);
    let client = java_client(&classes, server.port());
    check(client, server.stop());
}

#[test]
fn java_client_rust_server_session_queuing() {
    let classes = need_java!();
    let server = RustServer::start(true, 5);
    let client = java_client(&classes, server.port());
    check(client, server.stop());
}

#[test]
fn rust_client_rust_server() {
    let server = RustServer::start(true, 4);
    let client = rust_client(server.port());
    check(client, server.stop());
}
