//! Regression tests for behaviour of `sedona.dasp` that the transcript tests do not reach:
//! name resolution and IPv6 peers, releasing the port on close, port range checks, the
//! session a received message keeps, test hooks after a close, and panics in user callbacks.
//! The expected values are what the Java client does (checked with JDK 21).  Uses only
//! ephemeral ports, so no VM lock.

use sedona::util::user_util;
use sedona_sox::dasp::{
    DaspAcceptor, DaspOptions, DaspSession, DaspSessionListener, DaspSocket, DaspTestHooks,
    DefaultDaspTestHooks,
};
use sedona_sox::java::inet;
use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use std::sync::Arc;
use std::time::{Duration, Instant};

struct Acceptor;

impl DaspAcceptor for Acceptor {
    fn credentials(&self, u: &str) -> Option<Vec<u8>> {
        (u == "bob").then(|| user_util::credentials("bob", "secret").to_vec())
    }

    fn options(&self) -> DaspOptions {
        DaspOptions::new()
    }
}

fn server(q_mode: i32) -> (Arc<DaspSocket>, i32) {
    let s = DaspSocket::open(-1, Some(Arc::new(Acceptor)), q_mode).unwrap();
    let port = s.port().unwrap();
    (s, port)
}

fn wait_until(mut f: impl FnMut() -> bool) -> bool {
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(3) {
        if f() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}

/// `InetAddress.getByName("localhost")` is `127.0.0.1` (IPv4 first), and connecting to it
/// works even where the resolver lists `::1` first.
#[test]
fn connect_localhost() {
    let (srv, port) = server(DaspSocket::SESSION_QUEUING);
    let addr = inet::get_by_name("localhost").unwrap();
    assert_eq!(addr, IpAddr::V4(Ipv4Addr::LOCALHOST));
    let cli = DaspSocket::open(-1, None, DaspSocket::SESSION_QUEUING).unwrap();
    let c = cli.connect(addr, port, "bob", "secret").unwrap();
    // the dual-stack server reports the IPv4 client as IPv4, not ::ffff:127.0.0.1
    let s = srv.session(c.remote_id()).unwrap();
    assert_eq!(s.host, Some(IpAddr::V4(Ipv4Addr::LOCALHOST)));
    c.close();
    cli.close();
    srv.close();
}

/// `new DatagramSocket()` is dual-stack: IPv6 peers work like IPv4 ones.
#[test]
fn connect_ipv6_loopback() {
    if UdpSocket::bind("[::1]:0").is_err() {
        eprintln!("SKIPPED: no IPv6 loopback");
        return;
    }
    let (srv, port) = server(DaspSocket::SESSION_QUEUING);
    let cli = DaspSocket::open(-1, None, DaspSocket::SESSION_QUEUING).unwrap();
    let v6: IpAddr = "::1".parse().unwrap();
    let c = cli.connect(v6, port, "bob", "secret").unwrap();
    let s = srv.session(c.remote_id()).unwrap();
    assert_eq!(s.host, Some(v6));
    c.send(b"hi").unwrap();
    let m = s.receive(2000).unwrap().unwrap();
    assert_eq!(m.payload(), b"hi");
    c.close();
    cli.close();
    srv.close();
}

/// `DatagramSocket.close()` frees the port at once: it can be bound again right after
/// `DaspSocket::close` returns, while the socket is still referenced.
#[test]
fn close_releases_port() {
    let s = DaspSocket::open(-1, None, DaspSocket::SESSION_QUEUING).unwrap();
    let port = s.port().unwrap();
    std::thread::sleep(Duration::from_millis(300));
    s.close();
    let again = UdpSocket::bind(("0.0.0.0", port as u16));
    assert!(again.is_ok(), "port {} still in use after close: {:?}", port, again.err());
    drop(again);
    // and a DaspSocket can reopen the same fixed port
    let s2 = DaspSocket::open(port, None, DaspSocket::SESSION_QUEUING).unwrap();
    assert_eq!(s2.port().unwrap(), port);
    s2.close();
    drop(s);
}

/// `new DatagramSocket(70000)`: `IllegalArgumentException: port out of range:70000`.
#[test]
fn open_port_out_of_range() {
    let e = DaspSocket::open(70000, None, DaspSocket::SESSION_QUEUING).err().unwrap();
    assert_eq!(e.class_name(), "java.lang.IllegalArgumentException");
    assert_eq!(e.message(), "port out of range:70000");
}

/// `DatagramPacket.setPort(70000)` throws an unchecked `IllegalArgumentException` out of
/// `connect` (the session is not shut down with an I/O cause).
#[test]
fn connect_port_out_of_range() {
    let cli = DaspSocket::open(-1, None, DaspSocket::SESSION_QUEUING).unwrap();
    let e = cli.connect(IpAddr::V4(Ipv4Addr::LOCALHOST), 70000, "bob", "secret").unwrap_err();
    assert_eq!(e.class_name(), "java.lang.IllegalArgumentException");
    assert_eq!(e.message(), "Port out of range:70000");
    cli.close();
}

/// Socket queuing: a datagram dequeued after its session was closed by the remote still
/// answers `session()` with that (closed) session, and replying through it fails like Java.
#[test]
fn message_keeps_closed_session() {
    let (srv, port) = server(DaspSocket::SOCKET_QUEUING);
    let cli = DaspSocket::open(-1, None, DaspSocket::SESSION_QUEUING).unwrap();
    let c = cli.connect(IpAddr::V4(Ipv4Addr::LOCALHOST), port, "bob", "secret").unwrap();
    let sid = c.remote_id();
    c.send(b"last words").unwrap();
    // wait for the datagram to be acked, then close
    assert!(wait_until(|| srv.session(sid).is_some_and(|s| s.num_received() > 0)));
    c.close();
    assert!(wait_until(|| srv.session(sid).is_none()));

    let m = srv.receive(2000).unwrap().unwrap();
    assert_eq!(m.payload(), b"last words");
    let s = m.session().expect("the message keeps its session");
    assert!(s.is_closed());
    assert_eq!(s.id, sid);
    let e = s.send(b"reply").unwrap_err();
    assert_eq!(e.message(), "DaspSession is closed: remote endpoint sent close (-1)");
    cli.close();
    srv.close();
}

/// `DaspTestHooks.session()` still answers the session once it is closed and dropped.
#[test]
fn test_hooks_keep_session() {
    let (srv, port) = server(DaspSocket::SESSION_QUEUING);
    let cli = DaspSocket::open(-1, None, DaspSocket::SESSION_QUEUING).unwrap();
    let hooks: Arc<dyn DaspTestHooks> = Arc::new(DefaultDaspTestHooks::new());
    let mut options = DaspOptions::new();
    options.set_test(hooks.clone());
    let c = cli.connect_with(IpAddr::V4(Ipv4Addr::LOCALHOST), port, "bob", "secret", Some(&options)).unwrap();
    let id = c.id;
    c.close();
    drop(c);
    let s = hooks.session().expect("hooks keep their session");
    assert_eq!(s.id, id);
    assert!(s.is_closed());
    cli.close();
    srv.close();
}

struct PanickingListener;

impl DaspSessionListener for PanickingListener {
    fn dasp_session_closed(&self, _session: &DaspSession) {
        panic!("listener panic (expected by the test)");
    }
}

/// A panicking session listener does not leave the session half closed (Java catches and
/// prints the exception), and does not kill the receiver thread that called it.
#[test]
fn listener_panic_is_contained() {
    let (srv, port) = server(DaspSocket::SESSION_QUEUING);
    let cli = DaspSocket::open(-1, None, DaspSocket::SESSION_QUEUING).unwrap();
    let local = IpAddr::V4(Ipv4Addr::LOCALHOST);

    // on the caller's thread
    let c = cli.connect(local, port, "bob", "secret").unwrap();
    let s = srv.session(c.remote_id()).unwrap();
    *c.listener.lock().unwrap() = Some(Arc::new(PanickingListener));
    // and on the server's receiver thread (the client's close arrives there)
    *s.listener.lock().unwrap() = Some(Arc::new(PanickingListener));
    c.close();
    assert!(c.is_closed());
    assert!(cli.session(c.id).is_none(), "session freed from the socket table");
    let t = Instant::now();
    assert!(c.receive(-1).is_err(), "receive queue killed");
    assert!(t.elapsed() < Duration::from_secs(1));
    assert!(wait_until(|| s.is_closed() && srv.session(s.id).is_none()));

    // the server's receiver is still alive
    let c2 = cli.connect(local, port, "bob", "secret").unwrap();
    c2.send(b"still here").unwrap();
    let s2 = srv.session(c2.remote_id()).unwrap();
    assert_eq!(s2.receive(2000).unwrap().unwrap().payload(), b"still here");
    c2.close();
    cli.close();
    srv.close();
}

/// Discovery sends to the IPv4 and the IPv6 multicast group both succeed, as with the
/// JDK's dual-stack socket (a failed send would print with `trace_send` on and stop).
#[test]
fn discover_sends_both_families() {
    let s = DaspSocket::open(-1, None, DaspSocket::SESSION_QUEUING).unwrap();
    let iface = s.interfaces()[0].clone();
    for addr in ["239.255.18.76", "ff02::1"] {
        let a: IpAddr = addr.parse().unwrap();
        let p = sedona_sox::dasp::DatagramPacket::to(vec![0x90, 0, 0, 0, 0], 5, a, 47999);
        if let Err(e) = iface.send(&p) {
            // a host without a multicast route for that family; the JDK fails the same way
            assert!(a.is_ipv6(), "send to {} failed: {}", a, e);
            eprintln!("note: send to {} failed: {}", a, e);
        }
    }
    s.close();
}
