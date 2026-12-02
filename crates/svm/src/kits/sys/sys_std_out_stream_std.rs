//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   04 Apr 07  Brian Frank  Creation
//
// Port of src/kits/sys/native/std/sys_StdOutStream_std.c
//

use crate::sedona::*;

// bool StdOutStream.doWrite(int)
pub fn sys_std_out_stream_do_write(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let b = vm.param_i(params, 0);

    // putchar(b) writes (unsigned char)b
    vm.print(&[b as u8]);
    if b == b'\n' as i32 {
        vm.flush();
    }

    TRUE_CELL
}

// bool StdOutStream.doWriteBytes(byte[], int, int)
pub fn sys_std_out_stream_do_write_bytes(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let buf = vm.param(params, 0).wrapping_add(vm.param(params, 1));
    // fwrite's size_t count: a negative int is a huge one, which faults
    let len = vm.param(params, 2) as usize;

    match vm.mem.slice(buf, len) {
        Some(bytes) => {
            let _ = vm.out.write_all(bytes);
        }
        None => vm.mem.set_fault(buf),
    }

    TRUE_CELL
}

// void StdOutStream.doFlush()
pub fn sys_std_out_stream_do_flush(vm: &mut SedonaVm, _params: usize) -> NativeResult {
    vm.flush();
    NULL_CELL
}
