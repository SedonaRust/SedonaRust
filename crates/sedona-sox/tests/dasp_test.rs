//! Rust port of `sedonac.test.DaspTest` (reference/sedona/src/sedonac/src/sedonac/test/
//! DaspTest.java): client and server sessions on one Rust `DaspSocket`, in both queuing
//! modes, with bad credentials, datagrams with drops, and close.
//!
//! The lines the Java test prints are collected and compared with the oracle transcript
//! `tests/data/oracle/DaspTest.out` (the white-box lines and the summary are checked by the
//! library's unit tests); the verify count must be the Java test's 289.  Uses only an
//! ephemeral port, so no VM lock.

use sedona::util::user_util;
use sedona_sox::dasp::dasp_const;
use sedona_sox::dasp::{
    DaspAcceptor, DaspOptions, DaspSession, DaspSocket, DaspTestHooks, DaspTestHooksBase,
};
use sedona_sox::java::inet;
use std::any::Any;
use std::collections::HashSet;
use std::net::IpAddr;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, Mutex};

type Lines = Arc<Mutex<Vec<String>>>;

fn out(lines: &Lines, s: String) {
    println!("{}", s);
    lines.lock().unwrap().push(s);
}

/// `DaspTest.TestHooks`
struct TestHooks {
    base: DaspTestHooksBase,
    drop_type: AtomicI32,
    drop: Mutex<[i32; 32]>,
    lines: Lines,
}

impl TestHooks {
    fn new(lines: &Lines) -> TestHooks {
        TestHooks { base: DaspTestHooksBase::new(), drop_type: AtomicI32::new(-1), drop: Mutex::new([-1; 32]), lines: lines.clone() }
    }

    fn add_drop(&self, seq_num: i32) {
        let mut d = self.drop.lock().unwrap();
        for x in d.iter_mut() {
            if *x == -1 {
                *x = seq_num;
                return;
            }
        }
        panic!("drop list full!");
    }

    fn msg_str(msg: &[u8]) -> String {
        if msg.len() < 2 {
            return String::new();
        }
        let mut s = format!("{} {}", msg[0] as char, msg[1]);
        if msg[0] == b'k' {
            if msg.len() < 6 {
                return String::new();
            }
            s += &format!(" {} {}", u16::from_be_bytes([msg[2], msg[3]]), u16::from_be_bytes([msg[4], msg[5]]));
        }
        s
    }
}

impl DaspTestHooks for TestHooks {
    fn hooks_base(&self) -> &DaspTestHooksBase {
        &self.base
    }

    fn send(&self, msg_type: i32, seq_num: i32, msg: &[u8]) -> bool {
        if msg_type == self.drop_type.load(Ordering::SeqCst) {
            out(&self.lines, format!("  DROPPING msgType={} {}", msg_type, Self::msg_str(msg)));
            self.drop_type.store(-1, Ordering::SeqCst);
            return false;
        }
        let mut d = self.drop.lock().unwrap();
        for x in d.iter_mut() {
            if *x == seq_num {
                *x = -1;
                drop(d);
                out(&self.lines, format!("  DROPPING {} {}", seq_num, Self::msg_str(msg)));
                return false;
            }
        }
        true
    }
}

struct Acceptor {
    cred: Arc<Mutex<(String, String)>>,
    lines: Lines,
}

impl DaspAcceptor for Acceptor {
    fn credentials(&self, u: &str) -> Option<Vec<u8>> {
        let (user, pass) = self.cred.lock().unwrap().clone();
        if u != user {
            return None;
        }
        Some(user_util::credentials(&user, &pass).to_vec())
    }

    fn options(&self) -> DaspOptions {
        let mut o = DaspOptions::new();
        o.set_test(Arc::new(TestHooks::new(&self.lines)));
        o
    }
}

struct DaspTest {
    verifies: i32,
    lines: Lines,
    socket: Option<Arc<DaspSocket>>,
    client: Option<Arc<DaspSession>>,
    server: Option<Arc<DaspSession>>,
    cred: Arc<Mutex<(String, String)>>,
    local: IpAddr,
}

impl DaspTest {
    fn verify(&mut self, b: bool) {
        assert!(b, "verify failed");
        self.verifies += 1;
    }

    fn verify_eq<T: PartialEq + std::fmt::Debug>(&mut self, a: T, b: T) {
        assert_eq!(a, b);
        self.verifies += 1;
    }

    fn trace(&self, msg: &str) {
        out(&self.lines, format!("[>] {}", msg));
    }

    fn socket(&self) -> Arc<DaspSocket> {
        self.socket.clone().unwrap()
    }

    fn start_server(&mut self, q_mode: i32) {
        let acceptor = Acceptor { cred: self.cred.clone(), lines: self.lines.clone() };
        let socket = DaspSocket::open(-1, Some(Arc::new(acceptor)), q_mode).unwrap();
        self.verify_eq(socket.is_closed(), false);
        self.verify_eq(socket.sessions().len(), 0);
        self.verify_eq(socket.queuing_mode(), q_mode);
        self.socket = Some(socket);
    }

    fn stop_server(&mut self) {
        let socket = self.socket();
        socket.close();
        self.verify_eq(socket.is_closed(), true);
        self.verify_eq(socket.sessions().len(), 0);
        let ex = socket.connect(self.local, 99, "x", "y").unwrap_err();
        // Java: catch (IllegalStateException e) { ex = e; } verifyEq(ex.getMessage(), ..)
        assert_eq!(ex.class_name(), "java.lang.IllegalStateException");
        self.verify_eq(ex.message(), "socket is closed".to_string());
    }

    fn verify_connect(&mut self) {
        let socket = self.socket();
        let port = socket.port().unwrap();

        self.trace("Connect with bad username...");
        *self.cred.lock().unwrap() = ("bob".into(), "secret".into());
        let ex = socket.connect(self.local, port, "x", "y").unwrap_err();
        self.verify_eq(ex.dasp_error_code(), Some(dasp_const::NOT_AUTHENTICATED));

        self.trace("Connect with bad password...");
        let ex = socket.connect(self.local, port, "bob", "bad").unwrap_err();
        self.verify_eq(ex.dasp_error_code(), Some(dasp_const::NOT_AUTHENTICATED));

        let mut options = DaspOptions::new();
        options.put("dasp.idealMax", "100");
        options.put("dasp.absMax", "500");
        options.put("dasp.receiveTimeout", "45000");
        options.set_test(Arc::new(TestHooks::new(&self.lines)));

        self.trace("Connect...");
        let client = socket.connect_with(self.local, port, "bob", "secret", Some(&options)).unwrap();
        self.verify(!client.is_closed());
        self.verify(0 < client.id && client.id < 0xffff);
        self.verify_eq(client.host, Some(self.local));
        self.verify_eq(client.port, port);

        let server = socket.session(client.remote_id());
        self.verify(server.is_some());
        let server = server.unwrap();
        self.verify_eq(server.remote_id(), client.id);
        self.verify_eq(server.host, Some(self.local));
        self.verify_eq(server.port, port);

        self.verify_eq(client.ideal_max(), 100);
        self.verify_eq(client.abs_max(), 500);
        self.verify_eq(client.local_receive_max(), 31);
        self.verify_eq(client.remote_receive_max(), 31);
        self.verify_eq(client.receive_timeout(), 45000);

        self.verify_eq(server.ideal_max(), 100);
        self.verify_eq(server.abs_max(), 500);
        self.verify_eq(server.local_receive_max(), 31);
        self.verify_eq(server.remote_receive_max(), 31);
        self.verify_eq(server.receive_timeout(), 45000);

        self.client = Some(client);
        self.server = Some(server);
    }

    fn receive(&mut self, timeout: i64) -> Vec<u8> {
        let socket = self.socket();
        let msg = if socket.queuing_mode() == DaspSocket::SESSION_QUEUING {
            self.server.as_ref().unwrap().receive(timeout).unwrap()
        } else {
            socket.receive(timeout).unwrap()
        };
        let msg = msg.expect("receive timed out (NullPointerException in Java)");
        let same = msg.session().is_some_and(|s| Arc::ptr_eq(&s, self.server.as_ref().unwrap()));
        self.verify(same);
        msg.payload().to_vec()
    }

    fn verify_datagrams(&mut self) {
        let client = self.client.clone().unwrap();
        // just try some straight messages
        for i in 0..23 {
            let msg = format!("msg {}", i).into_bytes();
            client.send(&msg).unwrap();
            let r = self.receive(100);
            self.verify_eq(r, msg);
        }

        // send some messages with drops
        let mut to_send: Vec<String> = (0..23).map(|i| format!("msg {}", i)).collect();
        let list = to_send.clone();
        let c = client.clone();
        let t = std::thread::Builder::new()
            .name("toSend async".into())
            .spawn(move || {
                let hooks: Arc<dyn DaspTestHooks> = c.test.clone().unwrap();
                let any: Arc<dyn Any + Send + Sync> = hooks.clone();
                let ctest = any.downcast::<TestHooks>().unwrap();
                for (i, s) in list.iter().enumerate() {
                    if i % 3 == 0 {
                        ctest.add_drop(hooks.send_seq_num());
                    }
                    c.send(s.as_bytes()).unwrap();
                }
            })
            .unwrap();

        // wait to receive them all with retries
        let mut seen = HashSet::new();
        while !to_send.is_empty() {
            let msg = self.receive(10000);
            self.verify(true); // verify(msg != null): receive panics on null
            let s = String::from_utf8(msg).unwrap();
            let pos = to_send.iter().position(|x| *x == s);
            self.verify(pos.is_some());
            to_send.remove(pos.unwrap());
            seen.insert(s);
        }
        self.verify(true);
        t.join().unwrap();
    }

    fn verify_close(&mut self) {
        self.trace("Close...");
        let client = self.client.clone().unwrap();
        let server = self.server.clone().unwrap();
        self.verify(!client.is_closed());
        self.verify(!server.is_closed());
        client.close();
        self.verify(client.is_closed());
        std::thread::sleep(std::time::Duration::from_millis(100));
        self.verify(server.is_closed());
    }
}

#[test]
fn dasp_test() {
    let lines: Lines = Arc::new(Mutex::new(Vec::new()));
    let mut t = DaspTest {
        verifies: 0,
        lines: lines.clone(),
        socket: None,
        client: None,
        server: None,
        cred: Arc::new(Mutex::new((String::new(), String::new()))),
        local: inet::get_loopback_address(),
    };
    t.start_server(DaspSocket::SESSION_QUEUING);
    t.verify_connect();
    t.verify_datagrams();
    t.verify_close();
    t.start_server(DaspSocket::SOCKET_QUEUING);
    t.verify_connect();
    t.verify_datagrams();
    t.verify_close();
    t.stop_server();
    assert_eq!(t.verifies, 289);

    // compare with the oracle (the black-box part of the transcript)
    let oracle = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/oracle/DaspTest.out")).unwrap();
    let expected: Vec<&str> = oracle.lines().filter(|l| l.starts_with("[>]") || l.starts_with("  DROPPING")).collect();
    // tests/java/normalize_oracle.py: a DROPPING seq number becomes its offset (mod 2^16)
    // from the first one after the last "[>] Connect" line
    let mut base: Option<i64> = None;
    let actual: Vec<String> = lines
        .lock()
        .unwrap()
        .iter()
        .map(|l| {
            if l.starts_with("[>] Connect") {
                base = None;
            }
            match l.strip_prefix("  DROPPING ").and_then(|rest| rest.split_once(' ')) {
                Some((seq, rest)) if seq.parse::<i64>().is_ok() => {
                    let seq: i64 = seq.parse().unwrap();
                    let b = *base.get_or_insert(seq);
                    format!("  DROPPING +{} {}", (seq - b).rem_euclid(65536), rest)
                }
                _ => l.clone(),
            }
        })
        .collect();
    assert_eq!(actual, expected);
}
