//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   22 Aug 06  Brian Frank  Creation
//   07 May 07  Brian Frank  Port from C++ old Sedona
//
// Port of src/kits/inet/native/inet_util.h and
// src/kits/inet/native/std/inet_util_std.[hc] for __UNIX__ with
// SOCKET_FAMILY_INET (IPv4).
//

use std::net::{Ipv4Addr, SocketAddrV4};
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, OwnedFd};

use rustix::io::Errno;
use rustix::net::SocketAddrAny;

use crate::sedona::*;

/// `socket_t`
pub type SocketT = i32;

impl SedonaVm {
    // TcpSocket, TcpServer, UdpSocket getter/setter

    /// `getClosed(self)`
    pub(crate) fn get_closed(&mut self, self_: u32) -> bool {
        self.get_byte(self_, 0) != 0
    }

    /// `setClosed(self, val)`
    pub(crate) fn set_closed(&mut self, self_: u32, val: u8) {
        self.set_byte(self_, 0, val)
    }

    /// `getSocket(self)`
    pub(crate) fn get_socket(&mut self, self_: u32) -> SocketT {
        self.get_int(self_, 4)
    }

    /// `setSocket(self, val)`
    pub(crate) fn set_socket(&mut self, self_: u32, val: SocketT) {
        self.set_int(self_, 4, val)
    }

    /// Take ownership of a new socket; returns the descriptor number the
    /// C code would hold in a `socket_t`.
    pub(crate) fn inet_register(&mut self, sock: OwnedFd) -> SocketT {
        let fd = sock.as_raw_fd();
        self.inet.sockets.insert(fd, sock);
        fd
    }

    /// The socket for a `socket_t`, or EBADF.
    pub(crate) fn inet_fd(&self, sock: SocketT) -> Result<BorrowedFd<'_>, Errno> {
        self.inet.sockets.get(&sock).map(|s| s.as_fd()).ok_or(Errno::BADF)
    }

    /// `closesocket(x)`
    pub(crate) fn inet_closesocket(&mut self, sock: SocketT) {
        // dropping the owner closes the descriptor
        self.inet.sockets.remove(&sock);
    }
}

/// `ERRNO_MSG()`: `strerror(errno)`, the text of the reference build's
/// glibc (see errno.rs)
pub fn errno_msg(err: Errno) -> String {
    crate::errno::strerror(crate::errno::linux_errno(err.raw_os_error()))
}

/**
 * Configure specified socket as non-blocking.
 * Return 0 on success, non-zero on error.
 */
pub fn inet_set_non_blocking(sock: BorrowedFd<'_>) -> Result<(), Errno> {
    rustix::io::ioctl_fionbio(sock, true)
}

/**
 * Return if the last error code was simply an indication
 * that the operation didn't complete immediately because
 * the socket is non-blocking.
 */
pub fn inet_error_is_would_block(err: Errno) -> bool {
    err == Errno::WOULDBLOCK || err == Errno::AGAIN || err == Errno::INPROGRESS
}

/**
 * Bind the socket to a local port.
 * Return 0 on success, non-zero on error.
 */
pub fn inet_bind(sock: BorrowedFd<'_>, port: i32) -> Result<(), Errno> {
    // sin_addr.s_addr = INADDR_ANY, sin_port = htons(port)
    let addr = SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, port as u16);
    rustix::net::bind(sock, &addr)
}

/**
 * Copy a inet::IpAddr and port to a struct sockaddr.
 *
 * `ip_addr` is the address of the inet::IpAddr (16 bytes in network
 * order; an IPv4 address is the last four), or 0 for null.
 */
pub fn inet_to_sockaddr(vm: &mut SedonaVm, ip_addr: u32, port: i32) -> SocketAddrV4 {
    let ip = if ip_addr == 0 {
        Ipv4Addr::UNSPECIFIED // INADDR_ANY
    } else {
        // paddr->sin_addr.s_addr = ipAddr[3]
        let mut b = [0u8; 4];
        for (i, byte) in b.iter_mut().enumerate() {
            *byte = vm.get_byte(ip_addr, 12 + i as i32);
        }
        Ipv4Addr::from(b)
    };
    // paddr->sin_port = htons(port)
    SocketAddrV4::new(ip, port as u16)
}

/**
 * Copy a struct sockaddr to an inet::IpAddr and port.
 * Returns the port.
 *
 * `addr` is None where the C code would read the zeroed
 * sockaddr_storage the system call did not fill in.
 */
pub fn inet_from_sockaddr(vm: &mut SedonaVm, addr: Option<&SocketAddrAny>, ip_addr: u32) -> i32 {
    let v4 = addr.and_then(|a| SocketAddrV4::try_from(a.clone()).ok());
    let (ip, port) = match v4 {
        Some(a) => (a.ip().octets(), a.port() as i32),
        None => ([0; 4], 0),
    };

    // ipAddr[0] = 0; ipAddr[1] = 0; ipAddr[2] = MASKED_IPV4_3RD;
    // ipAddr[3] = paddr->sin_addr.s_addr  (::ffff:a.b.c.d)
    let mut bytes = [0u8; 16];
    bytes[10] = 0xff;
    bytes[11] = 0xff;
    bytes[12..].copy_from_slice(&ip);
    vm.mem.write_bytes(ip_addr, &bytes);
    port
}
