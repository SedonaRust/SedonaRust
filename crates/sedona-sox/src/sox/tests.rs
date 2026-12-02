//! Unit tests of review fixes that need crate-private access (a mock `ISoxComm`, the
//! exchange monitor).  The expected values come from the original `sedona.jar` (see each
//! test).

use super::sox_client::lock;
use super::*;
use crate::dasp::{DaspOptions, DaspSession, DaspSocket};
use crate::error::{Error, Result};
use crate::java::JavaProperties;
use sedona::manifest::ManifestDb;
use sedona::{Buf, Schema};
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn reference_home() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../reference/sedona")
}

/// A schema of the `sys` kit from the reference's manifests.
fn sys_schema() -> Schema {
    let db = ManifestDb::new(&reference_home());
    let mut parts = vec![db.load_for_local_kit("sys").unwrap().expect("sys manifest").part()];
    Schema::load_from(&db, &mut parts).unwrap()
}

fn msg(build: impl FnOnce(&mut Buf)) -> Msg {
    let mut b = Buf::new();
    build(&mut b);
    Msg::from_bytes(b.bytes[..b.size].to_vec())
}

/// A tree message body: kit id, type id, name `nm`, parent, permissions, no children.
fn tree_msg(kit: i32, type_: i32) -> Msg {
    msg(|b| {
        b.u1(kit);
        b.u1(type_);
        b.str("nm").unwrap();
        b.u2(0);
        b.u1(0xff);
        b.u1(0);
    })
}

/// Java (sedona.jar, `SoxUtil(schema, null).apply(..)`):
/// ```text
/// new badkit java.lang.NullPointerException: Cannot invoke "sedona.Kit.type(int)" because "<local3>" is null
/// new badtype java.lang.NullPointerException: null type
/// created sys::void nm
/// ERROR: Component has changed type!   (+ stack dump)
/// cached badtype ok nm 255
/// cached badkit java.lang.NullPointerException: Cannot invoke "sedona.Kit.type(int)" because "<local3>" is null
/// ```
#[test]
fn apply_tree_with_out_of_range_ids_like_java() {
    let u = SoxUtil::new(sys_schema(), None);
    let t = 't' as i32;
    let e = u.apply(&mut tree_msg(5, 0), 1, t, None).err().unwrap();
    assert_eq!(
        e.to_java_string(),
        "java.lang.NullPointerException: Cannot invoke \"sedona.Kit.type(int)\" because \"<local3>\" is null"
    );
    let e = u.apply(&mut tree_msg(0, 200), 1, t, None).err().unwrap();
    assert_eq!(e.to_java_string(), "java.lang.NullPointerException: null type");

    let c = u.apply(&mut tree_msg(0, 0), 1, t, None).unwrap().unwrap();
    assert_eq!(c.type_().to_string(), "sys::void");
    assert_eq!(c.name().as_deref(), Some("nm"));

    // an unknown type for a cached component is reported, then the tree still applies
    let r = u.apply(&mut tree_msg(0, 200), 1, t, Some(c.clone())).unwrap().unwrap();
    assert!(Arc::ptr_eq(&r, &c));
    assert_eq!(r.name().as_deref(), Some("nm"));
    assert_eq!(r.permissions(), 255);
    let e = u.apply(&mut tree_msg(9, 0), 1, t, Some(c)).err().unwrap();
    assert_eq!(
        e.to_java_string(),
        "java.lang.NullPointerException: Cannot invoke \"sedona.Kit.type(int)\" because \"<local3>\" is null"
    );
}

/// An `ISoxComm` that answers every request with the next canned response.
struct MockComm {
    responses: Mutex<Vec<Msg>>,
    requests: AtomicUsize,
}

impl ISoxComm for MockComm {
    fn send(&self, _buf: &Msg) -> Result<()> {
        Ok(())
    }
    fn request(&self, req: Msg) -> Result<Msg> {
        Ok(self.requests(vec![req])?.remove(0))
    }
    fn requests(&self, req: Vec<Msg>) -> Result<Vec<Msg>> {
        self.requests.fetch_add(req.len(), Ordering::SeqCst);
        let mut r = lock(&self.responses);
        if r.len() < req.len() {
            return Err(Error::io("no response"));
        }
        Ok(r.drain(..req.len()).collect())
    }
    fn connect(&self, _options: Option<&DaspOptions>) -> Result<()> {
        Ok(())
    }
    fn client(&self) -> Option<SoxClient> {
        None
    }
    fn session(&self) -> Option<Arc<DaspSession>> {
        None
    }
    fn local_id(&self) -> i32 {
        -1
    }
    fn remote_id(&self) -> i32 {
        -1
    }
    fn is_closed(&self) -> bool {
        false
    }
    fn close(&self) {}
    fn get_file(
        &self,
        _uri: &str,
        _file: Box<dyn SoxFile>,
        _headers: Option<JavaProperties>,
        _listener: Option<Arc<dyn TransferListener>>,
    ) -> Result<JavaProperties> {
        Err(Error::io("mock"))
    }
    fn put_file(
        &self,
        _uri: &str,
        _file: Box<dyn SoxFile>,
        _headers: Option<JavaProperties>,
        _listener: Option<Arc<dyn TransferListener>>,
    ) -> Result<JavaProperties> {
        Err(Error::io("mock"))
    }
    fn is_subscribed(&self, _c: &SoxComponent) -> bool {
        false
    }
}

fn new_client() -> SoxClient {
    let sock = DaspSocket::open(-1, None, DaspSocket::SESSION_QUEUING).unwrap();
    let local: IpAddr = "127.0.0.1".parse().unwrap();
    SoxClient::new(sock, local, 1, "admin", "")
}

/// Java's `readVersion` caches `util.version` before it reads the props: a response that
/// ends inside the props fails once, then the partial `VersionInfo` is returned without a
/// request.
#[test]
fn read_version_caches_partial_version_like_java() {
    let c = new_client();
    lock(&c.util).as_mut().unwrap().schema = Some(sys_schema());
    let truncated = msg(|b| {
        b.u1('Y' as i32);
        b.u1(0);
        b.str("plat").unwrap();
        b.u1(3);
        b.str("1.2.3").unwrap();
        b.u1(2); // two props, the second without its value
        b.str("a").unwrap();
        b.str("1").unwrap();
        b.str("b").unwrap();
    });
    let mock = Arc::new(MockComm { responses: Mutex::new(vec![truncated]), requests: AtomicUsize::new(0) });
    *lock(&c.comm) = Some(mock.clone());

    assert!(c.read_version().is_err());
    assert_eq!(mock.requests.load(Ordering::SeqCst), 1);
    let v = c.read_version().unwrap();
    assert_eq!(mock.requests.load(Ordering::SeqCst), 1, "second readVersion must not send a request");
    assert_eq!(v.platform_id, "plat");
    assert_eq!(v.props.size(), 1);
    assert_eq!(v.props.get_property("a"), Some("1"));
}

struct Recorder {
    name: &'static str,
    log: Arc<Mutex<Vec<&'static str>>>,
    remove_self: Mutex<Option<Arc<dyn SoxClientListener>>>,
    panic: bool,
}

impl SoxClientListener for Recorder {
    fn sox_client_closed(&self, client: &SoxClient) {
        lock(&self.log).push(self.name);
        if let Some(me) = lock(&self.remove_self).take() {
            client.remove_listener(&me);
        }
        if self.panic {
            panic!("listener failed");
        }
    }
}

fn recorder(name: &'static str, log: &Arc<Mutex<Vec<&'static str>>>, panic: bool) -> Arc<Recorder> {
    Arc::new(Recorder { name, log: log.clone(), remove_self: Mutex::new(None), panic })
}

/// Java walks the live listener `Vector` by index: a listener that removes itself makes the
/// next one be skipped.
#[test]
fn closed_walks_live_listeners_by_index() {
    let c = new_client();
    let log = Arc::new(Mutex::new(Vec::new()));
    let a = recorder("A", &log, false);
    let a_dyn: Arc<dyn SoxClientListener> = a.clone();
    *lock(&a.remove_self) = Some(a_dyn.clone());
    c.add_listener(a_dyn);
    c.add_listener(recorder("B", &log, false));
    c.add_listener(recorder("C", &log, false));
    c.closed();
    assert_eq!(*lock(&log), vec!["A", "C"]);
    lock(&log).clear();
    c.closed();
    assert_eq!(*lock(&log), vec!["B", "C"]);
}

/// `SoxExchange.close` catches a Throwable from the listeners and still resets `closing`,
/// so a later close notifies again.
#[test]
fn exchange_close_survives_panicking_listener() {
    let c = new_client();
    let log = Arc::new(Mutex::new(Vec::new()));
    c.add_listener(recorder("P", &log, true));
    let ex = SoxExchange::new(&c);
    *lock(&c.comm) = Some(ex.clone());
    ISoxComm::close(&*ex);
    assert!(!ex.closing.load(Ordering::SeqCst));
    ISoxComm::close(&*ex);
    assert_eq!(*lock(&log), vec!["P", "P"]);
}

/// Java's exchange monitor is shared by the synchronized file transfer methods and
/// `receive(Msg)`: while another thread holds it (a get waiting for chunks), a response
/// blocks the receiver.
#[test]
fn receive_response_waits_for_exchange_monitor() {
    let c = new_client();
    let ex = SoxExchange::new(&c);
    let (tx, rx) = std::sync::mpsc::channel();
    let ex2 = ex.clone();
    let holder = std::thread::spawn(move || {
        let _g = ex2.monitor.lock();
        tx.send(()).unwrap();
        std::thread::sleep(Duration::from_millis(300));
    });
    rx.recv().unwrap();
    let start = Instant::now();
    ex.receive_response(msg(|b| {
        b.u1('R' as i32);
        b.u1(0);
    }));
    assert!(start.elapsed() >= Duration::from_millis(200), "receive did not wait: {:?}", start.elapsed());
    holder.join().unwrap();
}

/// Java's `Msg.command()` / `replyNum()` / `setReplyNum` are `bytes[0]` / `bytes[1]`: a
/// short payload from the wire throws `ArrayIndexOutOfBoundsException`.
#[test]
fn msg_short_payload_throws_like_java() {
    let empty = Msg::from_bytes(Vec::new());
    assert_eq!(
        empty.command().unwrap_err().to_java_string(),
        "java.lang.ArrayIndexOutOfBoundsException: Index 0 out of bounds for length 0"
    );
    assert!(empty.is_error().is_err());
    let mut one = Msg::from_bytes(vec![b'V']);
    assert_eq!(one.command().unwrap(), 'V' as i32);
    assert_eq!(
        one.reply_num().unwrap_err().to_java_string(),
        "java.lang.ArrayIndexOutOfBoundsException: Index 1 out of bounds for length 1"
    );
    assert_eq!(
        one.set_reply_num(3).unwrap_err().to_java_string(),
        "java.lang.ArrayIndexOutOfBoundsException: Index 1 out of bounds for length 1"
    );
    // a prepared request has the original's big backing array
    let mut req = Msg::new();
    req.set_reply_num(7).unwrap();
    assert_eq!(req.reply_num().unwrap(), 7);
    assert_eq!(Msg::from_bytes(vec![b'v', 0xff]).reply_num().unwrap(), -1);
}

/// A 1-byte response: Java's `SoxExchange.receive(Msg)` throws on `bytes[1]` inside its
/// `try`, prints it and closes the exchange, whether or not a batch is pending.
#[test]
fn receive_response_short_payload_closes_like_java() {
    for pending in [true, false] {
        let c = new_client();
        let ex = SoxExchange::new(&c);
        if pending {
            let mut b = lock(&ex.batch);
            b.requests = Some(vec!['v' as i32]);
            b.responses = Some(vec![None]);
        }
        assert!(lock(&c.util).is_some());
        ex.receive_response(Msg::from_bytes(vec![b'V']));
        assert!(lock(&c.util).is_none(), "exchange not closed (pending={})", pending);
        if pending {
            assert!(lock(&ex.batch).responses.as_ref().unwrap()[0].is_none());
        }
    }
}

/// An empty payload: Java's `SoxReceiver.dispatch` throws on `msg.command()`; `run` prints
/// it and the session stays open (the response path is never reached).
#[test]
fn dispatch_empty_payload_throws_and_keeps_session() {
    let c = new_client();
    let ex = SoxExchange::new(&c);
    {
        let mut b = lock(&ex.batch);
        b.requests = Some(vec!['v' as i32]);
        b.responses = Some(vec![None]);
    }
    let e = receiver_dispatch(&ex, Msg::from_bytes(Vec::new())).unwrap_err();
    assert_eq!(e.to_java_string(), "java.lang.ArrayIndexOutOfBoundsException: Index 0 out of bounds for length 0");
    assert!(lock(&c.util).is_some(), "exchange must stay open");
}

fn receiver_dispatch(ex: &SoxExchange, m: Msg) -> Result<()> {
    super::sox_receiver::SoxReceiver::dispatch(ex, m)
}

/// A `cmd` message with the tree of component `id` (type `sys::void`) and the given
/// children, positioned at the command.
fn tree_msg_for(cmd: char, id: i32, children: &[i32]) -> Msg {
    msg(|b| {
        b.u1(cmd as i32);
        b.u1(0);
        b.u2(id);
        b.u1('t' as i32);
        b.u1(0);
        b.u1(0);
        b.str("nm").unwrap();
        b.u2(0);
        b.u1(0xff);
        b.u1(children.len() as i32);
        for &k in children {
            b.u2(k);
        }
    })
}

/// [`tree_msg_for`] positioned after the command and reply number (as `apply_to_cache`
/// gets it from `load`).
fn tree_for(cmd: char, id: i32, children: &[i32]) -> Msg {
    let mut m = tree_msg_for(cmd, id, children);
    m.read_u1().unwrap();
    m.read_u1().unwrap();
    m
}

fn client_with_tree(tree: &[(i32, &[i32])]) -> SoxClient {
    let c = new_client();
    lock(&c.util).as_mut().unwrap().schema = Some(sys_schema());
    for &(id, kids) in tree {
        c.apply_to_cache(&mut tree_for('C', id, kids)).unwrap();
    }
    c
}

/// `cacheRemove` removes a component and its descendants, nothing else.
#[test]
fn cache_remove_removes_subtree() {
    let c = client_with_tree(&[(1, &[]), (2, &[4]), (3, &[]), (4, &[]), (6, &[])]);
    {
        let one = c.cache(1).unwrap();
        one.lock().children = vec![2, 3];
    }
    c.cache_remove(&c.cache(1).unwrap()).unwrap();
    for id in [1, 2, 3, 4] {
        assert!(c.cache(id).is_none(), "{} still cached", id);
    }
    assert!(c.cache(6).is_some());
}

/// A cyclic tree from the device: Java's unbounded recursion throws `StackOverflowError`
/// (a `java.lang.Error`); the port reports the same instead of aborting the process, and
/// keeps the components on the overflowing path cached.
#[test]
fn cache_remove_cycle_is_stack_overflow_error() {
    let c = client_with_tree(&[(5, &[5]), (7, &[8]), (8, &[7])]);
    let e = c.cache_remove(&c.cache(5).unwrap()).unwrap_err();
    assert_eq!(e.to_java_string(), "java.lang.StackOverflowError");
    assert!(e.is_jvm_error());
    assert!(c.cache(5).is_some());
    assert!(c.cache_remove(&c.cache(7).unwrap()).unwrap_err().is_jvm_error());
    assert!(c.cache(7).is_some() && c.cache(8).is_some());
}

/// Java's `setChildren` removes the vanished children before it stores the new list, so a
/// self-listing component overflows and keeps its old children; on the receiver thread the
/// `StackOverflowError` is not caught by `dispatchEvent`'s `catch (Exception e)`.
#[test]
fn tree_event_on_cyclic_tree_raises_stack_overflow() {
    let c = client_with_tree(&[(5, &[5])]);
    let ex = SoxExchange::new(&c);
    let e = receiver_dispatch(&ex, tree_msg_for('e', 5, &[])).unwrap_err();
    assert!(e.is_jvm_error());
    assert_eq!(c.cache(5).unwrap().children_ids(), vec![5]);
}
