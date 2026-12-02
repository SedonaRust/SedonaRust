//! Port of `sedona.dasp.DefaultDaspSocketInterface`.  Owner: track (a).
//!
//! `new DatagramSocket(port)` (an ephemeral port for `-1`): like the JDK, a dual-stack
//! socket bound to the IPv6 wildcard `[::]` with `IPV6_V6ONLY` off, so it talks to IPv4 and
//! IPv6 peers; IPv4 destinations are sent to as IPv4-mapped addresses and IPv4-mapped
//! senders are reported as IPv4 (the JDK's `Inet4Address`).  Where IPv6 is unavailable it
//! falls back to an IPv4 socket on `0.0.0.0`, as the JDK does.
//!
//! The receiver thread reads through a `try_clone` of the socket with a read timeout (so it
//! can notice `stop`).  `close` marks the interface closed, drops the sending handle, and
//! then takes the receiving handle's lock -- waiting for a `recv_from` in progress to time
//! out, at most [`RECEIVE_POLL_MS`](DefaultDaspSocketInterface::RECEIVE_POLL_MS) -- and
//! drops it, so the port is free once `close` returns (the JDK frees it at once).  The
//! receiver thread never holds that lock outside `receive`, so `close` may run on it.

use super::{DaspSocketInterface, DaspSocketInterfaceBase, DatagramPacket};
use crate::error::{Error, Result};
use socket2::{Domain, Socket, Type};
use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

/// DefaultDaspSocketInterface uses the standard UDP socket and the built-in TCP/IP stack.
#[derive(Debug)]
pub struct DefaultDaspSocketInterface {
    base: DaspSocketInterfaceBase,
    /// `final DatagramSocket sock` (the sending handle; `None` once closed).
    pub(crate) sock: Mutex<Option<UdpSocket>>,
    /// The receiving handle (a `try_clone` with a read timeout; `None` once closed).
    pub(crate) recv_sock: Mutex<Option<UdpSocket>>,
    /// `getLocalPort()`, kept so it is still known after `close`.
    pub(crate) local_port: i32,
    /// The socket is IPv6 dual-stack (IPv4 peers are addressed as IPv4-mapped).
    pub(crate) dual_stack: bool,
    pub(crate) closed: AtomicBool,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn socket_closed() -> io::Error {
    io::Error::new(io::ErrorKind::NotConnected, "Socket is closed")
}

/// `new DatagramSocket(port)`'s socket: dual-stack `[::]:port`, or `0.0.0.0:port` where IPv6
/// is unavailable.  Returns the socket and whether it is dual-stack.
fn bind_datagram_socket(port: u16) -> io::Result<(UdpSocket, bool)> {
    if let Ok(s) = Socket::new(Domain::IPV6, Type::DGRAM, None) {
        if s.set_only_v6(false).is_ok() {
            s.bind(&SocketAddr::new(IpAddr::V6(Ipv6Addr::UNSPECIFIED), port).into())?;
            return Ok((s.into(), true));
        }
    }
    Ok((UdpSocket::bind(SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), port))?, false))
}

impl DefaultDaspSocketInterface {
    /// The read timeout of the receiving handle, in ms.
    pub const RECEIVE_POLL_MS: u64 = 250;

    /// `new DefaultDaspSocketInterface(port)`: `port < 0` binds an ephemeral port; a port
    /// above 65535 is `IllegalArgumentException("port out of range:" + port)`.
    pub fn new(port: i32) -> Result<DefaultDaspSocketInterface> {
        let port = if port < 0 {
            0
        } else if port > 0xffff {
            return Err(Error::illegal_argument(format!("port out of range:{}", port)));
        } else {
            port as u16
        };
        let (sock, dual_stack) = bind_datagram_socket(port)?;
        // DatagramSocket enables SO_BROADCAST by default
        let _ = sock.set_broadcast(true);
        let recv = sock.try_clone()?;
        recv.set_read_timeout(Some(Duration::from_millis(Self::RECEIVE_POLL_MS)))?;
        let local_port = sock.local_addr()?.port() as i32;
        Ok(DefaultDaspSocketInterface {
            base: DaspSocketInterfaceBase::new(),
            sock: Mutex::new(Some(sock)),
            recv_sock: Mutex::new(Some(recv)),
            local_port,
            dual_stack,
            closed: AtomicBool::new(false),
        })
    }

    /// `sock.getLocalPort()` (the JDK answers -1 once the socket is closed).
    pub fn local_port(&self) -> i32 {
        if self.closed.load(Ordering::SeqCst) {
            -1
        } else {
            self.local_port
        }
    }
}

impl DaspSocketInterface for DefaultDaspSocketInterface {
    fn iface_base(&self) -> &DaspSocketInterfaceBase {
        &self.base
    }

    fn routes(&self, addr: IpAddr, port: i32) -> bool {
        let _ = (addr, port);
        true
    }

    fn send(&self, p: &DatagramPacket) -> io::Result<()> {
        let guard = lock(&self.sock);
        let sock = guard.as_ref().ok_or_else(socket_closed)?;
        let addr = p.address.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Address not set"))?;
        // the port is checked by the caller (DatagramPacket.setPort); a bad one here is a
        // programming error of a direct caller, reported like the OS would
        let port = u16::try_from(p.port).map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "Invalid argument"))?;
        let addr = match addr {
            IpAddr::V4(v4) if self.dual_stack => IpAddr::V6(v4.to_ipv6_mapped()),
            a => a,
        };
        sock.send_to(p.as_slice(), SocketAddr::new(addr, port))?;
        Ok(())
    }

    fn receive(&self, p: &mut DatagramPacket) -> io::Result<()> {
        let mut guard = lock(&self.recv_sock);
        if self.closed.load(Ordering::SeqCst) {
            // release the port
            guard.take();
            return Err(socket_closed());
        }
        let sock = guard.as_ref().ok_or_else(socket_closed)?;
        let cap = p.length.min(p.data.len());
        let (n, from) = sock.recv_from(&mut p.data[..cap])?;
        p.length = n;
        // the JDK reports an IPv4-mapped sender as an Inet4Address
        p.address = Some(match from.ip() {
            IpAddr::V6(v6) => v6.to_ipv4_mapped().map(IpAddr::V4).unwrap_or(IpAddr::V6(v6)),
            a => a,
        });
        p.port = from.port() as i32;
        Ok(())
    }

    fn close(&self) -> io::Result<()> {
        self.closed.store(true, Ordering::SeqCst);
        lock(&self.sock).take();
        // the receiver holds recv_sock only inside `receive`, while it waits (at most
        // RECEIVE_POLL_MS): wait for it, then release the port
        lock(&self.recv_sock).take();
        Ok(())
    }
}
