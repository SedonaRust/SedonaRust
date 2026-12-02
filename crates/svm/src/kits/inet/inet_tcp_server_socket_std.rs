//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   22 Aug 06  Brian Frank  Creation
//   08 May 07  Brian Frank  Port from C++ old Sedona
//
// Port of src/kits/inet/native/std/inet_TcpServerSocket_std.c
//

use std::os::fd::AsFd;

use rustix::net::{AddressFamily, SocketType};

use super::inet_util_std::*;
use crate::sedona::*;

//
// Bind this socket the specified well-known port on this
// machine. Return true on success, false on failure.
//
// bool bind(int port)
//
pub fn inet_tcp_server_socket_bind(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let self_ = vm.param(params, 0);
    let port = vm.param_i(params, 1);
    let closed = vm.get_closed(self_);

    // if already open
    if !closed {
        return FALSE_CELL;
    }

    // create socket
    let sock = match rustix::net::socket(AddressFamily::INET, SocketType::STREAM, None) {
        Ok(sock) => sock,
        Err(_) => return FALSE_CELL,
    };
    // (on the error returns below dropping sock closes it)

    // set socket to reuse its port
    if rustix::net::sockopt::set_socket_reuseaddr(&sock, true).is_err() {
        return FALSE_CELL;
    }

    // bind to port
    if inet_bind(sock.as_fd(), port).is_err() {
        return FALSE_CELL;
    }

    // listen
    if rustix::net::listen(&sock, 3).is_err() {
        return FALSE_CELL;
    }

    // make socket non-blocking
    if inet_set_non_blocking(sock.as_fd()).is_err() {
        return FALSE_CELL;
    }

    // success
    let sock = vm.inet_register(sock);
    vm.set_socket(self_, sock);
    vm.set_closed(self_, 0);
    TRUE_CELL
}

//
// Poll the server socket to see if there are any pending
// connections.  If a connection is pending then setup the
// specified socket instance to handle the incoming connection.
// The socket passed in must be closed, and if successful will
// be open on return.  Return true if a connection was successfully
// accepted or false if there are no pending connections.
//
// bool accept(TcpSocket socket)
//
pub fn inet_tcp_server_socket_accept(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let self_ = vm.param(params, 0);
    let accepted = vm.param(params, 1);
    let sock = vm.get_socket(self_);

    // accept socket
    let accepted_sock = match vm.inet_fd(sock).and_then(rustix::net::accept) {
        Ok(s) => s,
        Err(_) => return FALSE_CELL,
    };

    // set non-blocking
    if inet_set_non_blocking(accepted_sock.as_fd()).is_err() {
        return FALSE_CELL;
    }

    // #ifdef SO_NOSIGPIPE
    #[cfg(any(target_vendor = "apple", target_os = "freebsd", target_os = "netbsd", target_os = "dragonfly"))]
    if rustix::net::sockopt::set_socket_nosigpipe(&accepted_sock, true).is_err() {
        return FALSE_CELL;
    }

    // mark as open
    let accepted_sock = vm.inet_register(accepted_sock);
    vm.set_socket(accepted, accepted_sock);
    vm.set_closed(accepted, 0);
    TRUE_CELL
}

//
// Shutdown and close this server socket.
//
// void close()
//
pub fn inet_tcp_server_socket_close(vm: &mut SedonaVm, params: usize) -> NativeResult {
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
