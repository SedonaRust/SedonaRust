//
// Copyright (c) 2008 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   4 Nov 08  Brian Frank  Creation
//
// Port of src/kits/sys/native/sys_Str.c
//

use crate::sedona::*;

// static Str fromBytes(byte[] buf, int len)
pub fn sys_str_from_bytes(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let buf = vm.param(params, 0);
    let off = vm.param(params, 1);

    aval_cell(buf.wrapping_add(off))
}
