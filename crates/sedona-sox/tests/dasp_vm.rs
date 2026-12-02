//! The Rust DASP client against the Rust VM's sox/dasp server (`target/release/svm` running
//! `testdata/golden/scode/platUnix.scode` + `testdata/golden/apps/platUnix.sab`, whose sox
//! service listens on UDP 1876 with user `admin` / empty password).
//!
//! The same client script runs twice, once with the original Java DASP stack
//! (`tests/java/DaspInterop.java vm`) and once with the Rust port, each through a recording
//! UDP proxy in front of the VM.  The printed transcripts must be equal, and so must the
//! datagrams on the wire once the random parts are masked (session ids, sequence numbers
//! relative to each session's first, session and remote ids replaced by the ordinal of
//! their first appearance, nonces, digests).  Keep-alives, whose number and timing are not
//! deterministic, are checked apart for consistency with the rest of the wire (see
//! `check_keep_alives`).
//!
//! Holds the machine-wide VM lock (port 1876).  A missing VM binary or JDK, or a harness
//! that fails to compile or run, fails the test unless `SEDONA_SOX_ALLOW_SKIP=1` is set.

mod common;

use common::{repo_root, svm_binary, VmLock};
use sedona_sox::dasp::dasp_const::{CHALLENGE, HELLO, KEEPALIVE, WELCOME};
use sedona_sox::dasp::{DaspMsg, DaspSocket};
use std::io::{BufRead, BufReader};
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The VM process; killed on drop (also on panic).
struct Vm {
    child: Child,
    dir: PathBuf,
}

impl Vm {
    fn start(svm: &PathBuf) -> Vm {
        let root = repo_root();
        let tmp = std::env::var_os("TMPDIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/tmp"));
        let dir = tmp.join(format!("sedona-sox-dasp-vm-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(root.join("testdata/golden/scode/platUnix.scode"), dir.join("platUnix.scode")).unwrap();
        std::fs::copy(root.join("testdata/golden/apps/platUnix.sab"), dir.join("platUnix.sab")).unwrap();
        let mut child = Command::new(svm)
            .args(["platUnix.scode", "platUnix.sab"])
            .current_dir(&dir)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let stdout = child.stdout.take().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(|l| l.ok()) {
                println!("[s] {}", line);
                if line.contains("[sys::App] running") {
                    let _ = tx.send(());
                }
            }
        });
        let vm = Vm { child, dir };
        rx.recv_timeout(Duration::from_secs(30)).expect("VM did not start");
        vm
    }
}

impl Drop for Vm {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// A recording UDP proxy in front of 127.0.0.1:1876.
struct Proxy {
    port: i32,
    records: Arc<Mutex<Vec<(char, Vec<u8>)>>>,
    stop: Arc<AtomicBool>,
}

impl Proxy {
    fn start() -> Proxy {
        let front = UdpSocket::bind("127.0.0.1:0").unwrap();
        let back = UdpSocket::bind("127.0.0.1:0").unwrap();
        back.connect("127.0.0.1:1876").unwrap();
        front.set_read_timeout(Some(Duration::from_millis(50))).unwrap();
        back.set_read_timeout(Some(Duration::from_millis(50))).unwrap();
        let port = front.local_addr().unwrap().port() as i32;
        let records: Arc<Mutex<Vec<(char, Vec<u8>)>>> = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let client: Arc<Mutex<Option<SocketAddr>>> = Arc::new(Mutex::new(None));

        let (f, b, r, s, c) = (front.try_clone().unwrap(), back.try_clone().unwrap(), records.clone(), stop.clone(), client.clone());
        std::thread::spawn(move || {
            let mut buf = [0u8; 2048];
            while !s.load(Ordering::SeqCst) {
                if let Ok((n, from)) = f.recv_from(&mut buf) {
                    *c.lock().unwrap() = Some(from);
                    r.lock().unwrap().push(('C', buf[..n].to_vec()));
                    let _ = b.send(&buf[..n]);
                }
            }
        });
        let (f, b, r, s, c) = (front, back, records.clone(), stop.clone(), client);
        std::thread::spawn(move || {
            let mut buf = [0u8; 2048];
            while !s.load(Ordering::SeqCst) {
                if let Ok(n) = b.recv(&mut buf) {
                    r.lock().unwrap().push(('S', buf[..n].to_vec()));
                    if let Some(to) = *c.lock().unwrap() {
                        let _ = f.send_to(&buf[..n], to);
                    }
                }
            }
        });
        Proxy { port, records, stop }
    }

    fn finish(self) -> Vec<(char, Vec<u8>)> {
        std::thread::sleep(Duration::from_millis(300));
        self.stop.store(true, Ordering::SeqCst);
        let v = self.records.lock().unwrap().clone();
        v
    }
}

/// The datagrams except keep-alives, with the random parts normalized, one line each; and
/// the keep-alives, normalized the same way, for [`check_keep_alives`].
///
/// Session ids and remote ids are replaced by the ordinal (1, 2, ..) of their first
/// appearance in a non-keep-alive message (so a client that echoes the wrong id, or reuses
/// one, still differs); a keep-alive's session id that no other message used stays as it
/// is if 0 (a session not tuned yet) and becomes 0xfffe otherwise.  Sequence numbers and
/// acks are made relative to the first sequence number of the sending/acked side, nonces
/// and digests are zeroed.
fn normalize(records: &[(char, Vec<u8>)]) -> (Vec<String>, Vec<(char, DaspMsg)>) {
    let mut out = Vec::new();
    let mut keep_alives = Vec::new();
    let mut ids: std::collections::HashMap<i32, i32> = std::collections::HashMap::new();
    let mut ordinal = |id: i32| {
        let n = ids.len() as i32 + 1;
        *ids.entry(id).or_insert(n)
    };
    let msgs: Vec<(char, DaspMsg)> = records.iter().map(|(d, b)| (*d, DaspMsg::decode(b, b.len()).unwrap())).collect();
    // ids: ordinals from the non-keep-alive messages only (keep-alive timing varies)
    for (_, m) in msgs.iter().filter(|(_, m)| m.msg_type() != KEEPALIVE) {
        if m.session_id() != 0xffff {
            ordinal(m.session_id());
        }
        if m.remote_id() >= 0 {
            ordinal(m.remote_id());
        }
    }
    let ids = ids;
    let map_id = |id: i32| match ids.get(&id) {
        Some(&n) => n,
        None if id == 0 => 0,
        None => 0xfffe,
    };
    let (mut client_base, mut server_base) = (0i32, 0i32);
    for (dir, m) in msgs {
        let mut m = m;
        if dir == 'C' && m.msg_type() == HELLO {
            client_base = m.seq_num();
        }
        if dir == 'S' && (m.msg_type() == CHALLENGE || (m.msg_type() == WELCOME && server_base == 0)) {
            server_base = m.seq_num();
        }
        let (own, other) = if dir == 'C' { (client_base, server_base) } else { (server_base, client_base) };
        if m.session_id() != 0xffff {
            m.set_session_id(map_id(m.session_id()));
        }
        if m.seq_num() != 0xffff {
            m.set_seq_num((m.seq_num() - own) & 0xffff);
        }
        if m.remote_id() >= 0 {
            m.set_remote_id(map_id(m.remote_id()));
        }
        if let Some(n) = m.nonce().map(|n| vec![0u8; n.len()]) {
            m.set_nonce(Some(&n));
        }
        if let Some(d) = m.digest().map(|d| vec![0u8; d.len()]) {
            m.set_digest(Some(&d));
        }
        if m.ack() >= 0 {
            m.set_ack((m.ack() - other) & 0xffff);
        }
        if m.msg_type() == KEEPALIVE {
            keep_alives.push((dir, m));
        } else {
            out.push(line(dir, &m));
        }
    }
    (out, keep_alives)
}

fn line(dir: char, m: &DaspMsg) -> String {
    let mut buf = vec![0u8; 2048];
    let n = m.encode(&mut buf).unwrap();
    let hex: String = buf[..n].iter().map(|b| format!("{:02x}", b)).collect();
    format!("{} type={} {}", dir, m.msg_type(), hex)
}

/// Whether and when a keep-alive goes out depends on timing, so they are not compared line
/// by line; each one (of either stack) must instead be consistent with the rest of the
/// wire: sequence number 0xffff, addressed to a session id the same side used in its other
/// messages (or 0 before the handshake told it the remote id), no header but ack/ackMore,
/// and an ack (relative to the other side's first sequence number) between -1 (nothing
/// after the handshake) and the highest relative sequence number the other side sent in its
/// datagrams.
fn check_keep_alives(who: &str, wire: &[String], keep_alives: &[(char, DaspMsg)]) {
    let mut session_ids: std::collections::HashMap<char, std::collections::HashSet<i32>> = Default::default();
    let mut max_seq: std::collections::HashMap<char, i32> = Default::default();
    for l in wire {
        let dir = l.chars().next().unwrap();
        let hex = l.rsplit(' ').next().unwrap();
        let b: Vec<u8> = (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap()).collect();
        let sid = u16::from_be_bytes([b[0], b[1]]) as i32;
        let seq = u16::from_be_bytes([b[2], b[3]]) as i32;
        session_ids.entry(dir).or_default().insert(sid);
        if b[4] >> 4 == sedona_sox::dasp::dasp_const::DATAGRAM as u8 {
            let e = max_seq.entry(dir).or_insert(0);
            *e = (*e).max(seq);
        }
    }
    for (dir, m) in keep_alives {
        let l = line(*dir, m);
        println!("[{} keep-alive] {}", who, l);
        assert_eq!(m.seq_num(), 0xffff, "{}: {}", who, l);
        let sid = m.session_id();
        assert!(sid == 0 || session_ids.get(dir).is_some_and(|s| s.contains(&sid)), "{}: keep-alive to unknown session: {}", who, l);
        let other = if *dir == 'C' { 'S' } else { 'C' };
        if m.ack() >= 0 {
            // relative, as a signed 16-bit difference: -1 acks nothing past the handshake
            let ack = (m.ack() as u16) as i16 as i32;
            assert!((-1..=max_seq.get(&other).copied().unwrap_or(0)).contains(&ack), "{}: keep-alive acks unsent seq: {}", who, l);
        }
        // only the ack headers: clear them and the rest is the bare 5-byte keep-alive
        let mut bare = m.clone();
        bare.set_ack(-1);
        bare.set_ack_more(None);
        assert_eq!(line(*dir, &bare).len(), format!("{} type=5 ", dir).len() + 10, "{}: extra headers: {}", who, l);
    }
}

/// The Rust version of `DaspInterop.vm`.
fn rust_vm_client(port: i32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut out = |s: String| {
        println!("{}", s);
        lines.push(s);
    };
    let local: IpAddr = "127.0.0.1".parse().unwrap();
    let sock = DaspSocket::open(-1, None, DaspSocket::SESSION_QUEUING).unwrap();
    match sock.connect(local, port, "admin", "wrong") {
        Ok(_) => out("BADPASS connected!".into()),
        Err(e) => out(format!("BADPASS {}", e.to_java_string())),
    }
    std::thread::sleep(Duration::from_millis(200));
    let c = sock.connect(local, port, "admin", "").unwrap();
    out(format!(
        "CONNECTED closed={} idealMax={} absMax={} receiveTimeout={} remoteReceiveMax={}",
        c.is_closed(),
        c.ideal_max(),
        c.abs_max(),
        c.receive_timeout(),
        c.remote_receive_max()
    ));
    for req in [[b'v', 0u8], [b'y', 1u8]] {
        c.send(&req).unwrap();
        match c.receive(5000).unwrap() {
            None => out("RESPONSE null".into()),
            Some(m) => {
                let p = m.payload();
                out(format!("RESPONSE {} {} {} bytes", p[0] as char, p[1] as i8, p.len()));
            }
        }
    }
    c.close();
    out(format!("CLOSED closed={} cause={}", c.is_closed(), c.close_cause()));
    std::thread::sleep(Duration::from_millis(200));
    sock.close();
    lines
}

/// The Java version, through `tests/java/DaspInterop.java vm`.  Fails the test when the
/// harness does not compile or run; `None` when javac is missing and skipping is allowed.
fn java_vm_client(port: i32) -> Option<Vec<String>> {
    let root = repo_root();
    let tmp = std::env::var_os("TMPDIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/tmp"));
    let classes = tmp.join(format!("sedona-sox-dasp-vm-classes-{}", std::process::id()));
    let jar = root.join("reference/sedona/lib/sedona.jar");
    if let Err(e) = common::javac(&classes, &jar, &root.join("crates/sedona-sox/tests/java/DaspInterop.java")) {
        e.fail_or_skip();
        return None;
    }
    let out = Command::new("java")
        .arg(format!("-Dsedona.home={}", root.join("reference/sedona").display()))
        .arg("-cp")
        .arg(format!("{}:{}", classes.display(), jar.display()))
        .args(["DaspInterop", "vm", &port.to_string()])
        .output()
        .unwrap_or_else(|e| panic!("cannot run java: {}", e));
    let _ = std::fs::remove_dir_all(&classes);
    let s = String::from_utf8_lossy(&out.stdout).to_string();
    for l in s.lines() {
        println!("[java] {}", l);
    }
    assert!(out.status.success(), "java DaspInterop vm failed ({}):\n{}", out.status, String::from_utf8_lossy(&out.stderr));
    Some(s.lines().map(|l| l.to_string()).collect())
}

#[test]
fn rust_client_against_rust_vm() {
    let svm = match svm_binary() {
        Some(s) => s,
        None => {
            common::skip("target/release/svm not built (cargo build --release -p sedona-vm)");
            return;
        }
    };
    let _lock = VmLock::acquire();
    let _vm = Vm::start(&svm);

    // the Rust client, directly on 1876
    let direct = rust_vm_client(1876);
    let expected = [
        "BADPASS sedona.dasp.DaspException: Connection denied  (err=0xe4)",
        "CONNECTED closed=false idealMax=512 absMax=512 receiveTimeout=30000 remoteReceiveMax=8",
    ];
    assert_eq!(&direct[..2], &expected[..]);
    assert!(direct[2].starts_with("RESPONSE V 0 "), "{}", direct[2]);
    assert!(direct[3].starts_with("RESPONSE Y 1 "), "{}", direct[3]);
    assert_eq!(direct[4], "CLOSED closed=true cause=close() api");

    // byte level: the Rust client and the Java client through the recording proxy
    let start = Instant::now();
    let proxy = Proxy::start();
    let rust_lines = rust_vm_client(proxy.port);
    let (rust_wire, rust_keep_alives) = normalize(&proxy.finish());
    assert_eq!(rust_lines, direct);

    let proxy = Proxy::start();
    let java_lines = match java_vm_client(proxy.port) {
        Some(l) => l,
        None => return, // skipped (no JDK, SEDONA_SOX_ALLOW_SKIP=1)
    };
    let (java_wire, java_keep_alives) = normalize(&proxy.finish());
    println!("byte-level runs took {:?}", start.elapsed());
    for l in &java_wire {
        println!("[java wire] {}", l);
    }
    for l in &rust_wire {
        println!("[rust wire] {}", l);
    }
    check_keep_alives("java", &java_wire, &java_keep_alives);
    check_keep_alives("rust", &rust_wire, &rust_keep_alives);
    assert_eq!(rust_lines, java_lines);
    assert_eq!(rust_wire, java_wire);
}
