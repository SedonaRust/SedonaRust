//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   05 Sep 06  Brian Frank  Creation
//   07 May 07  Brian Frank  Port from C++ old Sedona
//   09 Jul 12  Elizabeth McKenney/Clif Turman IPV6 support
//   09 Aug 12  Clif Turman  Add QNX Specific variant
//
// Port of src/kits/inet/native/std/inet_UdpSocket_std.c
//

use std::net::Ipv4Addr;
use std::os::fd::AsFd;

use rustix::io::Errno;
use rustix::net::{AddressFamily, RecvFlags, SendFlags, SocketType};

use super::inet_util_std::*;
use crate::sedona::*;

//
// Define the multicast group address for Discover
// (must match address used by SoxClient, defined in sedona.jar)
//
const DISCOVER_MULTICAST_GROUP_ADDRESS: &str = "239.255.18.76"; // RFC 2365
const DISCOVER_MULTICAST_GROUP: Ipv4Addr = Ipv4Addr::new(239, 255, 18, 76);

//////////////////////////////////////////////////////////////////////////
// Datagram
//////////////////////////////////////////////////////////////////////////

// TODO: this is pretty hackish, but lets us map
// the compiler memory layout to/from C

struct UdpDatagram {
    addr: u32,
    port: i32,
    buf: u32,
    off: i32,
    len: i32,
    // scope and flow are only used by IPv6 (not touched for IPv4)
}

fn get_udp_datagram(vm: &mut SedonaVm, sedona: u32) -> UdpDatagram {
    UdpDatagram {
        addr: vm.get_ref(sedona, 0),
        port: vm.get_int(sedona, 4),
        buf: vm.get_ref(sedona, 8),
        off: vm.get_int(sedona, 12),
        len: vm.get_int(sedona, 16),
    }
}

fn set_udp_datagram(vm: &mut SedonaVm, sedona: u32, c: &UdpDatagram) {
    vm.set_ref(sedona, 0, c.addr);
    vm.set_int(sedona, 4, c.port);
    vm.set_ref(sedona, 8, c.buf);
    vm.set_int(sedona, 12, c.off);
    vm.set_int(sedona, 16, c.len);
}

//////////////////////////////////////////////////////////////////////////
// Native Methods
//////////////////////////////////////////////////////////////////////////

//
// What is the maximum number of bytes which can
// sent by this UDP implementation.
//
// static int maxPacketSize()
//
pub fn inet_udp_socket_max_packet_size(_vm: &mut SedonaVm, _params: usize) -> NativeResult {
    // for now limit to 512 which is max SoxService buffer
    ival_cell(512)
}

//
// What is the ideal maximum number of bytes sent by this
// UDP implementation.  This is typically driven by the
// lower levels of the IP stack - for instance when running
// 6LoWPAN over 802.15.4, this is the max UDP packet size
// which doesn't require fragmenting across multiple
// 802.15.4 frames.
//
// static int idealPacketSize()
//
pub fn inet_udp_socket_ideal_packet_size(_vm: &mut SedonaVm, _params: usize) -> NativeResult {
    // for now limit to 512 which is max SoxService buffer
    ival_cell(512)
}

//
// Initialize this socket which allocates a socket handle
// to this instance.  This method must be called before using
// the socket.  Return true on success, false on failure.
//
// bool open()
//
pub fn inet_udp_socket_open(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let self_ = vm.param(params, 0);
    let closed = vm.get_closed(self_);
    let sock = vm.get_socket(self_);

    // check for already initialized
    if !closed || sock != -1 {
        return FALSE_CELL;
    }

    // create socket
    let sock = match rustix::net::socket(AddressFamily::INET, SocketType::DGRAM, None) {
        Ok(sock) => sock,
        Err(_) => return FALSE_CELL,
    };

    // make socket non-blocking
    if inet_set_non_blocking(sock.as_fd()).is_err() {
        return FALSE_CELL; // dropping sock closes it
    }

    // udate UdpSocket instance
    let sock = vm.inet_register(sock);
    vm.set_closed(self_, 0);
    vm.set_socket(self_, sock);

    TRUE_CELL
}

//
// Bind this socket the specified well-known port on this
// host. Return true on success, false on failure.
//
// bool bind(int port)
//
pub fn inet_udp_socket_bind(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let self_ = vm.param(params, 0);
    let port = vm.param_i(params, 1);
    let closed = vm.get_closed(self_);
    let sock = vm.get_socket(self_);

    if closed {
        return FALSE_CELL;
    }

    let rc = vm.inet_fd(sock).and_then(|fd| inet_bind(fd, port));

    if let Err(err) = rc {
        vprintf!(vm, "  Failed to bind: {}\n", errno_msg(err));
        return FALSE_CELL;
    }

    TRUE_CELL
}

//
// Join this socket the specified multicast group address.
// Return true on success, false on failure.
//
// bool join(Str groupaddr)
//
pub fn inet_udp_socket_join(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let self_ = vm.param(params, 0);

    let closed = vm.get_closed(self_);
    let sock = vm.get_socket(self_);

    if closed {
        return FALSE_CELL;
    }

    //
    // Join all-hosts multicast address group (used for device discovery)
    //
    // mreq.imr_multiaddr.s_addr = inet_addr(DISCOVER_MULTICAST_GROUP_ADDRESS);
    // mreq.imr_interface.s_addr = INADDR_ANY;
    let rc = vm
        .inet_fd(sock)
        .and_then(|fd| rustix::net::sockopt::set_ip_add_membership(fd, &DISCOVER_MULTICAST_GROUP, &Ipv4Addr::UNSPECIFIED));

    if let Err(err) = rc {
        // Print error details, since there are different reasons join might fail
        vprintf!(vm, "  Error joining multicast group {}: {}\n", DISCOVER_MULTICAST_GROUP_ADDRESS, errno_msg(err));
        return FALSE_CELL;
    }

    //printf(" Joined multicast group %s\n", DISCOVER_MULTICAST_GROUP_ADDRESS);   // debug
    TRUE_CELL
}

//
// Send the specified datagram which encapsulates both the
// destination address and the data to send.  Return true
// on success, false on failure.  If the number of bytes
// sent does not match datagram.len then this call will
// fail and return false.
//
// bool send(UdpDatagram datagram)
//
pub fn inet_udp_socket_send(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let self_ = vm.param(params, 0);
    let s_datagram = vm.param(params, 1);
    let sock = vm.get_socket(self_);
    let closed = vm.get_closed(self_);

    if closed {
        vprintf!(vm, "  send error! UDP socket is closed\n");
    }

    if closed {
        return FALSE_CELL;
    }
    if s_datagram == 0 {
        return FALSE_CELL;
    }

    // Copy shared struct into local var
    let datagram = get_udp_datagram(vm, s_datagram);
    if datagram.buf == 0 {
        return FALSE_CELL;
    }
    if datagram.addr == 0 {
        return FALSE_CELL;
    }

    // Set up args for sendto()
    let addr = inet_to_sockaddr(vm, datagram.addr, datagram.port);
    let buf = datagram.buf.wrapping_add(datagram.off as u32);
    let len = datagram.len;

    let rc = match vm.inet.sockets.get(&sock) {
        None => Err(Errno::BADF),
        // a negative len is a huge size_t, which Linux clamps to INT_MAX
        // and UDP rejects before it looks at the buffer
        Some(_) if len < 0 => Err(Errno::MSGSIZE),
        // a buffer outside of the VM's memory is what EFAULT is to sendto()
        Some(fd) => match usize::try_from(len).ok().and_then(|len| vm.mem.slice(buf, len)) {
            None => Err(Errno::FAULT),
            Some(bytes) => rustix::net::sendto(fd, bytes, SendFlags::empty(), &addr),
        },
    };

    if let Err(err) = rc {
        vprintf!(vm, "  sendto error: {}\n", errno_msg(err));
        return FALSE_CELL;
    }

    TRUE_CELL
}

//
// Receive a datagram into the specified structure.  The
// datagram.buf must reference a valid byte buffer - bytes
// are read in starting at datagram.buf[0] with at most datagram.len
// bytes being received.  If successful then return true,
// datagram.len reflects the actual number of bytes received,
// and datagram.addr/datagram.port reflect the source socket
// address.  Note datagram.addr is only valid until the next
// call to receive().  On failure or if no packets are pending
// to read, then return false, len=0, port=-1, and addr=null.
//
// Note if the number of bytes available to be read is greater
// then len than this call works differently dependent on the
// platform.  In Java it silently ignores the remainder of
// the bytes (wrong way), and in C++ it returns false since
// the message received is not the same as the message sent.
//
// bool receive(UdpDatagram datagram)
//
pub fn inet_udp_socket_receive(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let self_ = vm.param(params, 0);
    let s_datagram = vm.param(params, 1);
    let sock = vm.get_socket(self_);
    let closed = vm.get_closed(self_);

    // we store an inline IpAddr in UdpSocket to use as the
    // storage location for the address to return in the datagram
    // the compiler lays it out at offset 8 (after closed and socket)
    let receive_ip_addr = vm.get_inline(self_, 8);

    if closed {
        return FALSE_CELL;
    }
    if s_datagram == 0 {
        return FALSE_CELL;
    }

    // Copy shared struct into local var
    let mut datagram = get_udp_datagram(vm, s_datagram);
    if datagram.buf == 0 {
        return FALSE_CELL;
    }

    // Set up args for recvfrom()
    let buf = datagram.buf.wrapping_add(datagram.off as u32);
    let len = datagram.len;

    let r = match vm.inet.sockets.get(&sock) {
        None => Err(Errno::BADF),
        Some(fd) => match usize::try_from(len).ok().and_then(|len| vm.mem.slice_mut(buf, len)) {
            None => Err(Errno::FAULT),
            Some(bytes) if nothing_to_receive(fd, bytes.len()) => Err(Errno::AGAIN),
            Some(bytes) => rustix::net::recvfrom(fd, bytes, RecvFlags::empty()).map(|(n, _, addr)| (n, addr)),
        },
    };

    // Update shared struct from contents of local var
    let (r, addr) = match r {
        Ok(r) => r,
        Err(_) => {
            datagram.len = 0;
            datagram.addr = 0;
            datagram.port = -1;
            set_udp_datagram(vm, s_datagram, &datagram);
            return FALSE_CELL;
        }
    };

    datagram.port = inet_from_sockaddr(vm, addr.as_ref(), receive_ip_addr);

    datagram.len = r as i32;
    datagram.addr = receive_ip_addr;
    set_udp_datagram(vm, s_datagram, &datagram);
    TRUE_CELL
}

/// Port addition, for a host difference in `recvfrom` with a zero length
/// buffer (`datagram.len == 0`) while no datagram is pending.  On Linux,
/// where the original VM runs, that fails with EAGAIN like any other
/// receive on an empty non-blocking socket, so `receive` returns false.
/// Darwin returns 0 instead, which the native would report as a received
/// empty datagram from 0.0.0.0:0 (inet::UdpSocketTest then counts one more
/// verify than the original's 27).  Ask first on such hosts, so that
/// Sedona code sees the Linux behaviour everywhere.
#[cfg(target_vendor = "apple")]
fn nothing_to_receive(fd: &std::os::fd::OwnedFd, len: usize) -> bool {
    use rustix::event::{poll, PollFd, PollFlags, Timespec};
    if len != 0 {
        return false;
    }
    let mut fds = [PollFd::new(fd, PollFlags::IN)];
    let timeout = Timespec { tv_sec: 0, tv_nsec: 0 };
    matches!(poll(&mut fds, Some(&timeout)), Ok(0))
}

#[cfg(not(target_vendor = "apple"))]
fn nothing_to_receive(_fd: &std::os::fd::OwnedFd, _len: usize) -> bool {
    false
}

//
// Shutdown and close this socket.
//
// void close()
//
pub fn inet_udp_socket_close(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let self_ = vm.param(params, 0);
    let sock = vm.get_socket(self_);
    let closed = vm.get_closed(self_);

    if !closed {
        vm.inet_closesocket(sock);
        vm.set_closed(self_, 1);
        vm.set_socket(self_, -1);
    }
    NULL_CELL
}
