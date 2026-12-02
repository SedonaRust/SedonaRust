//
// Copyright (c) 2016 Andrey Skvortsov <andrej.skvortzov@gmail.com>
// Licensed under the Academic Free License version 3.0
//
// Port of src/kits/serial/native/unix/serial_SerialPortNative_linux.c
//
// Where the C code ignores a failing tcgetattr and goes on to tcsetattr
// with whatever is in its uninitialized struct, the port takes the
// tcsetattr failure branch (tcsetattr fails on such a descriptor for the
// same reason tcgetattr did).
//

use std::os::fd::{AsRawFd, BorrowedFd};

use rustix::termios::{tcgetattr, tcsetattr, ControlModes, OptionalActions};

use super::serial_serial_port::*;
use crate::sedona::SedonaVm;

/// Is there a `B<baudrate>` constant (`rateToConstant(baudrate) != 0`)?
fn rate_to_constant(baudrate: i32) -> bool {
    matches!(
        baudrate,
        50 | 75 | 110 | 134 | 150 | 200 | 300 | 600 | 1200 | 1800 | 2400 | 4800 | 9600 | 19200 | 38400 | 57600 | 115200
            | 230400 | 460800 | 500000 | 576000 | 921600 | 1000000 | 1152000 | 1500000
    )
}

/// `struct serial_struct` of <linux/serial.h>
#[repr(C)]
struct SerialStruct {
    type_: libc::c_int,
    line: libc::c_int,
    port: libc::c_uint,
    irq: libc::c_int,
    flags: libc::c_int,
    xmit_fifo_size: libc::c_int,
    custom_divisor: libc::c_int,
    baud_base: libc::c_int,
    close_delay: libc::c_ushort,
    io_type: libc::c_char,
    reserved_char: [libc::c_char; 1],
    hub6: libc::c_int,
    closing_wait: libc::c_ushort,
    closing_wait2: libc::c_ushort,
    iomem_base: *mut libc::c_uchar,
    iomem_reg_shift: libc::c_ushort,
    port_high: libc::c_uint,
    iomap_base: libc::c_ulong,
}

const ASYNC_SPD_MASK: libc::c_int = 0x1030;
const ASYNC_SPD_CUST: libc::c_int = 0x0030;

/// `struct serial_rs485` of <linux/serial.h>
#[repr(C)]
struct SerialRs485 {
    flags: u32,
    delay_rts_before_send: u32,
    delay_rts_after_send: u32,
    padding: [u32; 5],
}

const SER_RS485_ENABLED: u32 = 1 << 0;
const SER_RS485_RTS_ON_SEND: u32 = 1 << 1;
const SER_RS485_RTS_AFTER_SEND: u32 = 1 << 2;

/// `ioctl(fd, request, arg) < 0`
///
/// SAFETY of the callers: TIOCGSERIAL, TIOCSSERIAL and TIOCSRS485 have no
/// safe wrapper in any of the crates used here, so they go through
/// `libc::ioctl`.  `arg` is an exclusive reference to a `repr(C)` struct
/// with the layout the request expects, alive for the call; the kernel
/// reads/writes at most `size_of::<T>()` bytes and keeps no pointer.
fn ioctl_fails<T>(fd: BorrowedFd<'_>, request: libc::Ioctl, arg: &mut T) -> bool {
    // SAFETY: see above
    unsafe { libc::ioctl(fd.as_raw_fd(), request, arg as *mut T) < 0 }
}

pub fn do_apply_baudrate(vm: &mut SedonaVm, fd: BorrowedFd<'_>, baudrate: i32) -> bool {
    let speed = rate_to_constant(baudrate);

    if !speed && baudrate != 0 {
        /* Custom divisor */
        // SAFETY: all-zero is a valid value of this plain C struct (the
        // pointer field is null)
        let mut serinfo: SerialStruct = unsafe { std::mem::zeroed() };
        serinfo.reserved_char[0] = 0;
        if ioctl_fails(fd, libc::TIOCGSERIAL, &mut serinfo) {
            return false;
        }
        serinfo.flags &= !ASYNC_SPD_MASK;
        serinfo.flags |= ASYNC_SPD_CUST;
        serinfo.custom_divisor = serinfo.baud_base.wrapping_add(baudrate / 2).wrapping_div(baudrate);
        if serinfo.custom_divisor < 1 {
            serinfo.custom_divisor = 1;
        }
        if ioctl_fails(fd, libc::TIOCSSERIAL, &mut serinfo) {
            return false;
        }
        if ioctl_fails(fd, libc::TIOCGSERIAL, &mut serinfo) {
            return false;
        }
        if serinfo.custom_divisor.wrapping_mul(baudrate) != serinfo.baud_base {
            vprintf!(
                vm,
                "actual baudrate is {} / {} = {:.6}",
                serinfo.baud_base,
                serinfo.custom_divisor,
                serinfo.baud_base as f32 / serinfo.custom_divisor as f32
            );
        }
    }

    let failed = |vm: &mut SedonaVm| {
        vprintf!(vm, "doApplyBaudrate: failed to write settings\n");
        false
    };
    let Ok(mut options) = tcgetattr(fd) else { return failed(vm) };
    // cfsetispeed / cfsetospeed (speed ? speed : B38400)
    if options.set_speed(if speed { baudrate as u32 } else { 38400 }).is_err() {
        return failed(vm);
    }
    options.make_raw();
    options.control_modes |= ControlModes::CLOCAL | ControlModes::CREAD;

    if tcsetattr(fd, OptionalActions::Now, &options).is_err() {
        return failed(vm);
    }
    true
}

pub fn do_apply_rts_control(vm: &mut SedonaVm, fd: BorrowedFd<'_>, _rts: i32) -> bool {
    let failed = |vm: &mut SedonaVm| {
        vprintf!(vm, "doApplyRtsControl: failed to write settings\n");
        false
    };
    let Ok(mut options) = tcgetattr(fd) else { return failed(vm) };

    /* there is no RTS level control on GNU/Linux */
    /* CTS/RTS control is always disabled */
    options.control_modes &= !ControlModes::CRTSCTS;

    if tcsetattr(fd, OptionalActions::Now, &options).is_err() {
        return failed(vm);
    }
    true
}

pub fn do_apply_byte_size(vm: &mut SedonaVm, fd: BorrowedFd<'_>, data_bits: i32) -> bool {
    let options = tcgetattr(fd);
    let size = match data_bits {
        5 => ControlModes::CS5,
        6 => ControlModes::CS6,
        7 => ControlModes::CS7,
        8 => ControlModes::CS8,
        _ => {
            vprintf!(vm, "Unknown byte size ({})\n", data_bits);
            return false;
        }
    };
    let Ok(mut options) = options else { return false };
    options.control_modes &= !ControlModes::CSIZE;
    options.control_modes |= size;

    tcsetattr(fd, OptionalActions::Now, &options).is_ok()
}

pub fn do_apply_parity(vm: &mut SedonaVm, fd: BorrowedFd<'_>, parity: i32) -> bool {
    let options = tcgetattr(fd);
    let mut c = options.as_ref().map(|o| o.control_modes).unwrap_or(ControlModes::empty());

    match parity {
        PARITY_MARK => {
            c |= ControlModes::CMSPAR;
            c |= ControlModes::PARODD;
            c |= ControlModes::PARENB;
        }
        PARITY_SPACE => {
            c |= ControlModes::CMSPAR;
            c &= !ControlModes::PARODD;
            c |= ControlModes::PARENB;
        }
        PARITY_ODD => {
            c &= !ControlModes::CMSPAR;
            c |= ControlModes::PARENB;
            c |= ControlModes::PARODD;
        }
        PARITY_EVEN => {
            c &= !ControlModes::CMSPAR;
            c |= ControlModes::PARENB;
            c &= !ControlModes::PARODD;
        }
        PARITY_NONE => {
            c &= !ControlModes::PARENB;
        }
        _ => {
            vprintf!(vm, "Unknown parity ({})\n", parity);
            return false;
        }
    }

    let Ok(mut options) = options else { return false };
    options.control_modes = c;
    tcsetattr(fd, OptionalActions::Now, &options).is_ok()
}

/// Not called by doApplySettings (in the original neither).
pub fn do_apply_stop_bits(vm: &mut SedonaVm, fd: BorrowedFd<'_>, stop_bits: i32) -> bool {
    let options = tcgetattr(fd);
    let set = match stop_bits {
        1 => false,
        2 => true,
        _ => {
            vprintf!(vm, "Unknown stop bits ({})\n", stop_bits);
            return false;
        }
    };
    let Ok(mut options) = options else { return false };
    options.control_modes.set(ControlModes::CSTOPB, set);

    tcsetattr(fd, OptionalActions::Now, &options).is_ok()
}

pub fn do_apply_rs485_setting(_vm: &mut SedonaVm, fd: BorrowedFd<'_>, rts: i32) -> bool {
    let mut rs485conf = SerialRs485 { flags: 0, delay_rts_before_send: 0, delay_rts_after_send: 0, padding: [0; 5] };

    /* Enable RS485 mode: */
    rs485conf.flags |= SER_RS485_ENABLED;

    if rts != 0 {
        /* Set logical level for RTS pin equal to 1 when sending: */
        rs485conf.flags |= SER_RS485_RTS_ON_SEND;

        /* or, set logical level for RTS pin equal to 0 after sending: */
        rs485conf.flags &= !SER_RS485_RTS_AFTER_SEND;
    } else {
        /* or, set logical level for RTS pin equal to 0 when sending: */
        rs485conf.flags &= !SER_RS485_RTS_ON_SEND;

        /* Set logical level for RTS pin equal to 1 after sending: */
        rs485conf.flags |= SER_RS485_RTS_AFTER_SEND;
    }

    /* Set rts delay before send, if needed: */
    rs485conf.delay_rts_before_send = 0;

    /* Set rts delay after send, if needed: */
    rs485conf.delay_rts_after_send = 0;

    /* Set this flag if you want to receive data even whilst sending data */
    /* rs485conf.flags |= SER_RS485_RX_DURING_TX; */

    // ioctl(fd, TIOCSRS485, &rs485conf) == 0
    !ioctl_fails(fd, libc::TIOCSRS485, &mut rs485conf)
}

pub fn do_reset_settings(_vm: &mut SedonaVm, fd: BorrowedFd<'_>) -> bool {
    let Ok(mut options) = tcgetattr(fd) else { return false };
    options.make_raw();

    tcsetattr(fd, OptionalActions::Now, &options).is_ok()
}
