//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   22 May 07  Brian Frank  Creation
//
// Port of src/kits/sys/native/sys_Test.c
//

use crate::memory::block2addr;
use crate::sedona::*;

// int Test.doMain(Obj testToRun)
pub fn sys_test_do_main(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let test_name = vm.mem.cstr_vec(vm.param(params, 0));
    let cb = vm.mem.code_base();
    let tests_bix = vm.mem.load_u16(cb + 18);
    let index = test_name.len();

    if test_name.is_empty() {
        vm.print(b"-- Running all svm tests...\n");
    } else {
        vm.print(b"-- Running svm test: ");
        vm.print(&test_name);
        vm.print(b"\n");
    }

    // lookup tests table
    if tests_bix == 0 {
        return NEG_ONE_CELL;
    }
    let mut tests = block2addr(cb, tests_bix);

    // iterate through the tests
    let num_tests = vm.mem.load_u16(tests) as u32;
    if num_tests == 0 {
        return NEG_ONE_CELL;
    }
    tests += 2;
    for i in 0..num_tests {
        let slot = vm.mem.load_u16(tests + i * 4);
        let qname = vm.qname_slot(slot);
        let curr_asserts = vm.assert_successes;
        if index > 0 && !contains(&qname, &test_name) {
            continue;
        }
        vm.print(b"-- svm test ");
        vm.print(&qname);
        let method = vm.mem.load_u16(tests + i * 4 + 2);
        vm.vm_call(method, &[]);
        // port addition: the C process died in the test (SIGSEGV /
        // SIGFPE); run no further tests, let the caller unwind
        if vm.fatal_error.is_some() {
            return NULL_CELL;
        }
        vprintf!(vm, " [{} verifies]\n", vm.assert_successes.wrapping_sub(curr_asserts) as i32);
    }

    // return number of failures
    ival_cell(vm.assert_failures as i32)
}

/// `strstr(haystack, needle) != NULL`
fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    needle.is_empty() || haystack.windows(needle.len()).any(|w| w == needle)
}

#[cfg(test)]
mod tests {
    use super::contains;

    #[test]
    fn strstr() {
        assert!(contains(b"sys::SysTest.testBytes", b"SysTest"));
        assert!(contains(b"sys::SysTest.testBytes", b"sys::SysTest.testBytes"));
        assert!(contains(b"abc", b""));
        assert!(!contains(b"sys::SysTest", b"sys::SysTest.testBytes"));
        assert!(!contains(b"", b"a"));
    }
}
