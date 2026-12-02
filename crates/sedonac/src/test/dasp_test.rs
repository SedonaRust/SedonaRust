//
// Copyright (c) 2008 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   18 Mar 08  Brian Frank  Creation
//

//! Port of `sedonac.test.DaspTest`: white-box tests of the send and receive windows, then
//! a client and a server session on one `DaspSocket` (both queuing modes) with bad
//! credentials, datagrams with drops, and close.  [`TestHooks`] (`DaspTest.TestHooks`) is
//! also the hooks object `SoxTest` installs.

use super::abstract_sox_test::{catch_exception, npe, ok};
use super::{fail, Test, TestMethod};
use sedona::util::user_util;
use sedona_sox::dasp::{dasp_const, DaspAcceptor, DaspOptions, DaspSession, DaspSocket, DaspTestHooks, DaspTestHooksBase};
use sedona_sox::java::inet;
use std::any::Any;
use std::net::IpAddr;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, Mutex};

pub fn methods() -> Vec<TestMethod> {
    vec![("test", test)]
}

pub fn test(t: &mut Test) {
    // signficant white-box testing is in the
    // SendWindow and ReceiveWindow classes themselves.
    out_println!();
    ok(sedona_sox::dasp::dasp_test_hooks::run_whitebox_tests());

    // run public API black-box tests
    out_println!();
    let mut d = DaspTest {
        socket: None,
        client: None,
        server: None,
        cred: Arc::new(Mutex::new((String::new(), String::new()))),
        local: inet::get_loopback_address(),
    };
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        d.start_server(t, DaspSocket::SESSION_QUEUING);
        d.verify_connect(t);
        d.verify_datagrams(t);
        d.verify_close(t);

        d.start_server(t, DaspSocket::SOCKET_QUEUING);
        d.verify_connect(t);
        d.verify_datagrams(t);
        d.verify_close(t);
    }));
    // finally
    let r2 = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| d.stop_server(t)));
    // an exception thrown by the finally block replaces the pending one, as in Java
    if let Err(p) = r2 {
        std::panic::resume_unwind(p);
    }
    if let Err(p) = r {
        std::panic::resume_unwind(p);
    }
}

struct DaspTest {
    socket: Option<Arc<DaspSocket>>, // socket
    client: Option<Arc<DaspSession>>, // client
    server: Option<Arc<DaspSession>>, // server
    /// user and pass for the acceptor
    cred: Arc<Mutex<(String, String)>>,
    local: IpAddr, // localhost
}

impl DaspTest {
    fn socket(&self) -> Arc<DaspSocket> {
        self.socket.clone().unwrap_or_else(|| npe())
    }

    fn client(&self) -> Arc<DaspSession> {
        self.client.clone().unwrap_or_else(|| npe())
    }

    fn server(&self) -> Arc<DaspSession> {
        self.server.clone().unwrap_or_else(|| npe())
    }

    //////////////////////////////////////////////////////////////////////////
    // Connect
    //////////////////////////////////////////////////////////////////////////

    fn verify_connect(&mut self, t: &mut Test) {
        let socket = self.socket();
        let port = ok(socket.port());

        // connect with bad username
        trace("Connect with bad username...");
        *self.cred.lock().unwrap_or_else(|e| e.into_inner()) = ("bob".to_string(), "secret".to_string());
        let ex = dasp_error_code(socket.connect(self.local, port, "x", "y"));
        t.verify_eq(ex, dasp_const::NOT_AUTHENTICATED);

        // connect with bad password
        trace("Connect with bad password...");
        let ex = dasp_error_code(socket.connect(self.local, port, "bob", "bad"));
        t.verify_eq(ex, dasp_const::NOT_AUTHENTICATED);

        let mut options = DaspOptions::new();
        options.put("dasp.idealMax", "100");
        options.put("dasp.absMax", "500");
        options.put("dasp.receiveTimeout", "45000");
        options.set_test(Arc::new(TestHooks::new()));

        // connect
        trace("Connect...");
        let client = ok(socket.connect_with(self.local, port, "bob", "secret", Some(&options)));
        self.client = Some(client.clone());
        t.verify(!client.is_closed());
        t.verify(0 < client.id && client.id < 0xffff);
        t.verify_eq(client.host, Some(self.local));
        t.verify_eq(client.port, port);

        // server
        let server = socket.session(client.remote_id());
        t.verify(server.is_some());
        let server = server.unwrap_or_else(|| npe());
        self.server = Some(server.clone());
        t.verify_eq(server.remote_id(), client.id);
        t.verify_eq(server.host, Some(self.local));
        t.verify_eq(server.port, port);

        // verify client tuning
        t.verify_eq(client.ideal_max(), 100);
        t.verify_eq(client.abs_max(), 500);
        t.verify_eq(client.local_receive_max(), 31);
        t.verify_eq(client.remote_receive_max(), 31);
        t.verify_eq(client.receive_timeout(), 45000);

        // verify server tuning
        t.verify_eq(server.ideal_max(), 100);
        t.verify_eq(server.abs_max(), 500);
        t.verify_eq(server.local_receive_max(), 31);
        t.verify_eq(server.remote_receive_max(), 31);
        t.verify_eq(server.receive_timeout(), 45000);
    }

    //////////////////////////////////////////////////////////////////////////
    // Datagrams
    //////////////////////////////////////////////////////////////////////////

    fn verify_datagrams(&mut self, t: &mut Test) {
        let client = self.client();

        // just try some straight messages
        for i in 0..23 {
            let msg = format!("msg {}", i).into_bytes();
            ok(client.send(&msg));
            let r = self.receive(t, 100);
            t.verify_eq(r, msg);
        }

        // send some messages with drops
        let mut to_send: Vec<String> = (0..23).map(|i| format!("msg {}", i)).collect();
        send(&client, to_send.clone());

        // wait to receive them all with retries
        while !to_send.is_empty() {
            let msg = self.receive(t, 10000);
            t.verify(true); // verify(msg != null): receive fails on null
            let s = String::from_utf8_lossy(&msg).into_owned();
            let pos = to_send.iter().position(|x| *x == s);
            t.verify(pos.is_some());
            if let Some(pos) = pos {
                to_send.remove(pos);
            }
        }
        t.verify(true);
    }

    fn receive(&mut self, t: &mut Test, timeout: i64) -> Vec<u8> {
        let socket = self.socket();
        let server = self.server();
        let msg = if socket.queuing_mode() == DaspSocket::SESSION_QUEUING {
            ok(server.receive(timeout))
        } else {
            ok(socket.receive(timeout))
        };
        let msg = msg.unwrap_or_else(|| npe());
        t.verify(msg.session().is_some_and(|s| Arc::ptr_eq(&s, &server)));
        msg.payload().to_vec()
    }

    //////////////////////////////////////////////////////////////////////////
    // Close
    //////////////////////////////////////////////////////////////////////////

    fn verify_close(&mut self, t: &mut Test) {
        trace("Close...");
        let client = self.client();
        let server = self.server();

        t.verify(!client.is_closed());
        t.verify(!server.is_closed());

        client.close();

        t.verify(client.is_closed());
        pause();
        t.verify(server.is_closed());
    }

    //////////////////////////////////////////////////////////////////////////
    // Server App
    //////////////////////////////////////////////////////////////////////////

    fn start_server(&mut self, t: &mut Test, q_mode: i32) {
        let acceptor = Acceptor { cred: self.cred.clone() };
        // the previous socket is not closed (the original only closes the last one)
        let socket = ok(DaspSocket::open(-1, Some(Arc::new(acceptor)), q_mode));
        self.socket = Some(socket.clone());

        t.verify_eq(socket.is_closed(), false);
        t.verify_eq(socket.sessions().len(), 0);
        t.verify_eq(socket.queuing_mode(), q_mode);
    }

    fn stop_server(&mut self, t: &mut Test) {
        let socket = self.socket();
        socket.close();

        t.verify_eq(socket.is_closed(), true);
        t.verify_eq(socket.sessions().len(), 0);

        // try { socket.connect(local, 99, "x", "y"); } catch (IllegalStateException e) { ex = e; }
        let msg = match socket.connect(self.local, 99, "x", "y") {
            Ok(_) => npe(),
            Err(e) if e.class_name() == "java.lang.IllegalStateException" => e.message(),
            Err(e) => std::panic::panic_any(e.to_java_string()),
        };
        t.verify_eq(msg.as_str(), "socket is closed");
    }
}

/// `catch (DaspException e) { ex = e; } ... ex.errorCode`: another exception propagates, no
/// exception is the original's `NullPointerException` on `ex`.
fn dasp_error_code<T>(r: sedona_sox::Result<T>) -> i32 {
    match r {
        Ok(_) => npe(),
        Err(e) => match e.dasp_error_code() {
            Some(code) => code,
            None => std::panic::panic_any(e.to_java_string()),
        },
    }
}

/// The "toSend async" thread.
fn send(client: &Arc<DaspSession>, to_send: Vec<String>) {
    let client = client.clone();
    let r = std::thread::Builder::new().name("toSend async".to_string()).spawn(move || {
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            // try { ... } catch (Exception e) { e.printStackTrace(); fail(); }: the catch
            // also gets the unchecked exceptions (panics: the cast, send)
            let body = catch_exception(|| {
                let ctest = hooks_of(&client);
                for (i, s) in to_send.iter().enumerate() {
                    if i % 3 == 0 {
                        ctest.add_drop(ctest.send_seq_num());
                    }
                    client.send(s.as_bytes())?;
                }
                Ok(())
            });
            if let Err(e) = body {
                e.print_stack_trace();
                fail();
            }
        }));
        if let Err(p) = r {
            // an uncaught exception ends the thread with its stack trace
            let msg = p.downcast_ref::<String>().cloned().unwrap_or_else(|| "java.lang.Error".to_string());
            eprintln!("Exception in thread \"toSend async\" {}", msg);
        }
    });
    if let Err(e) = r {
        std::panic::panic_any(format!("java.lang.OutOfMemoryError: unable to create native thread: {}", e));
    }
}

pub fn trace(msg: &str) {
    out_println!("[>] {}", msg);
}

pub fn pause() {
    std::thread::sleep(std::time::Duration::from_millis(100));
}

struct Acceptor {
    cred: Arc<Mutex<(String, String)>>,
}

impl DaspAcceptor for Acceptor {
    fn credentials(&self, u: &str) -> Option<Vec<u8>> {
        let (user, pass) = self.cred.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if u != user {
            return None;
        }
        Some(user_util::credentials(&user, &pass).to_vec())
    }

    fn options(&self) -> DaspOptions {
        let mut options = DaspOptions::new();
        options.set_test(Arc::new(TestHooks::new()));
        options
    }
}

//////////////////////////////////////////////////////////////////////////
// TestHooks
//////////////////////////////////////////////////////////////////////////

/// `(DaspTest.TestHooks)session.test`: the session's hooks as a [`TestHooks`]
/// (`ClassCastException` / `NullPointerException` as panics).
pub fn hooks_of(session: &DaspSession) -> Arc<TestHooks> {
    let hooks: Arc<dyn DaspTestHooks> = session.test.clone().unwrap_or_else(|| npe());
    let any: Arc<dyn Any + Send + Sync> = hooks;
    any.downcast::<TestHooks>()
        .unwrap_or_else(|_| std::panic::panic_any("java.lang.ClassCastException: sedona.dasp.DaspTestHooks cannot be cast to class sedonac.test.DaspTest$TestHooks".to_string()))
}

/// `DaspTest.TestHooks`
pub struct TestHooks {
    base: DaspTestHooksBase,
    /// `int dropType`
    pub drop_type: AtomicI32,
    /// `int[] drop`
    drop: Mutex<[i32; 32]>,
}

impl TestHooks {
    pub fn new() -> TestHooks {
        let hooks = TestHooks { base: DaspTestHooksBase::new(), drop_type: AtomicI32::new(-1), drop: Mutex::new([0; 32]) };
        hooks.clear_drop();
        hooks
    }

    fn drops(&self) -> std::sync::MutexGuard<'_, [i32; 32]> {
        self.drop.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn clear_drop(&self) {
        for d in self.drops().iter_mut() {
            *d = -1;
        }
    }

    pub fn add_drop(&self, seq_num: i32) {
        let mut drop = self.drops();
        for d in drop.iter_mut() {
            if *d == -1 {
                *d = seq_num;
                return;
            }
        }
        drop_full()
    }

    /// `sendSeqNum()` of the base class.
    pub fn send_seq_num(self: &Arc<Self>) -> i32 {
        let hooks: Arc<dyn DaspTestHooks> = self.clone();
        hooks.send_seq_num()
    }

    fn msg_str(msg: &[u8]) -> String {
        // new Buf(msg): u1/u2 past the end throw (caught: "")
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

impl Default for TestHooks {
    fn default() -> TestHooks {
        TestHooks::new()
    }
}

fn drop_full() -> ! {
    std::panic::panic_any("java.lang.IllegalStateException: drop list full!".to_string())
}

impl DaspTestHooks for TestHooks {
    fn hooks_base(&self) -> &DaspTestHooksBase {
        &self.base
    }

    fn receive(&self, _msg_type: i32, _seq_num: i32, _msg: &[u8]) -> bool {
        true
    }

    fn send(&self, msg_type: i32, seq_num: i32, msg: &[u8]) -> bool {
        if msg_type == self.drop_type.load(Ordering::SeqCst) {
            out_println!("  DROPPING msgType={} {}", msg_type, Self::msg_str(msg));
            self.drop_type.store(-1, Ordering::SeqCst);
            return false;
        }

        let mut drop = self.drops();
        for d in drop.iter_mut() {
            if *d == seq_num {
                *d = -1;
                std::mem::drop(drop);
                out_println!("  DROPPING {} {}", seq_num, Self::msg_str(msg));
                return false;
            }
        }
        true
    }
}
