//! Natives of the `inet` kit (kitId=2): port of `src/kits/inet/native`
//! with the `std` and `sha1` variants, i.e. what the generic unix platform
//! compiles in (IPv4: SOCKET_FAMILY_INET).
//!
//! The C natives store the socket's file descriptor in the Sedona object
//! (`setSocket`).  So does the port; the descriptor's owner is kept in
//! [`InetNatives`], keyed by that number, so that all system calls go
//! through safe wrappers (the `rustix` crate, which maps 1:1 to the calls
//! the C code makes).

pub mod inet_crypto_sha1;
pub mod inet_sha1;
pub mod inet_tcp_server_socket_std;
pub mod inet_tcp_socket_std;
pub mod inet_udp_socket_std;
pub mod inet_util_std;

use std::collections::BTreeMap;
use std::os::fd::OwnedFd;

use crate::sedona::NativeMethod;

/// The open sockets: file descriptor -> owner.  A descriptor the Sedona
/// code holds which is not in here is what an invalid descriptor (EBADF)
/// is to the C code.
#[derive(Default)]
pub struct InetNatives {
    pub(crate) sockets: BTreeMap<i32, OwnedFd>,
}

/// `NativeMethod kitNatives2[]` of nativetable.c
pub fn kit_natives() -> Vec<Option<NativeMethod>> {
    let natives: [NativeMethod; 17] = [
        inet_tcp_socket_std::inet_tcp_socket_connect,               // 2::0
        inet_tcp_socket_std::inet_tcp_socket_finish_connect,        // 2::1
        inet_tcp_socket_std::inet_tcp_socket_write,                 // 2::2
        inet_tcp_socket_std::inet_tcp_socket_read,                  // 2::3
        inet_tcp_socket_std::inet_tcp_socket_close,                 // 2::4
        inet_tcp_server_socket_std::inet_tcp_server_socket_bind,    // 2::5
        inet_tcp_server_socket_std::inet_tcp_server_socket_accept,  // 2::6
        inet_tcp_server_socket_std::inet_tcp_server_socket_close,   // 2::7
        inet_udp_socket_std::inet_udp_socket_open,                  // 2::8
        inet_udp_socket_std::inet_udp_socket_bind,                  // 2::9
        inet_udp_socket_std::inet_udp_socket_send,                  // 2::10
        inet_udp_socket_std::inet_udp_socket_receive,               // 2::11
        inet_udp_socket_std::inet_udp_socket_close,                 // 2::12
        inet_udp_socket_std::inet_udp_socket_max_packet_size,       // 2::13
        inet_udp_socket_std::inet_udp_socket_ideal_packet_size,     // 2::14
        inet_crypto_sha1::inet_crypto_sha1,                         // 2::15
        inet_udp_socket_std::inet_udp_socket_join,                  // 2::16
    ];
    natives.into_iter().map(Some).collect()
}
