//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   22 Aug 06  Brian Frank  Creation
//   07 May 07  Brian Frank  Port from C++ old Sedona
//
// Port of src/kits/inet/native/std/inet_TcpSocket_std.c
//

use rustix::event::{poll, PollFd, PollFlags};
use rustix::io::Errno;
use rustix::net::{AddressFamily, RecvFlags, SendFlags, SocketType};

use super::inet_util_std::*;
use crate::sedona::*;

/// `MSG_NOSIGNAL`, or 0 where it is not defined (as in the C file).  svm's
/// main restores the default SIGPIPE disposition, so, as in C, a send on a
/// broken connection without it (or SO_NOSIGPIPE) kills the process.
#[cfg(any(target_os = "linux", target_os = "android"))]
const MSG_NOSIGNAL: SendFlags = SendFlags::NOSIGNAL;
#[cfg(not(any(target_os = "linux", target_os = "android")))]
const MSG_NOSIGNAL: SendFlags = SendFlags::empty();

//
// Connect this socket to the specified IP address and port.
// The address must be in dotted notation, hostname resolution
// is not supported.  This method is non-blocking.  Poll the
// socket using finishConnect() to determine when the connection
// been completed (either successfully or not).  Return false
// if there is an immediate failure, or true if this call
// succeeds.
//
// bool connect(Str addr, int port)
//
pub fn inet_tcp_socket_connect(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let self_ = vm.param(params, 0);
    let addr = vm.param(params, 1);
    let port = vm.param_i(params, 2);

    // initialize the sockaddr from inet::IpAddr and port
    let sa = inet_to_sockaddr(vm, addr, port);

    // create socket
    let sock = match rustix::net::socket(AddressFamily::INET, SocketType::STREAM, None) {
        Ok(sock) => sock,
        Err(_) => return FALSE_CELL,
    };

    // set non-blocking
    if inet_set_non_blocking(std::os::fd::AsFd::as_fd(&sock)).is_err() {
        return FALSE_CELL; // dropping sock closes it
    }

    // async connect
    if let Err(err) = rustix::net::connect(&sock, &sa) {
        if !inet_error_is_would_block(err) {
            return FALSE_CELL;
        }
    }

    // save file descriptor
    let sock = vm.inet_register(sock);
    vm.set_socket(self_, sock);
    TRUE_CELL
}

//
// Poll the socket to see if the connection has completed.
// Return false if the connection is still in-progress.  If
// the connection attempt has completed then return true and
// check isClosed() for success.
//   - Pending: return false
//   - Success: return true, closed=false
//   - Failed:  return true, closed=true
//
// In the case that the state after a finishConnect() call is Failed, you
// must still call close() to properly free the socket that was opened in the
// connect() call.
//
// bool finishConnect()
//
pub fn inet_tcp_socket_finish_connect(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let self_ = vm.param(params, 0);
    let sock = vm.get_socket(self_);

    // The C code select()s the socket for "writable" and "exception" with
    // a zero timeout.  poll() is the same question without select's
    // fd_set (which has no safe interface): select reports a socket as
    // writable for POLLOUT or POLLERR, and as exceptional for POLLPRI.
    // A closed socket (-1): select(0, ...) with a zero timeout returns 0,
    // "still pending" (FD_SET(-1) only sets a bit of the set, the i386
    // build has no _FORTIFY_SOURCE check).
    if sock == -1 {
        return FALSE_CELL;
    }
    let fd = match vm.inet_fd(sock) {
        Ok(fd) => fd,
        // select fails (EBADF, or EINVAL for a negative nfds): r < 0, and
        // the socket's bit is still set in the untouched excepts set
        Err(_) => return TRUE_CELL,
    };
    let mut fds = [PollFd::from_borrowed_fd(fd, PollFlags::OUT | PollFlags::PRI)];
    let timeout = rustix::event::Timespec { tv_sec: 0, tv_nsec: 0 };
    let r = poll(&mut fds, Some(&timeout));
    let revents = fds[0].revents();

    // if zero then connection is still pending
    if r == Ok(0) {
        return FALSE_CELL;
    }

    // on Window's the exception select is used
    // to report a failure
    if revents.contains(PollFlags::PRI) {
        return TRUE_CELL;
    }

    // this means that writable select was triggered;
    // on Unix a failure is reported by an error from
    // select with the failure error accessible in
    // getsockopt(SO_ERROR)
    if r.is_err() || revents.contains(PollFlags::NVAL) {
        return TRUE_CELL;
    }

    //  On QNX, select can return 0 even if the socket connection
    //  was not made.  Check the socket error status.
    if let Ok(Err(_sock_err)) = rustix::net::sockopt::socket_error(fd) {
        return TRUE_CELL;
    }

    // assume success
    vm.set_closed(self_, 0);
    TRUE_CELL
}

//
// Shutdown and close this socket.
//
// void close()
//
pub fn inet_tcp_socket_close(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let self_ = vm.param(params, 0);
    let sock = vm.get_socket(self_);

    vm.inet_closesocket(sock);
    vm.set_closed(self_, 1);
    vm.set_socket(self_, -1);

    NULL_CELL
}

//
// Send the specified bytes over the socket.  Return the
// number of bytes actually written which may be equal to
// or less than len.  If the connection is terminated or
// there is any other error close the socket and return -1.
//
// int write(byte[] b, int off, int len)
//
pub fn inet_tcp_socket_write(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let self_ = vm.param(params, 0);
    let buf = vm.param(params, 1);
    let off = vm.param_i(params, 2);
    let len = vm.param_i(params, 3);
    let sock = vm.get_socket(self_);

    let buf = buf.wrapping_add(off as u32);
    //NOTE: MSG_NOSIGNAL is not defined under macOS(BSD like
    //      system?), should use `setsockopt` to set
    //      SO_NOSIGPIPE after socket is created
    let result = match vm.inet.sockets.get(&sock) {
        None => Err(Errno::BADF),
        // a buffer outside of the VM's memory is what EFAULT is to send()
        Some(fd) => match usize::try_from(len).ok().and_then(|len| vm.mem.slice(buf, len)) {
            None => Err(Errno::FAULT),
            Some(bytes) => rustix::net::send(fd, bytes, MSG_NOSIGNAL),
        },
    };
    match result {
        Ok(n) => ival_cell(n as i32), // 0+ is ok
        Err(err) if inet_error_is_would_block(err) => ZERO_CELL,
        Err(_) => {
            inet_tcp_socket_close(vm, params);
            NEG_ONE_CELL
        }
    }
}

//
// Receive the specified bytes from the socket.  Return the
// number of bytes actually read which may be equal to
// or less than len.  If the connection is terminated or
// there is any other error close the socket and return -1.
//
// int read(byte[] b, int off, int len)
//
pub fn inet_tcp_socket_read(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let self_ = vm.param(params, 0);
    let buf = vm.param(params, 1);
    let off = vm.param_i(params, 2);
    let len = vm.param_i(params, 3);
    let sock = vm.get_socket(self_);

    let buf = buf.wrapping_add(off as u32);

    let result = match vm.inet.sockets.get(&sock) {
        None => Err(Errno::BADF),
        Some(fd) => match usize::try_from(len).ok().and_then(|len| vm.mem.slice_mut(buf, len)) {
            None => Err(Errno::FAULT),
            Some(bytes) => rustix::net::recv(fd, bytes, RecvFlags::empty()).map(|(n, _)| n),
        },
    };
    match result {
        Ok(n) if n > 0 => return ival_cell(n as i32), // 1+ is ok, zero is graceful shutdown
        Ok(_) => {
            inet_tcp_socket_close(vm, params);
        }
        Err(err) if inet_error_is_would_block(err) => return ZERO_CELL,
        Err(_) => {}
    }

    NEG_ONE_CELL
}
