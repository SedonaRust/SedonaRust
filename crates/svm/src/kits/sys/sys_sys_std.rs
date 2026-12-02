//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   28 Mar 07  Brian Frank  Creation
//
// Port of src/kits/sys/native/std/sys_Sys_std.c
//

use crate::printf;
use crate::sedona::*;

//////////////////////////////////////////////////////////////////////////
// String Formating
//////////////////////////////////////////////////////////////////////////

/// The C code formats into `static char strbuf[32]` and returns its
/// address, so every call overwrites the previous result.  "%f" of a large
/// float or double does not fit in 32 bytes there (a buffer overrun which
/// goes unnoticed); the port's buffer takes the longest possible result.
const STRBUF_SIZE: u32 = 352;

// shared buffer
fn strbuf(vm: &mut SedonaVm, s: &str) -> NativeResult {
    if vm.sys.strbuf == 0 {
        vm.sys.strbuf = vm.mem.malloc(STRBUF_SIZE);
    }
    let addr = vm.sys.strbuf;
    let bytes = &s.as_bytes()[..s.len().min(STRBUF_SIZE as usize - 1)];
    vm.mem.write_bytes(addr, bytes);
    vm.mem.store_u8(addr + bytes.len() as u32, 0);
    aval_cell(addr)
}

// Str Sys.intStr(int)
pub fn sys_sys_int_str(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let i = vm.param_i(params, 0);
    strbuf(vm, &printf::fmt_d(i))
}

// Str Sys.hexStr(int)
pub fn sys_sys_hex_str(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let i = vm.param_i(params, 0);
    strbuf(vm, &printf::fmt_x(i))
}

// Str Sys.longStr(int)
pub fn sys_sys_long_str(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let i = vm.param_wide(params, 0);
    strbuf(vm, &printf::fmt_lld(i))
}

// Str Sys.longHexStr(int)
pub fn sys_sys_long_hex_str(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let i = vm.param_wide(params, 0);
    strbuf(vm, &printf::fmt_llx(i))
}

// Str Sys.floatStr(float)
pub fn sys_sys_float_str(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let f = vm.param_f(params, 0);
    strbuf(vm, &printf::fmt_f(f as f64))
}

// Str Sys.doubleStr(float)
pub fn sys_sys_double_str(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let d = f64::from_bits(vm.param_wide(params, 0) as u64);
    strbuf(vm, &printf::fmt_f(d))
}

//////////////////////////////////////////////////////////////////////////
// Utils
//////////////////////////////////////////////////////////////////////////

// int Sys.rand()
pub fn sys_sys_rand(vm: &mut SedonaVm, _params: usize) -> NativeResult {
    ival_cell(vm.sys.rand.next())
}

/// `rand()` of glibc, which the VM never seeds: the additive feedback
/// generator of `random()` (TYPE_3: x^31 + x^3 + 1) in its `srand(1)`
/// state, so the sequence is the same in every run.
pub struct Rand {
    /// the last 34 values of the recurrence, oldest first
    r: Vec<u32>,
}

impl Default for Rand {
    fn default() -> Rand {
        Rand::new(1)
    }
}

impl Rand {
    pub fn new(seed: u32) -> Rand {
        let mut r: Vec<i32> = Vec::with_capacity(344);
        r.push(if seed == 0 { 1 } else { seed as i32 });
        for i in 1..31 {
            // 16807 * r[i-1] % 2147483647 without overflowing 32 bits
            let hi = r[i - 1] / 127773;
            let lo = r[i - 1] % 127773;
            let mut word = 16807i32.wrapping_mul(lo).wrapping_sub(2836i32.wrapping_mul(hi));
            if word < 0 {
                word = word.wrapping_add(2147483647);
            }
            r.push(word);
        }
        let mut r: Vec<u32> = r.into_iter().map(|x| x as u32).collect();
        for i in 31..34 {
            r.push(r[i - 31]);
        }
        // the first 310 values are discarded
        for i in 34..344 {
            r.push(r[i - 31].wrapping_add(r[i - 3]));
        }
        Rand { r: r.split_off(344 - 34) }
    }

    /// The next number, in [0, RAND_MAX] with RAND_MAX = 2147483647.
    pub fn next(&mut self) -> i32 {
        let n = self.r.len();
        let val = self.r[n - 31].wrapping_add(self.r[n - 3]);
        self.r.remove(0);
        self.r.push(val);
        (val >> 1) as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rand_is_the_unseeded_glibc_sequence() {
        let mut r = Rand::default();
        let got: Vec<i32> = (0..8).map(|_| r.next()).collect();
        assert_eq!(
            got,
            [1804289383, 846930886, 1681692777, 1714636915, 1957747793, 424238335, 719885386, 1649760492]
        );
    }
}
