//
// Copyright (c) 2008 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   06 Mar 08  Brian Frank  Creation
//
// Port of src/kits/inet/native/sha1/inet_Crypto_sha1.c
//

use super::inet_sha1::*;
use crate::sedona::*;

//
// This implementation of Crypt.sha1 uses the code straight
// from RFC 3174:
//
//    http://tools.ietf.org/html/rfc3174
//
// static void sha1(byte[] input, int inputOff, int len, byte[] output, int outputOff)
//
pub fn inet_crypto_sha1(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let in_ = vm.param(params, 0);
    let in_off = vm.param_i(params, 1);
    let len = vm.param_i(params, 2);
    let out = vm.param(params, 3);
    let out_off = vm.param_i(params, 4);

    let in_ = in_.wrapping_add(in_off as u32);
    let out = out.wrapping_add(out_off as u32);

    let mut cx = Sha1Context::new();
    // SHA1Input: a zero length or a NULL array is not hashed
    if len != 0 && in_ != 0 {
        // the length is unsigned in C: a negative one runs off the array
        match usize::try_from(len).ok().and_then(|len| vm.mem.slice(in_, len)) {
            Some(input) => {
                cx.input(input);
            }
            None => {
                vm.mem.set_fault(in_);
                return NULL_CELL;
            }
        }
    }
    // SHA1Result: a NULL digest is not written
    if out != 0 {
        let mut digest = [0u8; SHA1_HASH_SIZE];
        cx.result(&mut digest);
        vm.mem.write_bytes(out, &digest);
    }

    NULL_CELL
}
