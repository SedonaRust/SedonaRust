//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   4 Mar 07  Brian Frank  Creation
//
// Port of src/native/vm/sedona.h: the Cell and SedonaVM definitions and the
// getters/setters natives use to reach into Sedona objects.
//

use std::io::Write;

use crate::kits::inet::InetNatives;
use crate::kits::serial::SerialNatives;
use crate::kits::sys::SysNatives;
use crate::memory::{block2addr, Memory};
use crate::nativetable::NativeTable;

//////////////////////////////////////////////////////////////////////////
// Macros
//////////////////////////////////////////////////////////////////////////

pub const NULLBOOL: i32 = 2;
pub const NULLFLOAT: u32 = 0x7fc00000;
pub const NULLDOUBLE: u64 = 0x7ff8000000000000;

//////////////////////////////////////////////////////////////////////////
// Cell Definitions
//////////////////////////////////////////////////////////////////////////

/// Cell is a single stack unit capable of holding a 32-bit int, 32-bit
/// float, or a memory pointer.  In C it is a union; here it is the raw 32
/// bits: `ival` is `cell as i32`, `fval` is `f32::from_bits(cell)` and `aval`
/// is the cell itself, an address in the VM's `Memory` (0 is NULL).
pub type Cell = u32;

/// What a native method returns.
///
/// The C natives come in two shapes, `Cell f(vm, params)` and, for natives
/// returning long/double, `int64_t f(vm, params)`; the native table stores
/// both as `NativeMethod` and the CallNative / CallNativeWide opcodes decide
/// how to call the function and read its result (the compiler emits the
/// opcode matching the native's declaration; a mismatch is undefined
/// behaviour in C).  A single 64-bit value models both: CallNative pushes
/// the low 32 bits as the Cell, CallNativeWide pushes all 64.
pub type NativeResult = i64;

// Cell constants
/// Cell constant for false, 0, 0.0f, and NULL
pub const ZERO_CELL: NativeResult = 0;
/// Cell constant for true, 1
pub const ONE_CELL: NativeResult = 1;
/// Cell constant for -1
pub const NEG_ONE_CELL: NativeResult = 0xffff_ffff;
/// Cell constant for NULL
pub const NULL_CELL: NativeResult = ZERO_CELL;
/// Cell constant for false
pub const FALSE_CELL: NativeResult = ZERO_CELL;
/// Cell constant for true
pub const TRUE_CELL: NativeResult = ONE_CELL;

/// Wrap an `ival` result.
#[inline(always)]
pub fn ival_cell(i: i32) -> NativeResult {
    i as u32 as NativeResult
}

/// Wrap an `aval` result.
#[inline(always)]
pub fn aval_cell(a: u32) -> NativeResult {
    a as NativeResult
}

//////////////////////////////////////////////////////////////////////////
// Type Definitions
//////////////////////////////////////////////////////////////////////////

// Primitive Type Ids
pub const VOID_TYPE_ID: u8 = 0;
pub const BOOL_TYPE_ID: u8 = 1;
pub const BYTE_TYPE_ID: u8 = 2;
pub const SHORT_TYPE_ID: u8 = 3;
pub const INT_TYPE_ID: u8 = 4;
pub const LONG_TYPE_ID: u8 = 5;
pub const FLOAT_TYPE_ID: u8 = 6;
pub const DOUBLE_TYPE_ID: u8 = 7;
pub const BUF_TYPE_ID: u8 = 8;

//////////////////////////////////////////////////////////////////////////
// SedonaVM Definitions
//////////////////////////////////////////////////////////////////////////

/// NativeMethod is a function which implements a native method.  It gets
/// the VM and the index of its first parameter cell on the VM stack (the
/// C `Cell* params`); read the parameters with `SedonaVm::param*`.
pub type NativeMethod = fn(vm: &mut SedonaVm, params: usize) -> NativeResult;

/// Number of cells in the stack segment: main.c allocates 16384 bytes and a
/// Cell of the 32-bit build is 4 bytes.
pub const STACK_MAX_CELLS: usize = 16384 / 4;

/// Number of cells actually allocated for the stack.  The C VM checks for
/// overflow only between instructions (`sp >= maxStackAddr`), so a call may
/// run past the end by its arguments, frame and locals before the check
/// fires; the slack keeps that harmless.  A power of two, so indices can be
/// masked instead of bounds checked.
pub const STACK_ALLOC_CELLS: usize = 8192;
pub const STACK_MASK: usize = STACK_ALLOC_CELLS - 1;

/// SedonaVM
pub struct SedonaVm {
    // memory segments
    /// the VM's address space; holds the code image at `mem.code_base()`
    /// (codeBaseAddr / codeSize) and everything malloc'ed
    pub mem: Memory,
    /// the stack segment (stackBaseAddr); not part of the address space
    /// since Sedona code cannot take the address of a stack cell
    pub stack: Box<[Cell; STACK_ALLOC_CELLS]>,
    /// num cells available for stack (stackMaxSize / sizeof(Cell))
    pub stack_max_cells: usize,
    /// current stack pointer, as an index into `stack`
    pub sp: usize,

    // main method arguments
    /// address of the list of C string arguments (a `Str[]`)
    pub args: u32,
    /// number of arguments
    pub args_len: i32,

    // callbacks (or None to disable)
    pub on_assert_failure: Option<fn(vm: &mut SedonaVm, location: &[u8], linenum: u16)>,

    // results
    /// num of times assert(true) was called
    pub assert_successes: u32,
    /// num of times assert(false) was called
    pub assert_failures: u32,

    /// native method table
    pub native_table: NativeTable,

    // private fields
    /// base for static field data (0 until vmInit)
    pub data_base_addr: u32,

    //////////////////////////////////////////////////////////////////////
    // Rust port additions
    //////////////////////////////////////////////////////////////////////
    /// Everything the C code sends to `stdout` (printf, putchar, fwrite).
    pub out: Box<dyn Write>,
    /// main.c's global `yieldNs`
    pub yield_ns: i64,
    /// state of the sys kit natives (the C code's statics)
    pub sys: SysNatives,
    /// state of the inet kit natives (the open sockets)
    pub inet: InetNatives,
    /// state of the serial kit natives (the C code's `portHandles`)
    pub serial: SerialNatives,
    /// Set once an invalid memory access or a divide by zero has been
    /// reported: the conditions which kill the C process (SIGSEGV /
    /// SIGFPE).  The port reports them and unwinds the vmCall instead
    /// (see errorcodes.rs); this keeps the whole run unwinding when that
    /// vmCall was a nested one made by a native (Type.malloc,
    /// Component.invoke*, Test.doMain), so that no more Sedona code runs
    /// after the fault, as in C.  Cleared when the VM is entered again.
    pub fatal_error: Option<i32>,
}

impl SedonaVm {
    /// A VM for the given scode image, with what `commonVmSetup` sets up
    /// apart from the callbacks: stack, native table.  `args` still need to
    /// be set before the VM is run.
    pub fn new(code: &[u8], native_table: NativeTable, out: Box<dyn Write>) -> SedonaVm {
        let stack: Box<[Cell; STACK_ALLOC_CELLS]> = match vec![0; STACK_ALLOC_CELLS].into_boxed_slice().try_into() {
            Ok(s) => s,
            Err(_) => unreachable!("vec has STACK_ALLOC_CELLS elements"),
        };
        SedonaVm {
            mem: Memory::new(code),
            stack,
            stack_max_cells: STACK_MAX_CELLS,
            sp: 0,
            args: 0,
            args_len: 0,
            on_assert_failure: None,
            assert_successes: 0,
            assert_failures: 0,
            native_table,
            data_base_addr: 0,
            out,
            yield_ns: 0,
            sys: SysNatives::default(),
            inet: InetNatives::default(),
            serial: SerialNatives::default(),
            fatal_error: None,
        }
    }

    /// Carry the natives' process-wide state over from the VM this one
    /// replaces (platform mode's ERR_RESTART).  The C code reuses one
    /// process, so its native statics live on across a restart: the
    /// `rand()` sequence, the open `FILE`s (unflushed), the ticks base, the
    /// sockets and the serial ports.  What points into the old address
    /// space (`strbuf`, the string literals) starts afresh, as the new image
    /// gets a new address space.
    pub fn inherit_native_state(&mut self, old: SedonaVm) {
        let SedonaVm { sys, inet, serial, yield_ns, .. } = old;
        self.sys.files = sys.files;
        self.sys.rand = sys.rand;
        self.sys.ticks = sys.ticks;
        self.inet = inet;
        self.serial = serial;
        self.yield_ns = yield_ns;
    }

    /// Set the main method arguments: copies the strings into VM memory as
    /// a NULL terminated `char*[]`, like the `argv` tail main.c points at.
    pub fn set_args<S: AsRef<[u8]>>(&mut self, args: &[S]) {
        let list = self.mem.malloc((args.len() as u32 + 1) * 4);
        for (i, arg) in args.iter().enumerate() {
            let s = self.new_cstr(arg.as_ref());
            self.mem.store_u32(list + i as u32 * 4, s);
        }
        self.args = list;
        self.args_len = args.len() as i32;
    }

    /// Allocate a null terminated copy of `s` in VM memory.
    pub fn new_cstr(&mut self, s: &[u8]) -> u32 {
        let addr = self.mem.malloc(s.len() as u32 + 1);
        self.mem.write_bytes(addr, s);
        addr
    }

    //////////////////////////////////////////////////////////////////////
    // Native parameters
    //////////////////////////////////////////////////////////////////////

    /// `params[i]` (as raw cell: an `aval`, or the bits of an ival/fval)
    #[inline(always)]
    pub fn param(&self, params: usize, i: usize) -> Cell {
        self.stack[(params + i) & STACK_MASK]
    }

    /// `params[i].ival`
    #[inline(always)]
    pub fn param_i(&self, params: usize, i: usize) -> i32 {
        self.param(params, i) as i32
    }

    /// `params[i].fval`
    #[inline(always)]
    pub fn param_f(&self, params: usize, i: usize) -> f32 {
        f32::from_bits(self.param(params, i))
    }

    /// `*(int64_t*)(params+i)`: a long/double occupies two cells, low word
    /// first
    #[inline(always)]
    pub fn param_wide(&self, params: usize, i: usize) -> i64 {
        (self.param(params, i) as u64 | (self.param(params, i + 1) as u64) << 32) as i64
    }

    //////////////////////////////////////////////////////////////////////
    // Output
    //////////////////////////////////////////////////////////////////////

    /// Write raw bytes to stdout (errors are ignored as printf's are).
    pub fn print(&mut self, bytes: &[u8]) {
        let _ = self.out.write_all(bytes);
    }

    /// `fflush(stdout)`
    pub fn flush(&mut self) {
        let _ = self.out.flush();
    }

    //////////////////////////////////////////////////////////////////////
    // Getters
    //////////////////////////////////////////////////////////////////////

    #[inline(always)]
    fn at(self_: u32, offset: i32) -> u32 {
        self_.wrapping_add(offset as u32)
    }

    pub fn get_const(&mut self, self_: u32, offset: i32) -> u32 {
        let bix = self.mem.load_u16(Self::at(self_, offset));
        block2addr(self.mem.code_base(), bix)
    }

    pub fn get_byte(&mut self, self_: u32, offset: i32) -> u8 {
        self.mem.load_u8(Self::at(self_, offset))
    }

    pub fn get_short(&mut self, self_: u32, offset: i32) -> u16 {
        self.mem.load_u16(Self::at(self_, offset))
    }

    pub fn get_int(&mut self, self_: u32, offset: i32) -> i32 {
        self.mem.load_u32(Self::at(self_, offset)) as i32
    }

    pub fn get_float(&mut self, self_: u32, offset: i32) -> f32 {
        f32::from_bits(self.mem.load_u32(Self::at(self_, offset)))
    }

    pub fn get_wide(&mut self, self_: u32, offset: i32) -> i64 {
        self.mem.load_u64(Self::at(self_, offset)) as i64
    }

    pub fn get_ref(&mut self, self_: u32, offset: i32) -> u32 {
        self.mem.load_u32(Self::at(self_, offset))
    }

    pub fn get_inline(&mut self, self_: u32, offset: i32) -> u32 {
        Self::at(self_, offset)
    }

    //////////////////////////////////////////////////////////////////////
    // Setters
    //////////////////////////////////////////////////////////////////////

    pub fn set_byte(&mut self, self_: u32, offset: i32, val: u8) {
        self.mem.store_u8(Self::at(self_, offset), val)
    }

    pub fn set_short(&mut self, self_: u32, offset: i32, val: u16) {
        self.mem.store_u16(Self::at(self_, offset), val)
    }

    pub fn set_int(&mut self, self_: u32, offset: i32, val: i32) {
        self.mem.store_u32(Self::at(self_, offset), val as u32)
    }

    pub fn set_float(&mut self, self_: u32, offset: i32, val: f32) {
        self.mem.store_u32(Self::at(self_, offset), val.to_bits())
    }

    pub fn set_wide(&mut self, self_: u32, offset: i32, val: i64) {
        self.mem.store_u64(Self::at(self_, offset), val as u64)
    }

    pub fn set_ref(&mut self, self_: u32, offset: i32, val: u32) {
        self.mem.store_u32(Self::at(self_, offset), val)
    }

    //////////////////////////////////////////////////////////////////////
    // Reflection accessors
    //////////////////////////////////////////////////////////////////////

    // sys::Component
    pub fn get_comp_type(&mut self, self_: u32) -> u32 {
        self.get_const(self_, 2)
    }

    // sys::Kit
    pub fn get_kit_name(&mut self, self_: u32) -> u32 {
        self.get_const(self_, 2)
    }

    // sys::Type
    pub fn get_type_id(&mut self, self_: u32) -> u8 {
        self.get_byte(self_, 0)
    }
    pub fn get_type_name(&mut self, self_: u32) -> u32 {
        self.get_const(self_, 2)
    }
    pub fn get_type_kit(&mut self, self_: u32) -> u32 {
        self.get_const(self_, 4)
    }
    pub fn get_type_base(&mut self, self_: u32) -> u32 {
        self.get_const(self_, 6)
    }
    pub fn get_type_sizeof(&mut self, self_: u32) -> u16 {
        self.get_short(self_, 8)
    }
    pub fn get_type_init(&mut self, self_: u32) -> u16 {
        self.get_short(self_, 10)
    }

    // sys::Slot
    pub fn get_slot_name(&mut self, self_: u32) -> u32 {
        self.get_const(self_, 2)
    }
    pub fn get_slot_type(&mut self, self_: u32) -> u32 {
        self.get_const(self_, 4)
    }
    pub fn get_slot_handle(&mut self, self_: u32) -> u16 {
        self.get_short(self_, 6)
    }
}

/// `printf` to the VM's stdout: `vprintf!(vm, "x = {}\n", x)`.
#[macro_export]
macro_rules! vprintf {
    ($vm:expr, $($arg:tt)*) => {{
        use std::io::Write as _;
        let _ = write!($vm.out, $($arg)*);
    }};
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kits::sys::sys_sys_std::sys_sys_rand;

    #[test]
    fn a_restarted_vm_keeps_the_native_state() {
        let mut old = SedonaVm::new(&[0; 64], NativeTable::new(), Box::new(std::io::sink()));
        assert_eq!(sys_sys_rand(&mut old, 0), 1804289383);
        let mut vm = SedonaVm::new(&[0; 64], NativeTable::new(), Box::new(std::io::sink()));
        vm.inherit_native_state(old);
        // glibc's rand() goes on where it was
        assert_eq!(sys_sys_rand(&mut vm, 0), 846930886);
    }
}
