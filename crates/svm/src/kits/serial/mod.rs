//! Natives of the `serial` kit (kitId=3): port of
//! `src/kits/serial/native/unix`, what the generic unix platform compiles
//! in: `serial_SerialPortNative_common.c` plus the Linux or the Darwin
//! variant of the settings functions.

pub mod serial_serial_port;
pub mod serial_serial_port_native_common;
#[cfg(not(target_os = "linux"))]
#[path = "serial_serial_port_native_darwin.rs"]
pub mod serial_serial_port_native_os;
#[cfg(target_os = "linux")]
#[path = "serial_serial_port_native_linux.rs"]
pub mod serial_serial_port_native_os;

use std::os::fd::OwnedFd;

use crate::sedona::NativeMethod;

/// `maxPortNum`
pub const MAX_PORT_NUM: i32 = 32;

/// `struct SerialPortUnix`: None is the C code's `fd == 0`, not open.
#[derive(Default)]
pub struct SerialPortUnix {
    pub(crate) fd: Option<OwnedFd>,
}

/// `static struct SerialPortUnix portHandles[maxPortNum+1]`
pub struct SerialNatives {
    pub(crate) port_handles: [SerialPortUnix; MAX_PORT_NUM as usize + 1],
}

impl Default for SerialNatives {
    fn default() -> Self {
        SerialNatives { port_handles: std::array::from_fn(|_| SerialPortUnix::default()) }
    }
}

/// `NativeMethod kitNatives3[]` of nativetable.c
pub fn kit_natives() -> Vec<Option<NativeMethod>> {
    use serial_serial_port_native_common::*;
    vec![
        Some(serial_serial_port_native_do_init_native),        // 3::0
        Some(serial_serial_port_native_do_close_native),       // 3::1
        Some(serial_serial_port_native_do_read_native),        // 3::2
        Some(serial_serial_port_native_do_write_native),       // 3::3
        Some(serial_serial_port_native_do_read_bytes_native),  // 3::4
        Some(serial_serial_port_native_do_write_bytes_native), // 3::5
    ]
}
