//
// Copyright (c) 2019 Andrey Skvortsov <andrej.skvortzov@gmail.com>
// Licensed under the Academic Free License version 3.0
//
// Port of src/kits/serial/native/unix/serial_SerialPortNative_common.c
// (and serial_SerialPortNative_unix.h)
//

use std::io::Write;
use std::os::fd::{AsFd, BorrowedFd};

use rustix::fs::{Mode, OFlags};
use rustix::termios::QueueSelector;

use super::serial_serial_port_native_os::*;
use super::MAX_PORT_NUM;
use crate::sedona::*;

/// `static bool debug = false;`
const DEBUG: bool = false;

/// `getMaxPortNum()` (a weak symbol a platform can override)
fn get_max_port_num() -> i32 {
    MAX_PORT_NUM
}

/// `getPortName(portNum)` (a weak symbol a platform can override)
fn get_port_name(port_num: i32) -> String {
    format!("/dev/ttyS{port_num}")
}

fn check_port_num(vm: &mut SedonaVm, port_num: i32) -> bool {
    if port_num > MAX_PORT_NUM {
        vm.flush();
        // writeln! rather than eprintln!, which panics on a write error
        let _ = writeln!(std::io::stderr(), "portNum ({}) is greater than last supported port ({})", port_num, MAX_PORT_NUM);
        return false;
    }
    (port_num > 0) && (port_num <= get_max_port_num())
}

fn print_bytes(vm: &mut SedonaVm, msgp: &[u8]) {
    for b in msgp {
        vprintf!(vm, "{:02X} ", b);
    }
    vprintf!(vm, "\n");
}

fn is_open(vm: &mut SedonaVm, port: i32) -> bool {
    if !check_port_num(vm, port) {
        return false;
    }

    vm.serial.port_handles[port as usize].fd.is_some()
}

fn do_close(vm: &mut SedonaVm, port: i32) {
    // dropping the owner closes the descriptor
    vm.serial.port_handles[port as usize].fd = None;
}

fn do_flush(fd: BorrowedFd<'_>) {
    // purge input and output buffers
    let _ = rustix::termios::tcflush(fd, QueueSelector::IOFlush);
}

/// `read(h->fd, buf, nbytes)`: the number of bytes read or -1
fn do_read_bytes(vm: &mut SedonaVm, port: i32, buf: u32, nbytes: i32) -> i32 {
    let Some(fd) = vm.serial.port_handles[port as usize].fd.as_ref() else { return -1 };
    // a buffer outside of the VM's memory is what EFAULT is to read()
    let Some(bytes) = usize::try_from(nbytes).ok().and_then(|n| vm.mem.slice_mut(buf, n)) else { return -1 };
    let bytes_read = match rustix::io::read(fd, &mut *bytes) {
        Ok(n) => n as i32,
        Err(_) => -1,
    };
    if DEBUG && bytes_read > 0 {
        let copy = bytes[..bytes_read as usize].to_vec();
        vprintf!(vm, "read: ");
        print_bytes(vm, &copy);
    }
    bytes_read
}

// return number of bytes written -
fn do_write_bytes(vm: &mut SedonaVm, port: i32, buf: &[u8]) -> i32 {
    if DEBUG {
        vprintf!(vm, "write: ");
        print_bytes(vm, buf);
    }
    let Some(fd) = vm.serial.port_handles[port as usize].fd.as_ref() else { return -1 };
    match rustix::io::write(fd, buf) {
        Ok(n) => n as i32,
        Err(_) => -1,
    }
}

#[allow(clippy::too_many_arguments)]
fn do_apply_settings(
    vm: &mut SedonaVm,
    fd: BorrowedFd<'_>,
    baud_rate: i32,
    data_bits: i32,
    parity: i32,
    _stop_bits: i32,
    rts: i32,
    rs485: bool,
) -> bool {
    if !do_reset_settings(vm, fd) {
        return false;
    }
    if !do_apply_baudrate(vm, fd, baud_rate) {
        return false;
    }
    if !do_apply_parity(vm, fd, parity) {
        return false;
    }
    if !do_apply_byte_size(vm, fd, data_bits) {
        return false;
    }

    // The C code reads
    //
    //   if (rs485)
    //     if (! doApplyRs485Setting(h, rts)) return false;
    //   else
    //     if (! doApplyRtsControl(h, rts      )) return false;
    //
    // where the else belongs to the inner if: the RTS control is applied
    // after a successful RS485 setting, and nothing is done without rs485.
    #[allow(clippy::collapsible_else_if)]
    if rs485 {
        if !do_apply_rs485_setting(vm, fd, rts) {
            return false;
        } else {
            if !do_apply_rts_control(vm, fd, rts) {
                return false;
            }
        }
    }

    do_flush(fd);

    true
}

// int SerialPort.doInit(int port, int baud, int stopb, int wlen, int parity)
pub fn serial_serial_port_native_do_init_native(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let port_num = vm.param_i(params, 1);
    let baud_rate = vm.param_i(params, 2);
    let data_bits = vm.param_i(params, 3);
    let stop_bits = vm.param_i(params, 4);
    let parity = vm.param_i(params, 5);
    let rts_level = vm.param_i(params, 6);
    let rs485 = vm.param_i(params, 7) != 0;

    if !check_port_num(vm, port_num) {
        vprintf!(vm, "Invalid port {}\n", port_num);
        return NEG_ONE_CELL;
    }

    if is_open(vm, port_num) {
        do_close(vm, port_num);
    }

    let port_name = get_port_name(port_num);
    let fd = match rustix::fs::open(
        port_name.as_str(),
        OFlags::RDWR | OFlags::NOCTTY | OFlags::NONBLOCK | OFlags::SYNC,
        Mode::empty(),
    ) {
        Ok(fd) => fd,
        Err(_) => {
            vprintf!(vm, "Can't open ComPort {}: Error invalid handle\n", port_name);
            return NEG_ONE_CELL;
        }
    };

    // Set exclusive use flag to block other open calls with EBUSY
    if rustix::termios::ioctl_tiocexcl(&fd).is_err() {
        drop(fd); // doClose
        vprintf!(vm, "Can't open ComPort {} exclusively\n", port_name);
        return NEG_ONE_CELL;
    }

    if !do_apply_settings(vm, fd.as_fd(), baud_rate, data_bits, parity, stop_bits, rts_level, rs485) {
        drop(fd); // doClose
        vprintf!(vm, "Can't apply settings ComPort\n");
        return NEG_ONE_CELL;
    }
    do_flush(fd.as_fd());
    vm.serial.port_handles[port_num as usize].fd = Some(fd);
    ZERO_CELL
}

/* Shut down the serial port.  Return 0 if successful. */
/* int SerialPort.doClose(int port) */
pub fn serial_serial_port_native_do_close_native(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let port_num = vm.param_i(params, 1);

    if !is_open(vm, port_num) {
        return NEG_ONE_CELL;
    }

    do_close(vm, port_num);
    ZERO_CELL
}

/* Read one byte from port.  Return byte value, or -1 if no byte was */
/* available.  (non-blocking) */
/* int  SerialPort.doRead(int port) */
pub fn serial_serial_port_native_do_read_native(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let port_num = vm.param_i(params, 1);

    if !is_open(vm, port_num) {
        return NEG_ONE_CELL;
    }

    let mut ch = [0u8; 1];
    let bytes_read = match vm.serial.port_handles[port_num as usize].fd.as_ref() {
        Some(fd) => rustix::io::read(fd, &mut ch[..]).map(|n| n as i32).unwrap_or(-1),
        None => -1,
    };
    if DEBUG && bytes_read > 0 {
        vprintf!(vm, "read: ");
        print_bytes(vm, &ch);
    }

    if bytes_read != 1 {
        return NEG_ONE_CELL;
    }

    ival_cell(ch[0] as i32)
}

/* int  SerialPort.doWrite(int port, int c) */
pub fn serial_serial_port_native_do_write_native(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let port_num = vm.param_i(params, 1);
    let ch = vm.param_i(params, 2) as u8;

    if !is_open(vm, port_num) {
        return NEG_ONE_CELL;
    }

    let bytes_written = do_write_bytes(vm, port_num, &[ch]);
    if bytes_written != 1 {
        NEG_ONE_CELL
    } else {
        ZERO_CELL
    }
}

/* Read up to n bytes from port into array y.  Return number of bytes */
/* read, or -1 if an error occurred.  (non-blocking) */
/* int  SerialPort.doReadBytes(int port, byte[] y, int off, int len) */
pub fn serial_serial_port_native_do_read_bytes_native(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let port_num = vm.param_i(params, 1);
    let pu8_buf = vm.param(params, 2);
    let off = vm.param_i(params, 3);
    let nbytes = vm.param_i(params, 4);

    if !is_open(vm, port_num) {
        return NEG_ONE_CELL;
    }

    let pu8_buf = pu8_buf.wrapping_add(off as u32);
    let bytes_read = do_read_bytes(vm, port_num, pu8_buf, nbytes);
    ival_cell(bytes_read)
}

/* Write up to n bytes to port from array y.  Return number of bytes */
/* written, or -1 if an error occurred. */
/* int  SerialPort.doWriteBytes(int port, byte[] y, int off, int len) */
pub fn serial_serial_port_native_do_write_bytes_native(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let port_num = vm.param_i(params, 1);
    let pu8_buf = vm.param(params, 2);
    let off = vm.param_i(params, 3);
    let nbytes = vm.param_i(params, 4);

    if !is_open(vm, port_num) {
        return NEG_ONE_CELL;
    }

    let pu8_buf = pu8_buf.wrapping_add(off as u32);
    // a buffer outside of the VM's memory is what EFAULT is to write()
    let Some(bytes) = usize::try_from(nbytes).ok().and_then(|n| vm.mem.slice(pu8_buf, n)).map(<[u8]>::to_vec) else {
        return NEG_ONE_CELL;
    };
    let bytes_written = do_write_bytes(vm, port_num, &bytes);
    if bytes_written == -1 {
        return NEG_ONE_CELL;
    }
    ival_cell(bytes_written)
}
