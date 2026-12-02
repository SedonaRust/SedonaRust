//! Port of `sedona.dasp.DaspSocketInterface` with its two inner thread classes.
//! Owner: track (a).
//!
//! The abstract class becomes a trait for the four abstract methods (`routes`, `send`,
//! `receive`, `close`) plus a [`DaspSocketInterfaceBase`] the implementor embeds for the
//! concrete half (socket back-reference, threads, the reusable send packet, counters).  The
//! concrete methods are inherent methods on `dyn DaspSocketInterface`.
//!
//! Threads (see `DESIGN.md` §3.1):
//!
//! * `Receiver` ("DaspSocketInterface.Receiver"): loops while the socket is alive, calling
//!   `receive` into a reusable `ABS_MAX_VAL` packet and `DaspSocket::dispatch`.  A receive
//!   that times out (`io::ErrorKind::WouldBlock` / `TimedOut`, the original's
//!   `SocketTimeoutException`) is ignored; any other error is printed if the socket is
//!   still alive.  Java stops the thread with `interrupt()` and by closing the socket; Rust
//!   cannot interrupt a blocking `recv_from`, so `receive` implementations must return
//!   within a bounded time (the default interface sets a read timeout) and the loop
//!   re-checks the alive flag.
//! * `HouseKeeping` ("DaspSocket.HouseKeeping"): every ~100 ms calls
//!   `DaspSession::house_keeping` on each session routed through this interface.
//!
//! Both are plain `std::thread`s, detached.  `stop` does not join them: it may run on one
//! of them, or on a thread holding a lock that a session listener called from them needs
//! (`SoxClient.close`); they notice the stop flag within one poll interval and exit.

use super::dasp_const::ABS_MAX_VAL;
use super::dasp_session::SendError;
use super::{DaspMsg, DaspSession, DaspSocket, DatagramPacket};
use crate::error::Error;
use std::any::Any;
use std::io;
use std::net::IpAddr;
use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::thread::JoinHandle;
use std::time::Duration;

/// DaspSocketInterface is used to route specific InetAddresses to an alternate socket
/// implementation.
pub trait DaspSocketInterface: Any + Send + Sync {
    /// The embedded concrete state.
    fn iface_base(&self) -> &DaspSocketInterfaceBase;

    /// Return if this interface is responsible for sending/receiving packets to the
    /// specified address.
    fn routes(&self, addr: IpAddr, port: i32) -> bool;

    /// Send the specified datagram packet.
    fn send(&self, p: &DatagramPacket) -> io::Result<()>;

    /// Receive the specified datagram packet.  This method should block until a packet has
    /// been read, or return `WouldBlock`/`TimedOut` after a bounded wait (see the module
    /// documentation).
    fn receive(&self, p: &mut DatagramPacket) -> io::Result<()>;

    /// Close down this socket interface.
    fn close(&self) -> io::Result<()>;
}

/// The concrete fields of the Java class.
#[derive(Debug)]
pub struct DaspSocketInterfaceBase {
    /// set by DaspSocket (`start`)
    pub(crate) dasp_socket: Mutex<Weak<DaspSocket>>,
    /// receiver thread
    pub(crate) receiver: Mutex<Option<JoinHandle<()>>>,
    /// house keeping thread
    pub(crate) house_keeping: Mutex<Option<JoinHandle<()>>>,
    /// reusable packet for sends; its mutex is the Java `synchronized (sendPacket)`
    pub(crate) send_packet: Mutex<DatagramPacket>,
    pub(crate) num_sent: AtomicI32,
    pub(crate) num_received: AtomicI32,
    pub(crate) num_retries: AtomicI32,
    /// `stop()` was called (the Java `interrupt()` of both threads)
    stopped: AtomicBool,
}

impl DaspSocketInterfaceBase {
    /// `DaspSocketInterface()`: allocates the `ABS_MAX_VAL` send packet.
    pub fn new() -> DaspSocketInterfaceBase {
        DaspSocketInterfaceBase {
            dasp_socket: Mutex::new(Weak::new()),
            receiver: Mutex::new(None),
            house_keeping: Mutex::new(None),
            send_packet: Mutex::new(DatagramPacket::new(ABS_MAX_VAL as usize)),
            num_sent: AtomicI32::new(0),
            num_received: AtomicI32::new(0),
            num_retries: AtomicI32::new(0),
            stopped: AtomicBool::new(false),
        }
    }
}

impl Default for DaspSocketInterfaceBase {
    fn default() -> Self {
        DaspSocketInterfaceBase::new()
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The message of a JDK `IOException` for an OS error: the text without Rust's
/// ` (os error N)` suffix.
pub(crate) fn io_message(e: &io::Error) -> String {
    let s = e.to_string();
    match s.rfind(" (os error ") {
        Some(i) if s.ends_with(')') => s[..i].to_string(),
        _ => s,
    }
}

/// `e.printStackTrace()` of an `IOException` from a socket.
fn print_io(e: &io::Error) {
    Error::from(io::Error::new(e.kind(), io_message(e))).print_stack_trace();
}

impl dyn DaspSocketInterface {
    /// Get the associated dasp socket for this interface.
    pub fn dasp_socket(&self) -> Option<Arc<DaspSocket>> {
        lock(&self.iface_base().dasp_socket).upgrade()
    }

    /// Start interface - called by `DaspSocket::add_interface`: remember the socket and
    /// start the receiver and house-keeping threads.
    pub fn start(self: &Arc<Self>, s: &Arc<DaspSocket>) {
        let base = self.iface_base();
        *lock(&base.dasp_socket) = Arc::downgrade(s);
        base.stopped.store(false, Ordering::SeqCst);

        let (iface, sock) = (self.clone(), s.clone());
        let receiver = std::thread::Builder::new()
            .name("DaspSocketInterface.Receiver".into())
            .spawn(move || receiver_loop(iface, sock));
        let (iface, sock) = (self.clone(), s.clone());
        let house_keeping = std::thread::Builder::new()
            .name("DaspSocket.HouseKeeping".into())
            .spawn(move || house_keeping_loop(iface, sock));
        match receiver {
            Ok(h) => *lock(&base.receiver) = Some(h),
            Err(e) => print_io(&e),
        }
        match house_keeping {
            Ok(h) => *lock(&base.house_keeping) = Some(h),
            Err(e) => print_io(&e),
        }
    }

    /// Stop and close down interface - called by `DaspSocket::close`: stop the background
    /// threads and give the implementation a chance to clean up (`close`, errors ignored).
    pub fn stop(&self) {
        let base = self.iface_base();
        // kill background threads (detached; they see the flag within a poll interval)
        base.stopped.store(true, Ordering::SeqCst);
        lock(&base.receiver).take();
        lock(&base.house_keeping).take();

        // give subclass chance to cleanup
        let _ = self.close();
    }

    pub fn num_sent(&self) -> i32 {
        self.iface_base().num_sent.load(Ordering::SeqCst)
    }

    pub fn num_received(&self) -> i32 {
        self.iface_base().num_received.load(Ordering::SeqCst)
    }

    pub fn num_retries(&self) -> i32 {
        self.iface_base().num_retries.load(Ordering::SeqCst)
    }

    /// DaspSessions route here to send a packet (`send(DaspSession, DaspMsg)`): encode into
    /// the shared send packet under its lock and `send` it.  On an I/O error the original
    /// prints it when tracing and calls `session.shutdown(e.getMessage())` *inside* the
    /// lock; here the error message is returned and the caller shuts the session down once
    /// it holds no dasp lock (`DESIGN.md` §3.3).
    pub(crate) fn send_session_msg(&self, session: &DaspSession, msg: &DaspMsg) -> Result<(), SendError> {
        let mut packet = lock(&self.iface_base().send_packet);
        packet.address = session.host;
        // DatagramPacket.setPort: IllegalArgumentException (unchecked: propagates)
        if !(0..=0xffff).contains(&session.port) {
            return Err(SendError::Raise(Error::illegal_argument(format!("Port out of range:{}", session.port))));
        }
        packet.port = session.port;
        let len = msg.encode(&mut packet.data).map_err(SendError::Raise)?;
        packet.length = len;
        if packet.address.is_none() {
            // DatagramSocket.send of a packet with a null address
            return Err(SendError::Raise(Error::illegal_argument("Address not set")));
        }
        match self.send(&packet) {
            Ok(()) => Ok(()),
            Err(e) => {
                let message = io_message(&e);
                if self.dasp_socket().is_some_and(|s| s.trace_send.load(Ordering::SeqCst)) {
                    jprintln!("ERROR: DaspSocket error on send - {}", message);
                    print_io(&e);
                }
                Err(SendError::Shutdown(message))
            }
        }
    }

    /// Downcast helper (`(DefaultDaspSocketInterface)interfaces[0]` in `DaspSocket.port()`).
    pub fn as_any(&self) -> &dyn Any {
        self
    }

    fn is_stopped(&self) -> bool {
        self.iface_base().stopped.load(Ordering::SeqCst)
    }
}

/// `Receiver.run()`: a background thread which reads packets from the UDP socket and
/// dispatches them for processing.
fn receiver_loop(iface: Arc<dyn DaspSocketInterface>, sock: Arc<DaspSocket>) {
    // reusable datagram
    let mut packet = DatagramPacket::new(ABS_MAX_VAL as usize);

    // loop forever receiving messages
    while sock.is_alive.load(Ordering::SeqCst) && !iface.is_stopped() {
        // receive packet
        packet.length = packet.data.len();
        let received = match panic::catch_unwind(AssertUnwindSafe(|| iface.receive(&mut packet))) {
            Ok(r) => r,
            // a panicking interface implementation (reported by the panic hook)
            Err(_) => continue,
        };
        match received {
            Ok(()) => {}
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => continue,
            Err(e) => {
                if sock.is_alive.load(Ordering::SeqCst) && !iface.is_stopped() {
                    print_io(&e);
                    // do not spin on a persistent error
                    std::thread::sleep(Duration::from_millis(10));
                }
                continue;
            }
        }

        // dispatch; `catch (Throwable e)`: a panic in user code reached from here (a
        // session listener, test hooks, the acceptor) is reported by the panic hook and the
        // receiver goes on
        match panic::catch_unwind(AssertUnwindSafe(|| sock.dispatch(&iface, &packet))) {
            Ok(Ok(())) | Err(_) => {}
            Ok(Err(e)) => {
                if sock.is_alive.load(Ordering::SeqCst) {
                    e.print_stack_trace();
                }
            }
        }
    }
}

/// `HouseKeeping.run()`: periodically walk all the sessions and give them a chance to do
/// house keeping chores such as retries, keep-alives, and timeouts.  We try to run
/// housekeeping every 100ms.
fn house_keeping_loop(iface: Arc<dyn DaspSocketInterface>, sock: Arc<DaspSocket>) {
    let me = Arc::as_ptr(&iface) as *const ();
    while sock.is_alive.load(Ordering::SeqCst) && !iface.is_stopped() {
        let t1 = sedona::env::ticks();

        // call house keeping callback on each session
        for session in sock.sessions() {
            if Arc::as_ptr(&session.iface) as *const () == me {
                // per-session `catch (Throwable e)`: a panic in user code (listener, test
                // hooks) is reported by the panic hook and the other sessions still run
                match panic::catch_unwind(AssertUnwindSafe(|| session.house_keeping())) {
                    Ok(Ok(())) | Err(_) => {}
                    Ok(Err(e)) => {
                        if sock.is_alive.load(Ordering::SeqCst) {
                            e.print_stack_trace();
                        }
                    }
                }
            }
        }

        // attempt to run every 100ms
        let t2 = sedona::env::ticks();
        let snooze = 100 - (t2 - t1);
        if snooze > 5 {
            std::thread::sleep(Duration::from_millis(snooze as u64));
        }
    }
}
