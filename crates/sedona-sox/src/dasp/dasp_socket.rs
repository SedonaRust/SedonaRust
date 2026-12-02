//! Port of `sedona.dasp.DaspSocket`.  Owner: track (a).
//!
//! Always handled as `Arc<DaspSocket>`: the interfaces' threads, every session and every
//! `SoxClient` hold it.  It lives until `close()` (which stops the threads and shuts every
//! session down, breaking the session <-> socket references); like the Java object, an
//! unclosed socket keeps its threads running for the life of the process.
//!
//! Locks: `sessions` is the Java `synchronized (sessions)`; `interfaces` the
//! `interfacesLock`.  Neither is held while calling into a session or an interface (copy the
//! list first, as `sessions()` / `interfaces()` do in Java).  The session table is a std
//! `HashMap`: its iteration order (Java: `HashMap<Integer, _>`, i.e. ascending id modulo the
//! table size) only decides the order in which `close` and house keeping visit sessions,
//! which nothing observes.

use super::dasp_const::*;
use super::dasp_msg::index_out_of_bounds;
use super::dasp_session::SendError;
use super::receive_queue::ReceiveQueue;
use super::{
    DaspAcceptor, DaspMessage, DaspMsg, DaspOptions, DaspSession, DaspSocketInterface, DatagramPacket,
    DefaultDaspSocketInterface, DiscoveredNode,
};
use crate::error::{Error, Result};
use crate::java::{inet, JavaRandom};
use sedona::util::time_zone::TimeZone;
use sedona::util::Exception;
use sedona::Buf;
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// DaspSocket manages a UDP socket which is used by multiple client and/or server sessions.
pub struct DaspSocket {
    /// debug option (`dasp.traceSend`)
    pub trace_send: AtomicBool,
    /// debug option (`dasp.traceReceive`)
    pub trace_receive: AtomicBool,
    /// for server side authentication
    pub(crate) acceptor: Option<Arc<dyn DaspAcceptor>>,
    /// to keep receiver alive
    pub(crate) is_alive: AtomicBool,
    /// network interfaces (`interfacesLock`)
    pub(crate) interfaces: Mutex<Vec<Arc<dyn DaspSocketInterface>>>,
    /// id -> DaspSession
    pub(crate) sessions: Mutex<HashMap<i32, Arc<DaspSession>>>,
    /// randomizer
    pub(crate) rand: JavaRandom,
    /// session or socket queueing mode
    pub(crate) q_mode: i32,
    /// used for socket queuing
    pub(crate) queue: ReceiveQueue,
    /// collects responses to discover msg (`null` until the first `discover`)
    pub(crate) discovered: Mutex<Option<Vec<DiscoveredNode>>>,
}

impl DaspSocket {
    pub const SOCKET_QUEUING: i32 = 13;
    pub const SESSION_QUEUING: i32 = 14;

    /// Open a socket to use for DASP communication.  If port is -1 then an ephemeral port is
    /// allocated.  In order to accept new incoming server sessions, then an acceptor must be
    /// passed in to process authentications.  If acceptor is `None`, then this socket may
    /// only be used for client side sessions.
    ///
    /// DaspSockets are configured in either socket or session queuing mode.  In session
    /// queuing mode datagrams received are placed onto a queue per session and received via
    /// `DaspSession::receive()`.  Session queuing mode is required by SoxClient.  In socket
    /// queuing mode datagrams are placed onto a single queue shared by all sessions and
    /// received via `DaspSocket::receive()`.
    ///
    /// `IllegalArgumentException("invalid queueingMode")` for any other mode.
    pub fn open(port: i32, acceptor: Option<Arc<dyn DaspAcceptor>>, queuing_mode: i32) -> Result<Arc<DaspSocket>> {
        if queuing_mode != Self::SOCKET_QUEUING && queuing_mode != Self::SESSION_QUEUING {
            return Err(Error::illegal_argument("invalid queueingMode"));
        }
        let s = DaspSocket::new(acceptor, queuing_mode)?;
        s.add_interface(Arc::new(DefaultDaspSocketInterface::new(port)?));
        Ok(s)
    }

    /// The protected constructor: a socket with no interface yet (add one with
    /// [`DaspSocket::add_interface`]).  Reads `dasp.socketQueueMax`, `dasp.traceSend` and
    /// `dasp.traceReceive` from the acceptor's options (or `Env`).
    pub fn new(acceptor: Option<Arc<dyn DaspAcceptor>>, q_mode: i32) -> Result<Arc<DaspSocket>> {
        let options = match &acceptor {
            Some(a) => a.options(),
            None => DaspOptions::env(),
        };
        let queue = ReceiveQueue::new(options.option_int("dasp.socketQueueMax", SOCKET_QUEUE_MAX)?);
        let trace_send = options.option_bool("dasp.traceSend", false);
        let trace_receive = options.option_bool("dasp.traceReceive", false);
        Ok(Arc::new(DaspSocket {
            trace_send: AtomicBool::new(trace_send),
            trace_receive: AtomicBool::new(trace_receive),
            acceptor,
            is_alive: AtomicBool::new(true),
            interfaces: Mutex::new(Vec::new()),
            sessions: Mutex::new(HashMap::with_capacity(300)),
            rand: JavaRandom::new(),
            q_mode,
            queue,
            discovered: Mutex::new(None),
        }))
    }

    /// Return if this socket is setup for session based queuing or socket based queuing.
    pub fn queuing_mode(&self) -> i32 {
        self.q_mode
    }

    /// Get the acceptor configured to authenticate server sessions.
    pub fn acceptor(&self) -> Option<Arc<dyn DaspAcceptor>> {
        self.acceptor.clone()
    }

    /// Get the list interfaces for this socket.
    pub fn interfaces(&self) -> Vec<Arc<dyn DaspSocketInterface>> {
        lock(&self.interfaces).clone()
    }

    /// Get the network interface used to route packets to the specified address (the last
    /// added interface that routes it).  `IllegalStateException` (no message) if none.
    pub fn route(&self, addr: IpAddr, port: i32) -> Result<Arc<dyn DaspSocketInterface>> {
        self.interfaces().into_iter().rev().find(|i| i.routes(addr, port)).ok_or_else(Error::illegal_state_bare)
    }

    /// Get ALL network interfaces able to route packets to the specified address.
    /// `IllegalStateException(" no interfaces for addr, port")` if none.
    pub fn all_routes(&self, addr: IpAddr, port: i32) -> Result<Vec<Arc<dyn DaspSocketInterface>>> {
        let r: Vec<_> = self.interfaces().into_iter().rev().filter(|i| i.routes(addr, port)).collect();
        if r.is_empty() {
            return Err(Error::illegal_state(" no interfaces for addr, port"));
        }
        Ok(r)
    }

    /// Bind the specified interface to this socket (and start it).
    pub fn add_interface(self: &Arc<Self>, iface: Arc<dyn DaspSocketInterface>) {
        let mut ifaces = lock(&self.interfaces);
        ifaces.push(iface.clone());
        iface.start(self);
    }

    /// Unbind the specified interface from this socket.
    pub fn remove_interface(&self, iface: &Arc<dyn DaspSocketInterface>) {
        let target = Arc::as_ptr(iface) as *const ();
        lock(&self.interfaces).retain(|i| Arc::as_ptr(i) as *const () != target);
    }

    /// Get the list of all open sessions associated with this socket.
    pub fn sessions(&self) -> Vec<Arc<DaspSession>> {
        lock(&self.sessions).values().cloned().collect()
    }

    /// Get a session by sessionId or return `None`.
    pub fn session(&self, id: i32) -> Option<Arc<DaspSession>> {
        lock(&self.sessions).get(&id).cloned()
    }

    /// Get the local port this socket is bound to (`interfaces[0]` must be the default
    /// interface: `ClassCastException` otherwise).
    pub fn port(&self) -> Result<i32> {
        let ifaces = self.interfaces();
        let first = ifaces.first().ok_or_else(|| index_out_of_bounds(0, 0))?;
        match first.as_any().downcast_ref::<DefaultDaspSocketInterface>() {
            Some(d) => Ok(d.local_port()),
            None => Err(Error::Java(Exception::new(
                "java.lang.ClassCastException",
                "class cannot be cast to class sedona.dasp.DefaultDaspSocketInterface",
            ))),
        }
    }

    /// Return if this socket has been closed.
    pub fn is_closed(&self) -> bool {
        !self.is_alive.load(Ordering::SeqCst)
    }

    /// Close the socket and all its associated sessions.
    pub fn close(&self) {
        // close all sessions
        for s in self.sessions() {
            s.close_with(i32::MAX, "socket closed");
        }

        // close down interfaces
        self.is_alive.store(false, Ordering::SeqCst);
        for i in self.interfaces() {
            i.stop();
        }
    }

    /// Convenience for `connect_with(addr, port, user, pass, None)`.
    pub fn connect(self: &Arc<Self>, addr: IpAddr, port: i32, user: &str, pass: &str) -> Result<Arc<DaspSession>> {
        self.connect_with(addr, port, user, pass, None)
    }

    /// Open a client session to the specified address with the given credentials.  The
    /// options may be used to change default settings - see `DaspAcceptor::options()` for
    /// the list of options.  `None` is `System.getProperties()` ([`DaspOptions::system`]).
    /// `IllegalStateException("socket is closed")` after `close`.
    pub fn connect_with(
        self: &Arc<Self>,
        addr: IpAddr,
        port: i32,
        user: &str,
        pass: &str,
        options: Option<&DaspOptions>,
    ) -> Result<Arc<DaspSession>> {
        if self.is_closed() {
            return Err(Error::illegal_state("socket is closed"));
        }
        let system;
        let options = match options {
            Some(o) => o,
            None => {
                system = DaspOptions::system();
                &system
            }
        };
        let iface = self.route(addr, port)?;
        let s = self.alloc(&iface, addr, port, DaspSession::CLIENT, options)?;
        *lock(&s.user) = Some(user.to_string());
        *lock(&s.pass) = Some(pass.to_string());
        s.connect()?;
        Ok(s)
    }

    ////////////////////////////////////////////////////////////////
    // Socket Queuing Mode
    ////////////////////////////////////////////////////////////////

    /// Receive a datagram from one of the sessions.  This method blocks until a datagram
    /// has been received or a timeout occurs (`-1` waits forever).  Return `None` on
    /// timeout.  This method can only be called if using socket queuing.
    pub fn receive(&self, timeout: i64) -> Result<Option<DaspMessage>> {
        if self.q_mode != Self::SOCKET_QUEUING {
            return Err(Error::illegal_state("not using socket queuing mode"));
        }
        match self.queue.dequeue(timeout) {
            None => Ok(None),
            Some(m) if m.msg_type != DATAGRAM => Err(Error::dasp(format!("Invalid message received: {}", m.msg_type))),
            Some(m) => Ok(Some(m)),
        }
    }

    /// Enqueue a message for the socket - if the queue is full then we have big problems
    /// (prints `ERROR: DaspSocket queue full!`).
    pub(crate) fn enqueue(&self, msg: DaspMessage) {
        if self.queue.enqueue(msg).is_err() {
            jprintln!("ERROR: DaspSocket queue full!");
        }
    }

    ////////////////////////////////////////////////////////////////
    // Dispatch
    ////////////////////////////////////////////////////////////////

    /// Dispatch a packet to its session.  If this is a hello message, then allocate a new
    /// server session to handle.  Runs on the interface's receiver thread.
    pub(crate) fn dispatch(self: &Arc<Self>, iface: &Arc<dyn DaspSocketInterface>, packet: &DatagramPacket) -> Result<()> {
        // extract packet info
        let host = packet.address;
        let port = packet.port;

        // parse into Msg
        let mut msg = DaspMessage::decode(&packet.data, packet.length)?;

        // lookup session
        let session = self.session(msg.session_id);

        // IO hook
        self.received(iface, session.as_deref(), &msg)?;

        // if hello, then we need to need to allocate a session
        if msg.msg_type == HELLO {
            // ensure we have an acceptor
            let acceptor = match &self.acceptor {
                Some(a) => a.clone(),
                None => return Err(Error::illegal_state("Received hello with no acceptor")),
            };

            // allocate a new server session
            let host = host.ok_or_else(|| Error::null_pointer("packet address is null"))?;
            let s = self.alloc(iface, host, port, DaspSession::SERVER, &acceptor.options())?;
            return s.challenge(&msg);
        } else if msg.msg_type == DISCOVER {
            jprintln!("  Discover response:  host={}  port={}", inet::to_string(host), port);

            // Add response to list
            let info = DiscoveredNode::new(
                host.ok_or_else(|| Error::null_pointer("packet address is null"))?,
                msg.platform_id.clone(),
            );
            match lock(&self.discovered).as_mut() {
                Some(list) => list.push(info),
                None => return Err(Error::null_pointer("discovered is null")),
            }
        }

        // otherwise ensure host/port are valid
        let session = match session {
            Some(s) if s.host == host && s.port == port => s,
            _ => return Ok(()),
        };

        // dispatch to session for handling
        msg.session = Some(super::dasp_message::SessionRef::Weak(Arc::downgrade(&session)));
        session.dispatch(msg)
    }

    ////////////////////////////////////////////////////////////////
    // Session Management
    ////////////////////////////////////////////////////////////////

    /// Create new session and add to session tables (`Exception("busy - too many
    /// sessions")` at `MAX_SESSIONS_VAL`).
    pub(crate) fn alloc(
        self: &Arc<Self>,
        iface: &Arc<dyn DaspSocketInterface>,
        host: IpAddr,
        port: i32,
        is_client: bool,
        options: &DaspOptions,
    ) -> Result<Arc<DaspSession>> {
        let mut sessions = lock(&self.sessions);

        // if busy
        if sessions.len() as i32 >= MAX_SESSIONS_VAL {
            return Err(Error::exception("busy - too many sessions"));
        }

        // pick random key until we find free one
        let id = loop {
            let r = self.rand.next_int() & 0xffff;
            if r == 0xffff {
                continue;
            }
            if !sessions.contains_key(&r) {
                break r;
            }
        };

        // create new session
        let s = self.create_dasp_session(iface, id, host, port, is_client, options)?;
        if s.id != id {
            return Err(Error::illegal_state(format!("session not created with required id: {}", id)));
        }

        // put into tables
        sessions.insert(id, s.clone());
        Ok(s)
    }

    /// The protected factory `createDaspSession`.
    pub(crate) fn create_dasp_session(
        &self,
        iface: &Arc<dyn DaspSocketInterface>,
        id: i32,
        host: IpAddr,
        port: i32,
        is_client: bool,
        options: &DaspOptions,
    ) -> Result<Arc<DaspSession>> {
        DaspSession::new(iface, id, Some(host), port, is_client, options)
    }

    /// Remove from session tables.
    pub(crate) fn free(&self, s: &DaspSession) {
        let mut sessions = lock(&self.sessions);
        // only the session itself (the white-box tests make sessions that are not in the
        // table, with ids that may be taken by real ones)
        if sessions.get(&s.id).is_some_and(|x| std::ptr::eq(Arc::as_ptr(x), s)) {
            sessions.remove(&s.id);
        }
    }

    ////////////////////////////////////////////////////////////////
    // Discovery
    ////////////////////////////////////////////////////////////////

    /// Return current list of discovered nodes (`getDiscovered()`; the original NPEs before
    /// the first `discover`: `Err` when `discovered` is `None`).
    pub fn get_discovered(&self) -> Result<Vec<DiscoveredNode>> {
        lock(&self.discovered).clone().ok_or_else(|| Error::null_pointer("discovered is null"))
    }

    /// Get the address to use for discovery (prints an error and returns `None` if the
    /// literal does not parse).
    pub fn get_discovery_address(&self, use_ipv6: bool) -> Option<IpAddr> {
        let addrstr = if use_ipv6 { IPV6_MULTICAST_ADDR } else { IPV4_MULTICAST_ADDR };
        match inet::get_by_name(addrstr) {
            Ok(a) => Some(a),
            Err(e) => {
                jprintln!("ERROR Creating multicast address ({}): {}", addrstr, e.message());
                e.print_stack_trace();
                None
            }
        }
    }

    /// Send device discovery multicast msg on every interface that routes the multicast
    /// address.
    pub fn discover(&self, port: i32, use_ipv6: bool) -> Result<()> {
        let mcaddr = match self.get_discovery_address(use_ipv6) {
            Some(a) => a,
            None => return Ok(()),
        };

        // Clear list of discovered nodes (create if necessary)
        *lock(&self.discovered) = Some(Vec::new());

        let mut mbuf = vec![0u8; ABS_MAX_VAL as usize];

        // Encode DASP msg...
        let mut msg = DaspMsg::new();
        msg.msg_type = DISCOVER;
        let mlen = msg.encode(&mut mbuf)?;

        // Collect info into DatagramPacket for sending...
        let dg_packet = DatagramPacket::to(mbuf, mlen, mcaddr, port);

        jprintln!("\n  Sending discover req to {} on port {}", inet::to_string(Some(mcaddr)), port);

        // Find the right interface for the address...
        let iface = self.all_routes(mcaddr, port)?;

        // Send the message...
        jprintln!(" === Found {} interfaces for discover multicast", iface.len());
        for i in &iface {
            let name = if i.as_any().is::<DefaultDaspSocketInterface>() {
                "sedona.dasp.DefaultDaspSocketInterface"
            } else {
                "sedona.dasp.DaspSocketInterface"
            };
            jprintln!(" Sending discover on interface {}@{:x}", name, Arc::as_ptr(i) as *const () as usize);
            if let Err(e) = i.send(&dg_packet) {
                if self.trace_send.load(Ordering::SeqCst) {
                    jprintln!("ERROR: DaspSocket discover - {}", super::dasp_socket_interface::io_message(&e));
                    Error::from(e).print_stack_trace();
                }
                break;
            }
        }
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // IO Hooks
    ////////////////////////////////////////////////////////////////

    /// All sends route thru here, except Discovery (`send(DaspSession, DaspMsg)`).  Returns
    /// the failure of a send; see `DaspSocketInterface::send_session_msg`.
    pub(crate) fn send_msg(&self, session: &DaspSession, msg: &DaspMsg) -> std::result::Result<(), SendError> {
        if self.trace_send.load(Ordering::SeqCst) || session.trace_send.load(Ordering::SeqCst) {
            self.trace("->", msg).map_err(SendError::Raise)?;
        }
        let r = session.iface.send_session_msg(session, msg);
        if let Err(SendError::Raise(_)) = r {
            return r;
        }
        session.num_sent.fetch_add(1, Ordering::SeqCst);
        session.iface.iface_base().num_sent.fetch_add(1, Ordering::SeqCst);
        r
    }

    /// All receives route thru here (trace + counter).
    pub(crate) fn received(
        &self,
        iface: &Arc<dyn DaspSocketInterface>,
        session: Option<&DaspSession>,
        msg: &DaspMsg,
    ) -> Result<()> {
        if self.trace_receive.load(Ordering::SeqCst) || session.is_some_and(|s| s.trace_receive.load(Ordering::SeqCst)) {
            self.trace("<-", msg)?;
        }
        iface.iface_base().num_received.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    /// Trace a message received or sent: `HH:mm:ss.SSS <mode> s=.. seq=.. ...` on stdout
    /// (local time, `SimpleDateFormat("HH:mm:ss.SSS")`).  Fails like the Java code (an
    /// `ArrayIndexOutOfBoundsException`) on a DATAGRAM with less than two payload bytes.
    pub(crate) fn trace(&self, mode: &str, msg: &DaspMsg) -> Result<()> {
        let hex = |v: i32| format!("{:x}", v as u32);
        let mut sb = String::new();
        sb.push_str(&format_time());
        sb.push(' ');
        sb.push_str(mode);
        sb.push_str(" s=");
        sb.push_str(&hex(msg.session_id));
        sb.push_str(" seq=");
        sb.push_str(&hex(msg.seq_num));
        if msg.msg_type == HELLO || msg.msg_type == CHALLENGE || msg.msg_type == WELCOME {
            sb.push_str(" remId=");
            sb.push_str(&hex(msg.remote_id()));
        }
        if msg.ack >= 0 {
            sb.push_str(" ack=");
            sb.push_str(&hex(msg.ack));
            if let Some(m) = &msg.ack_more {
                sb.push_str(" ackMore=");
                sb.push_str(&Buf::from_bytes(m.clone()).to_string());
            }
        }
        if msg.msg_type == DATAGRAM {
            let p = &msg.payload;
            let p1 = *p.get(1).ok_or_else(|| index_out_of_bounds(1, p.len()))? as i8;
            let r = if p1 == -1 { "ff".to_string() } else { hex(p1 as i32) };
            let p0 = *p.first().ok_or_else(|| index_out_of_bounds(0, p.len()))? as i8;
            // (char)byte: sign-extended to a UTF-16 unit
            let c = char::from_u32((p0 as i32 as u32) & 0xffff).unwrap_or('\u{fffd}');
            sb.push_str(" c=");
            sb.push(c);
            sb.push_str(" r=");
            sb.push_str(&r);
            sb.push(' ');
            sb.push_str(&Buf::from_bytes(p.clone()).to_string());
        } else if msg.msg_type == CLOSE {
            sb.push_str(" err=");
            sb.push_str(&hex(msg.error_code));
            sb.push_str(" msgType=");
            sb.push_str(&msg.msg_type.to_string());
            sb.push(' ');
            sb.push_str(&Buf::from_bytes(msg.payload.clone()).to_string());
        } else {
            sb.push_str(" msgType=");
            sb.push_str(&msg.msg_type.to_string());
        }
        jprintln!("{}", sb);
        Ok(())
    }
}

/// `new SimpleDateFormat("HH:mm:ss.SSS").format(new Date())` in the local time zone.
fn format_time() -> String {
    static TZ: OnceLock<TimeZone> = OnceLock::new();
    let tz = TZ.get_or_init(TimeZone::local);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let local = now + tz.offset_at(now) as i64;
    let ms_of_day = local.rem_euclid(86_400_000);
    format!(
        "{:02}:{:02}:{:02}.{:03}",
        ms_of_day / 3_600_000,
        (ms_of_day / 60_000) % 60,
        (ms_of_day / 1000) % 60,
        ms_of_day % 1000
    )
}
