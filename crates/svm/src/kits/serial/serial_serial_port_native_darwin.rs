//
// Copyright (c) 2019 Andrey Skvortsov <andrej.skvortzov@gmail.com>
// Licensed under the Academic Free License version 3.0
//
// Port of src/kits/serial/native/unix/serial_SerialPortNative_darwin.c:
// nothing is implemented for this platform, so opening a port always
// fails in doApplySettings.
//

use std::os::fd::BorrowedFd;

use crate::sedona::SedonaVm;

pub fn do_apply_baudrate(vm: &mut SedonaVm, _fd: BorrowedFd<'_>, _baudrate: i32) -> bool {
    vprintf!(vm, "doApplyBaudrate not yet implemented for the platform.\n");
    false
}

pub fn do_apply_rts_control(vm: &mut SedonaVm, _fd: BorrowedFd<'_>, _rts: i32) -> bool {
    vprintf!(vm, "doApplyRtsControl not yet implemented for the platform.\n");
    false
}

pub fn do_apply_byte_size(vm: &mut SedonaVm, _fd: BorrowedFd<'_>, _data_bits: i32) -> bool {
    vprintf!(vm, "doApplyByteSize not yet implemented for the platform.\n");
    false
}

pub fn do_apply_parity(vm: &mut SedonaVm, _fd: BorrowedFd<'_>, _parity: i32) -> bool {
    vprintf!(vm, "doApplyParity not yet implemented for the platform.\n");
    false
}

pub fn do_apply_stop_bits(vm: &mut SedonaVm, _fd: BorrowedFd<'_>, _stop_bits: i32) -> bool {
    vprintf!(vm, "doApplyStopBits not yet implemented for the platform.\n");
    false
}

pub fn do_apply_rs485_setting(vm: &mut SedonaVm, _fd: BorrowedFd<'_>, _rts: i32) -> bool {
    vprintf!(vm, "doApplyRs485Setting not yet implemented for the platform.\n");
    false
}

pub fn do_reset_settings(vm: &mut SedonaVm, _fd: BorrowedFd<'_>) -> bool {
    vprintf!(vm, "doResetSettings not yet implemented for the platform.\n");
    false
}
