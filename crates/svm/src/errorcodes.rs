//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   6 Mar 07  Brian Frank  Creation
//
// Port of src/native/vm/errorcodes.h
//

//
// Errors codes are assigned as follows:
//
//   Non-recoverable:
//     [C code: 1-39]
//     [Sedona: 40-99]
//     - don't attempt to auto-restart application because
//       the vm, scode, or app itself is invalid
//
//   Recoverable:
//     [C code: 100-139]
//     [Sedona: 140-249]
//     - something went wrong at runtime, but if we auto-restart
//       the app things will probably start working again (at
//       least for a little while)
//
//   Special:
//     [250-255]
//     - special codes shared b/w C and Sedona code
//

// Convenience defns for detecting error type
pub const ERR_MIN_UNRECOVERABLE_SCODE: i32 = 1;
pub const ERR_MAX_UNRECOVERABLE_SCODE: i32 = 39;
pub const ERR_MIN_UNRECOVERABLE_APP: i32 = 40;
pub const ERR_MAX_UNRECOVERABLE_APP: i32 = 99;

// non-recoverable: bootstrap
pub const ERR_MALLOC_IMAGE: i32 = 1;
pub const ERR_MALLOC_STACK: i32 = 2;
pub const ERR_MALLOC_STATIC_DATA: i32 = 3;
pub const ERR_INPUT_FILE_NOT_FOUND: i32 = 4;
pub const ERR_CANNOT_READ_INPUT_FILE: i32 = 5;

// non-recoverable: bad image
pub const ERR_BAD_IMAGE_MAGIC: i32 = 6;
pub const ERR_BAD_IMAGE_VERSION: i32 = 7;
pub const ERR_BAD_IMAGE_BLOCK_SIZE: i32 = 8;
pub const ERR_BAD_IMAGE_REF_SIZE: i32 = 9;
pub const ERR_BAD_IMAGE_CODE_SIZE: i32 = 10;

// non-recoverable: runtime errors
pub const ERR_UNKNOWN_OPCODE: i32 = 11;
pub const ERR_MISSING_NATIVE: i32 = 12;

// recoverable: runtime errors
pub const ERR_NULL_POINTER: i32 = 100;
pub const ERR_STACK_OVERFLOW: i32 = 101;
pub const ERR_INVALID_METHOD_PARAMS: i32 = 102;

// special codes (shared with Sedona)
pub const ERR_YIELD: i32 = 253;
pub const ERR_RESTART: i32 = 254;
pub const ERR_HIBERNATE: i32 = 255;

//////////////////////////////////////////////////////////////////////////
// Rust port additions
//////////////////////////////////////////////////////////////////////////

// The C VM has no codes for these: there the process dies with SIGSEGV or
// SIGFPE.  The port never touches host memory through a Sedona reference,
// so it reports the condition and unwinds the current vmCall instead.  When
// that vmCall is a nested one (a native calling back into the VM), the error
// stays latched in `SedonaVm::fatal_error` and every enclosing vmCall unwinds
// with the same code without running more Sedona code, so the run stops
// where the C process would have died ("Cannot run VM (103)" instead of a
// signal).

/// A Sedona reference pointed outside of the VM's address space (SIGSEGV in C).
pub const ERR_INVALID_MEMORY_ACCESS: i32 = 103;
/// Integer division by zero, or INT_MIN / -1 (SIGFPE on x86 in C).
pub const ERR_DIVIDE_BY_ZERO: i32 = 104;
