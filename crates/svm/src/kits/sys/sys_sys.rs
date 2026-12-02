//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   28 Mar 07  Brian Frank  Creation
//
// Port of src/kits/sys/native/sys_Sys.c
//

use crate::sedona::*;

//////////////////////////////////////////////////////////////////////////
// Memory Management
//////////////////////////////////////////////////////////////////////////

// static byte[] Sys.malloc(int num)
pub fn sys_sys_malloc(vm: &mut SedonaVm, params: usize) -> NativeResult {
    // (size_t)params[0].ival: a negative int is a huge size, malloc fails
    let num = vm.param(params, 0);
    aval_cell(vm.mem.malloc(num))
}

// static void Sys.free(Obj mem)
pub fn sys_sys_free(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let mem = vm.param(params, 0);

    if mem != 0 {
        vm.mem.free(mem);
    }

    NULL_CELL
}

// static void Sys.copy(byte[] src, int srcOff, byte[] dest, int destOff, int num)
pub fn sys_sys_copy(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let src = vm.param(params, 0);
    let src_off = vm.param(params, 1);
    let dest = vm.param(params, 2);
    let dest_off = vm.param(params, 3);
    let num = vm.param_i(params, 4);

    if num > 0 {
        vm.mem.memmove(dest.wrapping_add(dest_off), src.wrapping_add(src_off), num as usize);
    }

    ZERO_CELL
}

// static void compareBytes(byte[] a, int aoff, byte[] b, int boff, int len)
pub fn sys_sys_compare_bytes(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let a = vm.param(params, 0).wrapping_add(vm.param(params, 1));
    let b = vm.param(params, 2).wrapping_add(vm.param(params, 3));
    let len = vm.param_i(params, 4);

    for i in 0..len.max(0) as u32 {
        let ai = vm.mem.load_u8(a.wrapping_add(i));
        let bi = vm.mem.load_u8(b.wrapping_add(i));
        if vm.mem.fault.is_some() {
            break;
        }
        if ai != bi {
            return if ai < bi { NEG_ONE_CELL } else { ONE_CELL };
        }
    }

    ZERO_CELL
}

// static void setBytes(int val, byte[] bytes, int off, int len)
pub fn sys_sys_set_bytes(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let val = vm.param(params, 0) as u8;
    let bytes = vm.param(params, 1).wrapping_add(vm.param(params, 2));
    // (size_t)len: a negative length is a huge one, which faults
    let len = vm.param(params, 3) as usize;

    match vm.mem.slice_mut(bytes, len) {
        Some(mem) => mem.fill(val),
        None => vm.mem.set_fault(bytes),
    }
    NULL_CELL
}

// static void andBytes(int mask, byte[] bytes, int off, int bytesLen)
pub fn sys_sys_and_bytes(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let mask = vm.param(params, 0) as u8;
    let bytes = vm.param(params, 1).wrapping_add(vm.param(params, 2));
    let len = vm.param(params, 3) as usize;

    // (the C code unrolls lengths up to 8 with a switch)
    match vm.mem.slice_mut(bytes, len) {
        Some(mem) => mem.iter_mut().for_each(|b| *b &= mask),
        None => vm.mem.set_fault(bytes),
    }

    NULL_CELL
}

// static void orBytes(int mask, byte[] bytes, int off, int bytesLen)
pub fn sys_sys_or_bytes(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let mask = vm.param(params, 0) as u8;
    let bytes = vm.param(params, 1).wrapping_add(vm.param(params, 2));
    let len = vm.param(params, 3) as usize;

    match vm.mem.slice_mut(bytes, len) {
        Some(mem) => mem.iter_mut().for_each(|b| *b |= mask),
        None => vm.mem.set_fault(bytes),
    }

    NULL_CELL
}

// static byte[] scodeAddr()
pub fn sys_sys_scode_addr(vm: &mut SedonaVm, _params: usize) -> NativeResult {
    aval_cell(vm.mem.code_base())
}

////////////////////////////////////////////////////////////////
// Float/Bit Conversion
////////////////////////////////////////////////////////////////

// int Sys.floatToBits(float)
pub fn sys_sys_float_to_bits(vm: &mut SedonaVm, params: usize) -> NativeResult {
    // assume processor uses IEEE 754 format
    vm.param(params, 0) as NativeResult
}

// long Sys.doubleToBits(double)
pub fn sys_sys_double_to_bits(vm: &mut SedonaVm, params: usize) -> NativeResult {
    // assume processor uses IEEE 754 format
    vm.param_wide(params, 0)
}

// float Sys.bitsToFloat(int)
pub fn sys_sys_bits_to_float(vm: &mut SedonaVm, params: usize) -> NativeResult {
    // assume processor uses IEEE 754 format
    vm.param(params, 0) as NativeResult
}

// double Sys.bitsToDouble(long)
pub fn sys_sys_bits_to_double(vm: &mut SedonaVm, params: usize) -> NativeResult {
    // assume processor uses IEEE 754 format
    vm.param_wide(params, 0)
}
