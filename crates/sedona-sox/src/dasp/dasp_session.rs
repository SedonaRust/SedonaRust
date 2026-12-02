//! Port of `sedona.dasp.DaspSession`.  Owner: track (a).
//!
//! Always handled as `Arc<DaspSession>` (the socket table, the house-keeping thread, the
//! `SoxExchange`, a `DaspTestHooks` and the caller share it; tests compare sessions by
//! identity with `Arc::ptr_eq`).  The constructor binds `test.session` to it.
//!
//! The Java fields are read and written from three threads (caller, receiver,
//! house-keeping) with almost no locking (`volatile isClosed`, plain ints elsewhere).  Here
//! counters and tuned values are atomics, strings and objects are behind `Mutex`es, and
//! the three helpers carry their own locks (see `DESIGN.md` §3.3 for the lock order and
//! the "no dasp lock held while shutting down / calling the listener" rule).
//!
//! Java's `shutdown` is `synchronized (this)`: a second caller waits until the first has
//! finished (listener included) and then returns.  Here the first caller wins a
//! compare-exchange on `is_closed` and a second caller returns at once.

use super::dasp_const::*;
use super::receive_queue::{FullException, ReceiveQueue};
use super::receive_window::ReceiveWindow;
use super::send_window::SendWindow;
use super::{DaspMessage, DaspMsg, DaspOptions, DaspSocket, DaspSocketInterface, DaspTestHooks};
use crate::error::{Error, Result};
use sedona::util::sha1::sha1;
use sedona::util::text_util::int_to_hex_string_min;
use std::any::Any;
use std::fmt;
use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicI64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

/// `DaspSession.Listener`: listen for close.  Called once, on whichever thread closes the
/// session (caller, receiver or house keeping), with no dasp lock held.
pub trait DaspSessionListener: Send + Sync {
    fn dasp_session_closed(&self, session: &DaspSession);
}

/// Why a send through the socket did not happen.
#[derive(Debug, Clone)]
pub(crate) enum SendError {
    /// An `IOException` from the interface: the Java code prints it (when tracing) and
    /// calls `session.shutdown(e.getMessage())`; the caller does that once it holds no dasp
    /// lock.
    Shutdown(String),
    /// An unchecked exception (encoding: non-ASCII string, payload too large for the
    /// packet) that the Java code lets propagate to the caller of `send`.
    Raise(Error),
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// DaspSession models the client/server endpoint of a session.
pub struct DaspSession {
    /// local session id
    pub id: i32,
    /// true for client, false for server
    pub is_client: bool,
    /// false for client, true for server
    pub is_server: bool,
    /// associated socket
    pub socket: Arc<DaspSocket>,
    /// remote IP host address (`null` only in the white-box tests)
    pub host: Option<IpAddr>,
    /// remote IP port
    pub port: i32,
    /// white-box testing hooks
    pub test: Option<Arc<dyn DaspTestHooks>>,
    /// socket interface for session
    pub iface: Arc<dyn DaspSocketInterface>,
    /// whatever you want!
    pub user_data: Mutex<Option<Arc<dyn Any + Send + Sync>>>,
    /// listen for close
    pub listener: Mutex<Option<Arc<dyn DaspSessionListener>>>,
    /// trace messages for session
    pub trace_send: AtomicBool,
    /// trace messages for session
    pub trace_receive: AtomicBool,

    /// remote session id
    pub(crate) remote_id: AtomicI32,
    /// has the session been closed (the first `shutdown` wins a compare-exchange)
    pub(crate) is_closed: AtomicBool,
    /// number packets sent
    pub(crate) num_sent: AtomicI32,
    /// number packets received
    pub(crate) num_received: AtomicI32,
    /// number of retries
    pub(crate) num_retries: AtomicI32,
    /// why was the session closed (`"???"` until closed)
    pub(crate) close_cause: Mutex<String>,
    /// username
    pub(crate) user: Mutex<Option<String>>,
    /// password client side only
    pub(crate) pass: Mutex<Option<String>>,
    /// one-time nonce server side only
    pub(crate) nonce: Mutex<Option<Vec<u8>>>,
    /// receiving queue
    pub(crate) receive_queue: ReceiveQueue,
    /// receiving window
    pub(crate) receive_window: ReceiveWindow,
    /// sending window
    pub(crate) send_window: SendWindow,
    /// ms
    pub(crate) connect_timeout: i64,
    /// session tuned
    pub(crate) remote_receive_max: AtomicI32,
    /// session tuned
    pub(crate) ideal_max: AtomicI32,
    /// session tuned
    pub(crate) abs_max: AtomicI32,
    /// session tuned (ms)
    pub(crate) receive_timeout: AtomicI64,
    /// ticks we connected
    pub(crate) connect_time: i64,
    /// ms ticks
    pub(crate) last_send: AtomicI64,
    /// ms ticks
    pub(crate) last_receive: AtomicI64,
}

impl DaspSession {
    /// `static final boolean CLIENT = true`
    pub(crate) const CLIENT: bool = true;
    /// `static final boolean SERVER = false`
    pub(crate) const SERVER: bool = false;

    /// The protected constructor.  Reads the `dasp.*` options (a malformed number is a
    /// `NumberFormatException`), takes the socket from `iface`, and binds `options.test`.
    /// `host` is `None` only in the white-box tests.
    pub fn new(
        iface: &Arc<dyn DaspSocketInterface>,
        id: i32,
        host: Option<IpAddr>,
        port: i32,
        is_client: bool,
        options: &DaspOptions,
    ) -> Result<Arc<DaspSession>> {
        let socket = iface.dasp_socket().ok_or_else(|| Error::null_pointer("DaspSocketInterface.daspSocket is null"))?;
        let session_queue_max = options.option_int("dasp.sessionQueueMax", SESSION_QUEUE_MAX)?;
        let send_window = SendWindow::new(socket.rand.next_int());
        let ideal_max = options.option_int("dasp.idealMax", IDEAL_MAX_DEF)?;
        let abs_max = options.option_int("dasp.absMax", ABS_MAX_DEF)?;
        let receive_timeout = options.option_long("dasp.receiveTimeout", RECEIVE_TIMEOUT_DEF)?;
        let connect_timeout = options.option_long("dasp.connectTimeout", CONNECT_TIMEOUT_VAL)?;
        let send_retry = options.option_long("dasp.sendRetry", SEND_RETRY_VAL)?;
        let max_send = options.option_int("dasp.maxSend", MAX_SEND)?;
        {
            let mut s = send_window.lock();
            s.send_retry = send_retry;
            s.max_send = max_send;
        }
        let now = Self::ticks();
        let test = options.test.clone();
        let session = Arc::new(DaspSession {
            id,
            is_client,
            is_server: !is_client,
            socket,
            host,
            port,
            test,
            iface: iface.clone(),
            user_data: Mutex::new(None),
            listener: Mutex::new(None),
            trace_send: AtomicBool::new(false),
            trace_receive: AtomicBool::new(false),
            remote_id: AtomicI32::new(0),
            is_closed: AtomicBool::new(false),
            num_sent: AtomicI32::new(0),
            num_received: AtomicI32::new(0),
            num_retries: AtomicI32::new(0),
            close_cause: Mutex::new("???".to_string()),
            user: Mutex::new(None),
            pass: Mutex::new(None),
            nonce: Mutex::new(None),
            receive_queue: ReceiveQueue::new(session_queue_max),
            receive_window: ReceiveWindow::new(),
            send_window,
            connect_timeout,
            remote_receive_max: AtomicI32::new(0),
            ideal_max: AtomicI32::new(ideal_max),
            abs_max: AtomicI32::new(abs_max),
            receive_timeout: AtomicI64::new(receive_timeout),
            connect_time: now,
            last_send: AtomicI64::new(0),
            last_receive: AtomicI64::new(now),
        });
        // test.session = this (strong, as in Java; see DaspTestHooksBase)
        if let Some(t) = &session.test {
            *lock(&t.hooks_base().session) = Some(session.clone());
        }
        Ok(session)
    }

    /// Get the remote endpoint's session id.
    pub fn remote_id(&self) -> i32 {
        self.remote_id.load(Ordering::SeqCst)
    }

    /// Get the session tuned ideal max number of bytes per packet (including DASP headers).
    pub fn ideal_max(&self) -> i32 {
        self.ideal_max.load(Ordering::SeqCst)
    }

    /// Get the session tuned absolute max number of bytes per packet (including DASP
    /// headers).
    pub fn abs_max(&self) -> i32 {
        self.abs_max.load(Ordering::SeqCst)
    }

    /// Get the local endpoint's max receiving window (number of messages): hardcoded to
    /// match the 32-bit mask in ReceiveWindow.
    pub fn local_receive_max(&self) -> i32 {
        RECEIVE_MAX_VAL
    }

    /// Get the session remote endpoint's max receiving window (number of messages).
    pub fn remote_receive_max(&self) -> i32 {
        self.remote_receive_max.load(Ordering::SeqCst)
    }

    /// Get elapsed time in milliseconds that will be tolerated without receiving any
    /// messages before the session times out.
    pub fn receive_timeout(&self) -> i64 {
        self.receive_timeout.load(Ordering::SeqCst)
    }

    /// Convenience for `send_range(buf, 0, buf.len())`.
    pub fn send(&self, buf: &[u8]) -> Result<()> {
        self.send_range(buf, 0, buf.len())
    }

    /// Send the datagram to the remote endpoint.  This method will block the calling thread
    /// if the sending window is full.  `DaspException("DaspSession is closed: " + cause)`
    /// once closed.
    pub fn send_range(&self, buf: &[u8], off: usize, len: usize) -> Result<()> {
        if self.is_closed() {
            return Err(Error::dasp(format!("DaspSession is closed: {}", self.close_cause())));
        }
        let end = off.checked_add(len).filter(|&e| e <= buf.len());
        let end = match end {
            Some(e) => e,
            None => return Err(super::dasp_msg::arraycopy_src_out_of_bounds(off.saturating_add(len), buf.len())),
        };
        self.send_window.send(self, buf[off..end].to_vec())
    }

    /// Receive a datagram from the remote endpoint.  This method blocks until a datagram has
    /// been received or a timeout occurs (`-1` forever).  Return `None` on timeout.  This
    /// method can only be called if using session queuing.
    pub fn receive(&self, timeout: i64) -> Result<Option<DaspMessage>> {
        if self.socket.q_mode != DaspSocket::SESSION_QUEUING {
            return Err(Error::illegal_state("not using session queuing mode"));
        }
        let msg = self.dequeue(timeout);
        if self.is_closed() {
            return Err(Error::dasp(format!("DaspSession is closed: {}", self.close_cause())));
        }
        match msg {
            None => Ok(None),
            Some(m) if m.msg_type != DATAGRAM => Err(Error::dasp(format!("Invalid message received: {}", m.msg_type))),
            Some(m) => Ok(Some(m)),
        }
    }

    /// Receive any type of message from the remote endpoint (session queueing only).
    pub fn receive_any(&self, timeout: i64) -> Result<Option<DaspMessage>> {
        if self.socket.q_mode != DaspSocket::SESSION_QUEUING {
            return Err(Error::illegal_state("not using session queueing mode"));
        }
        Ok(self.dequeue(timeout))
    }

    /// Return true if this session has been closed.
    pub fn is_closed(&self) -> bool {
        self.is_closed.load(Ordering::SeqCst)
    }

    /// Close the session (`close(-1, "close() api")`).
    pub fn close(&self) {
        self.close_with(-1, "close() api");
    }

    /// Return short message describing why connection was closed.
    pub fn close_cause(&self) -> String {
        lock(&self.close_cause).clone()
    }

    /// `close(int errorCode, String cause)`: close the session with the specified error
    /// code.  If errorCode is -1 then send twice (50 ms apart).  If `i32::MAX` then don't
    /// include errorCode field, but only send once.
    pub(crate) fn close_with(&self, error_code: i32, cause: &str) {
        // if already closed short circuit
        if self.is_closed() {
            return;
        }

        // build close message
        let mut close = DaspMsg::new();
        close.msg_type = CLOSE;
        close.session_id = self.remote_id();
        close.seq_num = 0xffff;
        if error_code != i32::MAX {
            close.error_code = error_code;
            if error_code == INCOMPATIBLE_VERSION {
                close.version = VERSION_VAL;
            }
        }

        // send close message (a close message always encodes)
        let _ = self.send_ctl(&close);

        // send normal close twice
        if error_code == -1 {
            std::thread::sleep(std::time::Duration::from_millis(50));
            let _ = self.send_ctl(&close);
        }

        // shutdown the session
        self.shutdown(cause);
    }

    /// Shutdown closes down the session and frees it from the socket tables - but doesn't
    /// send the remote endpoint a close message.  Notifies the listener (errors printed).
    /// Must be called with no dasp lock held.
    pub(crate) fn shutdown(&self, cause: &str) {
        // if already closed short circuit
        if self.is_closed.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).is_err() {
            return;
        }
        *lock(&self.close_cause) = cause.to_string();

        // Notify listener that session is closing
        let listener = lock(&self.listener).clone();
        if let Some(l) = listener {
            // `catch (Exception e) { e.printStackTrace(); }`: a panicking listener (reported
            // by the panic hook) must not leave the session half closed
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| l.dasp_session_closed(self)));
        }

        // remove from socket table
        self.socket.free(self);

        // kill send and receive queues
        self.send_window.kill();
        self.receive_queue.kill();
    }

    /// Send a control message (no window): an I/O failure shuts the session down, an
    /// encoding failure is returned.
    fn send_ctl(&self, msg: &DaspMsg) -> Result<()> {
        match self.send_msg(msg) {
            Ok(()) => Ok(()),
            Err(SendError::Shutdown(cause)) => {
                self.shutdown(&cause);
                Ok(())
            }
            Err(SendError::Raise(e)) => Err(e),
        }
    }

    ////////////////////////////////////////////////////////////////
    // Client Handshake
    ////////////////////////////////////////////////////////////////

    /// Client handshake: hello, then challenge/authenticate or welcome.
    pub(crate) fn connect(&self) -> Result<()> {
        // send hello, receive response
        let res = self.hello()?;

        // process challenge (or close, welcome)
        let welcome = match res.msg_type {
            CLOSE => return Err(Error::dasp_code("Connection denied", res.error_code)),
            CHALLENGE => {
                self.remote_id.store(res.remote_id(), Ordering::SeqCst);
                self.authenticate(&res)?
            }
            WELCOME => {
                self.remote_id.store(res.remote_id(), Ordering::SeqCst);
                res
            }
            t => return Err(Error::dasp(format!("Unexpected response to hello {}", t))),
        };

        // process welcome
        match welcome.msg_type {
            CLOSE => Err(Error::dasp_code("Connection denied ", welcome.error_code)),
            WELCOME => self.tune(&welcome),
            t => Err(Error::dasp(format!("Expected welcome, not {}", t))),
        }
    }

    /// Send hello up to 3 times and return the first response
    /// (`DaspException("No response from hello")`).
    pub(crate) fn hello(&self) -> Result<DaspMsg> {
        // build hello
        let mut hello = DaspMsg::new();
        hello.msg_type = HELLO;
        hello.session_id = 0xffff;
        hello.seq_num = self.send_window.cur_seq_num();
        hello.remote_id = self.id;
        hello.version = VERSION_VAL;
        hello.ideal_max = self.ideal_max();
        hello.abs_max = self.abs_max();
        hello.receive_max = self.local_receive_max();
        hello.receive_timeout = self.receive_timeout();

        // wait for response
        let timeout = (self.connect_timeout / 3).max(1000);
        for _ in 0..3 {
            self.send_ctl(&hello)?;
            if let Some(res) = self.dequeue(timeout) {
                return Ok(res.msg);
            }
        }
        Err(Error::dasp("No response from hello"))
    }

    /// Answer the challenge (`DaspException("No response from authenticate")`,
    /// `DaspException("Unsupported algorithm", DIGEST_NOT_SUPPORTED)`).
    pub(crate) fn authenticate(&self, challenge: &DaspMsg) -> Result<DaspMsg> {
        // process challenge: the original's `algorithm != "SHA-1"` is a reference test
        if !challenge.digest_algorithm_is_default() {
            self.close_with(DIGEST_NOT_SUPPORTED, "digest not supported");
            return Err(Error::dasp_code("Unsupported algorithm", DIGEST_NOT_SUPPORTED));
        }

        // compute digest
        let user = lock(&self.user).clone();
        let pass = lock(&self.pass).clone();
        let cred = sha1(
            format!("{}:{}", user.as_deref().unwrap_or("null"), pass.as_deref().unwrap_or("null")).as_bytes(),
        );
        let nonce = challenge.nonce().ok_or_else(|| Error::null_pointer("challenge has no nonce"))?;
        let mut data = cred.to_vec();
        data.extend_from_slice(nonce);
        let digest = sha1(&data);

        // build authenticate message
        let mut auth = DaspMsg::new();
        auth.msg_type = AUTHENTICATE;
        auth.session_id = self.remote_id();
        auth.seq_num = self.send_window.cur_seq_num();
        auth.username = user;
        auth.digest = Some(digest.to_vec());

        // wait for response
        let timeout = (self.connect_timeout / 3).max(1000);
        for _ in 0..3 {
            self.send_ctl(&auth)?;
            let res = self.dequeue(timeout);
            // If multiple hello messages were sent, we might receive a second
            // challenge response. Drop it.
            if let Some(res) = res {
                if res.msg_type != CHALLENGE {
                    return Ok(res.msg);
                }
            }
        }
        Err(Error::dasp("No response from authenticate"))
    }

    ////////////////////////////////////////////////////////////////
    // Server Handshake
    ////////////////////////////////////////////////////////////////

    /// Server side: process hello, send the challenge (on the receiver thread).
    pub(crate) fn challenge(&self, hello: &DaspMsg) -> Result<()> {
        // process hello
        self.remote_id.store(hello.remote_id(), Ordering::SeqCst);
        if hello.version() != VERSION_VAL {
            self.close_with(INCOMPATIBLE_VERSION, "incompatible version");
            return Ok(());
        }
        self.tune(hello)?;

        // generate a nonce
        let nonce: Vec<u8> = (0..10).map(|_| self.socket.rand.next_int() as u8).collect();
        *lock(&self.nonce) = Some(nonce.clone());

        // build challenge message
        let mut chal = DaspMsg::new();
        chal.msg_type = CHALLENGE;
        chal.session_id = self.remote_id();
        chal.seq_num = self.send_window.cur_seq_num();
        chal.remote_id = self.id;
        chal.nonce = Some(nonce);

        // send it once
        self.send_ctl(&chal)
    }

    /// Server side: check the digest, send welcome or close (on the receiver thread).
    pub(crate) fn welcome(&self, auth: &DaspMsg) -> Result<()> {
        // authenticate
        let ok = match self.check_digest(auth) {
            Ok(ok) => ok,
            Err(e) => {
                e.print_stack_trace();
                false
            }
        };

        // if not authenticated
        if !ok {
            self.close_with(NOT_AUTHENTICATED, "not authenticated");
            return Ok(());
        }

        // build welcome
        let mut welcome = DaspMsg::new();
        welcome.msg_type = WELCOME;
        welcome.session_id = self.remote_id();
        welcome.seq_num = self.send_window.cur_seq_num();
        welcome.remote_id = self.id;
        welcome.ideal_max = self.ideal_max();
        welcome.abs_max = self.abs_max();
        welcome.receive_max = self.local_receive_max();
        welcome.receive_timeout = self.receive_timeout();

        // send welcome
        self.send_ctl(&welcome)
    }

    /// The `try` block of `welcome`: the Java code's NullPointerExceptions (no acceptor, no
    /// username, no nonce, no digest) are caught and printed there.
    fn check_digest(&self, auth: &DaspMsg) -> Result<bool> {
        let acceptor = self.socket.acceptor.clone().ok_or_else(|| Error::null_pointer("acceptor is null"))?;
        let username = auth.username().ok_or_else(|| Error::null_pointer("username is null"))?;
        let cred = match acceptor.credentials(username) {
            Some(c) => c,
            None => return Ok(false),
        };
        let nonce = lock(&self.nonce).clone().ok_or_else(|| Error::null_pointer("nonce is null"))?;
        let mut data = cred;
        data.extend_from_slice(&nonce);
        let expected = sha1(&data);
        let actual = auth.digest().ok_or_else(|| Error::null_pointer("digest is null"))?;
        Ok(actual == expected.as_slice())
    }

    ////////////////////////////////////////////////////////////////
    // Handshake Common
    ////////////////////////////////////////////////////////////////

    /// Adopt the remote endpoint's tuning (min of the maxes, max of the timeouts) and init
    /// the receive window with its sequence number.
    pub(crate) fn tune(&self, x: &DaspMsg) -> Result<()> {
        self.ideal_max.store(x.ideal_max().min(self.ideal_max()), Ordering::SeqCst);
        self.abs_max.store(x.abs_max().min(self.abs_max()), Ordering::SeqCst);
        self.remote_receive_max.store(x.receive_max(), Ordering::SeqCst);
        self.receive_timeout.store(x.receive_timeout().max(self.receive_timeout()), Ordering::SeqCst);
        self.send_window.lock().send_size = x.receive_max();
        self.receive_window.init(x.seq_num)
    }

    ////////////////////////////////////////////////////////////////
    // Dispatch
    ////////////////////////////////////////////////////////////////

    /// Dispatch a message for this session - this callback occurs on the DaspSocket
    /// Receiver thread.
    pub(crate) fn dispatch(&self, msg: DaspMessage) -> Result<()> {
        // test hooks to drop received packets
        if let Some(t) = &self.test {
            if !t.receive(msg.msg_type, msg.seq_num, &msg.payload) {
                return Ok(());
            }
        }

        // increment counter
        self.num_received.fetch_add(1, Ordering::SeqCst);

        // keep track of last time we message is received
        self.last_receive.store(Self::ticks(), Ordering::SeqCst);

        // authenticate is always immediately
        // processed on the receiver thread
        if msg.msg_type == AUTHENTICATE {
            return self.welcome(&msg);
        }

        // let send window check for acks
        self.send_window.check_ack_headers(msg.ack, msg.ack_more.as_deref());

        // if not within the receiving window then toss it
        if msg.msg_type == DATAGRAM && !self.receive_window.receive(msg.seq_num)? {
            return Ok(());
        }

        // these message types just get stuck onto the queue
        match msg.msg_type {
            // these get stuck on the queue during handshake
            // so the connecting thread can do the processing
            CHALLENGE | WELCOME => self.enqueue(msg),

            // close gets stuck on the queue during handshake
            // so the connecting thread can do the processing,
            // but we also shutdown the session (we don't use
            // close b/c we don't need to send the close msg)
            CLOSE => {
                let err = msg.error_code;
                self.enqueue(msg);
                self.shutdown(&format!("remote endpoint sent close ({})", err));
            }

            // datagrams always stuck on the queue to
            // be dequeued in the receive method
            DATAGRAM => {
                if self.socket.q_mode == DaspSocket::SOCKET_QUEUING {
                    let mut msg = msg;
                    msg.hold_session();
                    self.socket.enqueue(msg);
                } else {
                    self.enqueue(msg);
                }
            }

            // keep alives don't need further processing
            KEEPALIVE => {}

            // huh?
            t => jprintln!("DaspSession unexpected msgType={}", t),
        }
        Ok(())
    }

    /// Enqueue a message for the session - if the queue is full then we assume something
    /// bad has happened to the application processing this queue, so we kill the session
    /// (we never want to block the socket receiver thread).
    /// `receiveQueue.dequeue(timeout)`; the message then holds its session strongly (see
    /// `DaspMessage`).
    fn dequeue(&self, timeout: i64) -> Option<DaspMessage> {
        let mut m = self.receive_queue.dequeue(timeout)?;
        m.hold_session();
        Some(m)
    }

    pub(crate) fn enqueue(&self, msg: DaspMessage) {
        if let Err(FullException) = self.receive_queue.enqueue(msg) {
            jprintln!("ERROR: DaspSession queue full!");
            self.close_with(TIMEOUT, "receive queue full");
        }
    }

    ////////////////////////////////////////////////////////////////
    // HouseKeeping
    ////////////////////////////////////////////////////////////////

    /// House keeping is called every 100ms on a background thread shared by all sessions on
    /// a given socket.  House keeping is used to check for retries, acks, keep-alives, and
    /// timeouts.
    pub(crate) fn house_keeping(&self) -> Result<()> {
        let receive_timeout = self.receive_timeout();

        // if we haven't heard from the remote endpoint in a
        // while, then its curtains for this session
        if Self::ticks() - self.last_receive.load(Ordering::SeqCst) > receive_timeout {
            self.close_with(TIMEOUT, "receive timeout");
            return Ok(());
        }

        // check for retries, if we've had something enqueued
        // longer than receive time out, then the remote endpoint
        // isn't acking anymore and we close the session
        let oldest_packet = self.send_window.send_retries(self)?;
        if oldest_packet > receive_timeout {
            self.close_with(TIMEOUT, "unacked send timeout");
            return Ok(());
        }

        // send keep-alive if we have pending acks or
        // just haven't sent anything in a while
        if self.receive_window.unacked() || Self::ticks() - self.last_send.load(Ordering::SeqCst) > receive_timeout / 3 {
            self.keep_alive()?;
        }
        Ok(())
    }

    /// Send the keep alive message.
    pub(crate) fn keep_alive(&self) -> Result<()> {
        let mut keep_alive = DaspMsg::new();
        keep_alive.msg_type = KEEPALIVE;
        keep_alive.session_id = self.remote_id();
        keep_alive.seq_num = 0xffff;
        self.receive_window.set_ack_headers(&mut keep_alive, self.ideal_max());
        self.send_ctl(&keep_alive)
    }

    ////////////////////////////////////////////////////////////////
    // Utils
    ////////////////////////////////////////////////////////////////

    /// The protected `send(DaspMsg)`: stamp `lastSend`, apply the test hook, send through
    /// the socket.  Returns the failure of a send (see [`SendError`]).
    pub(crate) fn send_msg(&self, msg: &DaspMsg) -> std::result::Result<(), SendError> {
        self.last_send.store(Self::ticks(), Ordering::SeqCst);
        if let Some(t) = &self.test {
            if !t.send(msg.msg_type, msg.seq_num, &msg.payload) {
                return Ok(());
            }
        }
        self.socket.send_msg(self, msg)
    }

    /// `sedona.Env.ticks()`
    pub(crate) fn ticks() -> i64 {
        sedona::env::ticks()
    }

    pub fn uptime(&self) -> i64 {
        Self::ticks() - self.connect_time
    }
    pub fn last_send(&self) -> i64 {
        self.last_send.load(Ordering::SeqCst)
    }
    pub fn last_receive(&self) -> i64 {
        self.last_receive.load(Ordering::SeqCst)
    }
    pub fn num_sent(&self) -> i32 {
        self.num_sent.load(Ordering::SeqCst)
    }
    pub fn num_received(&self) -> i32 {
        self.num_received.load(Ordering::SeqCst)
    }
    pub fn num_retries(&self) -> i32 {
        self.num_retries.load(Ordering::SeqCst)
    }
    pub fn send_window_size(&self) -> i32 {
        self.send_window.lock().send_size
    }
    pub fn send_window_retry(&self) -> i64 {
        self.send_window.lock().send_retry
    }
    pub fn ack_times(&self) -> Vec<i32> {
        self.send_window.lock().ack_times.to_vec()
    }
}

impl fmt::Display for DaspSession {
    /// `Client [xxxx -> yyyy]` / `Server [...]`, ids as 4 hex digits.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}{} -> {}]",
            if self.is_client { "Client [" } else { "Server [" },
            int_to_hex_string_min(self.id, 4),
            int_to_hex_string_min(self.remote_id(), 4)
        )
    }
}

impl fmt::Debug for DaspSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}
