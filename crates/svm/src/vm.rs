//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   4 Mar 07  Brian Frank  Creation
//
// Port of src/native/vm/vm.c
//

// the opcode constants keep their scode.h names
#![allow(non_upper_case_globals)]

use crate::errorcodes::*;
use crate::memory::{block2addr, REF_SIZE, SCODE_BLOCK_SIZE};
use crate::scode::*;
use crate::sedona::*;
use crate::x87;

//////////////////////////////////////////////////////////////////////////
// VM Entry
//////////////////////////////////////////////////////////////////////////

impl SedonaVm {
    /// Initialize the Sedona VM and run the main method.
    pub fn vm_run(&mut self) -> i32 {
        // init VM and do error checking
        let result = self.vm_init();
        if result != 0 {
            return result;
        }

        // run main method
        self.vm_entry(16) // see ImageGen.java header()
    }

    /// Resume the Sedona VM (vm must already be initialized).
    pub fn vm_resume(&mut self) -> i32 {
        // run resume method
        self.vm_entry(24) // see ImageGen.java header()
    }

    /// Enter an initialized Sedona VM by running the method's
    /// block index at the specified offset from the base of
    /// code address.
    fn vm_entry(&mut self, method_offset: u32) -> i32 {
        // a new run after a fatal error (port addition, see `fatal_error`)
        self.fatal_error = None;

        // init stack pointer
        self.sp = 0;
        self.stack[0] = 0xffffffff;

        // lookup main block index
        let main_bix = self.mem.load_u16(self.mem.code_base() + method_offset);

        // call main with list of Str[] args
        let args = [self.args, self.args_len as u32];
        self.vm_call(main_bix, &args)
    }

    //////////////////////////////////////////////////////////////////////
    // Init
    //////////////////////////////////////////////////////////////////////

    /// Initialize the VM
    fn vm_init(&mut self) -> i32 {
        let cb = self.mem.code_base();

        // the C code reads the header whatever the size of the image; an
        // image too short to have one cannot have the magic either
        if self.mem.code_size() < 16 {
            return ERR_BAD_IMAGE_MAGIC;
        }

        // check magic (which also checks endian)
        if self.mem.load_u32(cb) != vmMagic {
            return ERR_BAD_IMAGE_MAGIC;
        }

        // check version
        if self.mem.load_u8(cb + 4) != vmMajorVer || self.mem.load_u8(cb + 5) != vmMinorVer {
            return ERR_BAD_IMAGE_VERSION;
        }

        // check sedona block size
        if self.mem.load_u8(cb + 6) != SCODE_BLOCK_SIZE {
            return ERR_BAD_IMAGE_BLOCK_SIZE;
        }

        // check sedona ref/pointer size
        if self.mem.load_u8(cb + 7) != REF_SIZE {
            return ERR_BAD_IMAGE_REF_SIZE;
        }

        // check code size
        if self.mem.load_u32(cb + 8) != self.mem.code_size() {
            return ERR_BAD_IMAGE_CODE_SIZE;
        }

        // Avoid memory leak on restart
        if self.data_base_addr != 0 {
            self.mem.free(self.data_base_addr);
        }

        // initialize static data section
        let size = self.mem.load_u32(cb + 12);
        self.data_base_addr = self.mem.malloc(size);
        if self.data_base_addr == 0 {
            return ERR_MALLOC_STATIC_DATA;
        }

        // reset assert counters
        self.assert_successes = 0;
        self.assert_failures = 0;

        // success
        0
    }

    /// Initialize the pointers of an inline object array.  All object arrays
    /// are arrays of references to keep array pointer arthimetic simple.  So
    /// when an array is initialized using "{...}", we use the ArrayInit opcode
    /// to setup all the pointers correctly.  Memory is laid out as such where
    /// n is length:
    ///
    ///   ref0 = &obj0
    ///   ref1 = &obj0
    ///   ...
    ///   refn = &objn
    ///   obj0
    ///   obj1
    ///   ...
    ///   objn
    fn init_array(&mut self, base: u32, length: i32, size: i32) {
        let objs = base.wrapping_add((length as u32).wrapping_mul(REF_SIZE as u32));
        for i in 0..length.max(0) as u32 {
            let obj = objs.wrapping_add((size as u32).wrapping_mul(i));
            self.mem.store_u32(base.wrapping_add(i.wrapping_mul(REF_SIZE as u32)), obj);
            if self.mem.fault.is_some() {
                break;
            }
        }
    }

    //////////////////////////////////////////////////////////////////////
    // Debug
    //////////////////////////////////////////////////////////////////////

    pub fn qname_type(&mut self, block: u16) -> Vec<u8> {
        let cb = self.mem.code_base();
        let pair = block2addr(cb, block);
        let kit = self.mem.load_u16(pair);
        let typ = self.mem.load_u16(pair.wrapping_add(2));
        let mut buf = self.mem.cstr_vec(block2addr(cb, kit));
        buf.extend_from_slice(b"::");
        buf.extend_from_slice(self.mem.cstr(block2addr(cb, typ)));
        buf
    }

    pub fn qname_slot(&mut self, block: u16) -> Vec<u8> {
        let cb = self.mem.code_base();
        let pair = block2addr(cb, block);
        let typ = self.mem.load_u16(pair);
        let slot = self.mem.load_u16(pair.wrapping_add(2));
        let mut buf = self.qname_type(typ);
        buf.push(b'.');
        buf.extend_from_slice(self.mem.cstr(block2addr(cb, slot)));
        buf
    }

    pub fn cur_method(&mut self, fp: usize) -> Vec<u8> {
        // method address is stored +2 from frame pointer in stack
        let mut p = self.stack[(fp + 2) & STACK_MASK];

        // code start is +2 from method address, then skip any nops
        p = p.wrapping_add(2);
        while self.mem.is_valid(p, 1) && self.mem.load_u8(p) == Nop {
            p = p.wrapping_add(1);
        }

        // if the first opcode is MetaSlot that is our current
        // method qname otherwise we don't have debug compiled in
        if !self.mem.is_valid(p, 3) || self.mem.load_u8(p) != MetaSlot {
            return b"unknown".to_vec();
        }
        let block = self.mem.load_u16(p + 1);
        self.qname_slot(block)
    }

    fn dump_call_stack(&mut self, mut fp: usize) {
        // a corrupt chain cannot be longer than the stack itself
        let mut limit = STACK_ALLOC_CELLS;
        while fp != 0 && limit > 0 {
            let name = self.cur_method(fp);
            self.print(b"    ");
            self.print(&name);
            self.print(b"\n");
            fp = self.stack[(fp + 1) & STACK_MASK] as usize;
            limit -= 1;
        }
    }

    fn dump_error(&mut self, opcode: u8, fp: usize) {
        let method = self.cur_method(fp);
        self.print(b"  method: ");
        self.print(&method);
        vprintf!(self, "\n  opcode: {}\n", opcode_to_name(opcode as i32));
        self.print(b"  stack:\n");
        self.dump_call_stack(fp);
    }

    /// `dump_error` for the recoverable errors (null pointer, stack
    /// overflow), which return a code instead of ending the run.  The debug
    /// helpers read memory themselves and could latch a fault on corrupt
    /// debug metadata; that must not be reported later as an invalid access
    /// by the next instruction or vmCall, so the latch is put back to what
    /// it was before the dump.
    fn dump_error_keep_fault(&mut self, opcode: u8, fp: usize) {
        let pending = self.mem.fault;
        self.dump_error(opcode, fp);
        self.mem.fault = pending;
    }

    fn handle_null_pointer(&mut self, opcode: u8, fp: usize) -> i32 {
        self.print(b"ERROR: Null pointer exception\n");
        self.dump_error_keep_fault(opcode, fp);
        ERR_NULL_POINTER
    }

    fn handle_stack_overflow(&mut self, opcode: u8, fp: usize) -> i32 {
        self.print(b"ERROR: Stack overflow exception\n");
        self.dump_error_keep_fault(opcode, fp);
        ERR_STACK_OVERFLOW
    }

    /// Not in the original, where this is a SIGSEGV: `opcode` is the
    /// instruction which made (or whose native made) the invalid access.
    fn handle_invalid_memory_access(&mut self, addr: u32, opcode: u8, fp: usize) -> i32 {
        // the debug helpers read memory themselves; don't let them latch
        self.mem.fault = None;
        vprintf!(self, "ERROR: Invalid memory access at 0x{:08x}\n", addr);
        self.dump_error(opcode, fp);
        self.mem.fault = None;
        self.fatal_error = Some(ERR_INVALID_MEMORY_ACCESS);
        ERR_INVALID_MEMORY_ACCESS
    }

    /// Not in the original, where this is a SIGFPE.
    fn handle_divide_by_zero(&mut self, opcode: u8, fp: usize) -> i32 {
        self.print(b"ERROR: Divide by zero exception\n");
        self.dump_error(opcode, fp);
        self.mem.fault = None;
        self.fatal_error = Some(ERR_DIVIDE_BY_ZERO);
        ERR_DIVIDE_BY_ZERO
    }

    /// What CallNative does when `isNativeIdValid(kitId, methodId)` fails.
    fn missing_native(&mut self, kit_id: u8, method_id: u8) -> i32 {
        vprintf!(self, "ERROR: missing  native method {}::{}\n", kit_id, method_id);
        ERR_MISSING_NATIVE
    }

    //////////////////////////////////////////////////////////////////////
    // Loop
    //////////////////////////////////////////////////////////////////////

    /// This is the main loop of the VM.
    ///
    /// Structure of a frame as stored on the stack:
    ///
    ///   stack temp 2  <- sp
    ///   stack temp 1
    ///   stack temp 0
    ///   local n       <- sp here on start of call
    ///   local 1
    ///   local 0       <- lp
    ///   method addr
    ///   prev fp
    ///   return cp     <- fp
    ///   param n
    ///   param 1
    ///   param 0       <- pp
    ///
    /// Return error code in errorcodes.h on exception, otherwise return
    /// the result of the method being called (it must return an int).
    ///
    /// Port notes.  `sp`, `fp`, `pp` and `lp` are indices into `self.stack`
    /// instead of pointers (kept as `isize` and masked on use, so scode
    /// with an unbalanced stack cannot index out of bounds); a saved `prev
    /// fp` is such an index, a saved `return cp` or `method addr` is a code
    /// address.  Since SCODE_DEBUG is defined for every hosted platform in
    /// sedona.h the null pointer, stack overflow and missing native checks
    /// are always compiled in.
    pub fn vm_call(&mut self, method: u16, args: &[Cell]) -> i32 {
        let argc = args.len();

        // Port addition.  The C process is dead by now if a nested vmCall
        // already faulted, or if the native calling back into the VM made
        // an invalid access itself (Type.malloc of a null Type); leave the
        // latch set so that the caller's interpreter reports the fault at
        // its CallNative, and run no Sedona code.
        if let Some(code) = self.fatal_error {
            return code;
        }
        if self.mem.fault.is_some() {
            return ERR_INVALID_MEMORY_ACCESS;
        }

        // stack access
        macro_rules! s {
            ($i:expr) => {
                self.stack[(($i) as usize) & STACK_MASK]
            };
        }
        macro_rules! ival {
            ($i:expr) => {
                (s!($i) as i32)
            };
        }
        macro_rules! fval {
            ($i:expr) => {
                f32::from_bits(s!($i))
            };
        }
        // *(int64_t*)(sp+i): low word in the lower cell
        macro_rules! wide {
            ($i:expr) => {{
                let i = $i;
                (s!(i) as u64 | ((s!(i + 1) as u64) << 32)) as i64
            }};
        }
        macro_rules! set_wide {
            ($i:expr, $v:expr) => {{
                let v = ($v) as u64;
                let i = $i;
                s!(i) = v as u32;
                s!(i + 1) = (v >> 32) as u32;
            }};
        }
        macro_rules! dval {
            ($i:expr) => {
                f64::from_bits(wide!($i) as u64)
            };
        }
        macro_rules! set_dval {
            ($i:expr, $v:expr) => {
                set_wide!($i, f64::to_bits($v))
            };
        }

        // init pointers
        let mut sp: isize = self.sp as isize; // stack pointer
        let cb: u32 = self.mem.code_base(); // code base
        let mut cp: u32 = block2addr(cb, method); // code pointer
        let mut num_params: isize = self.mem.load_u8(cp) as isize; // number of parameter words
        let mut num_locals: isize = self.mem.load_u8(cp.wrapping_add(1)) as isize; // number of local words
        let max_stack: isize = self.stack_max_cells as isize; // top of stack area
        let db: u32 = self.data_base_addr; // static data base

        // check that method has matching parameters
        // and push arguments onto the stack
        if num_params != argc as isize {
            self.mem.fault = None;
            return ERR_INVALID_METHOD_PARAMS;
        }
        for arg in args {
            sp += 1;
            s!(sp) = *arg;
        }

        // setup for first call to method
        sp += 1;
        s!(sp) = 0; // push return cp of zero
        sp += 1;
        s!(sp) = 0; // push prev fp of zero
        sp += 1;
        s!(sp) = cp; // push method address
        let mut fp: isize = sp - 2; // init framepointer
        let mut pp: isize = fp - num_params; // update param 0 pointer
        let mut lp: isize = fp + 3; // update local 0 pointer
        sp += num_locals; // make room for locals on stack
        cp = cp.wrapping_add(2); // advance to first opcode

        // code access: *(cp+n), *(uint16_t*)(cp+n), ...
        macro_rules! c1 {
            ($n:expr) => {
                self.mem.load_u8(cp.wrapping_add($n))
            };
        }
        macro_rules! c2 {
            ($n:expr) => {
                self.mem.load_u16(cp.wrapping_add($n))
            };
        }
        macro_rules! c4 {
            ($n:expr) => {
                self.mem.load_u32(cp.wrapping_add($n))
            };
        }
        // field offset operand of the xxxFieldU1/U2/U4 opcodes, and the
        // instruction width that goes with it
        macro_rules! off {
            (U1) => {
                (c1!(1) as u32, 2u32)
            };
            (U2) => {
                (c2!(1) as u32, 3u32)
            };
            (U4) => {
                (c4!(1), 5u32)
            };
        }
        // base + index*scale
        macro_rules! elem {
            ($base:expr, $index:expr, $scale:expr) => {
                ($base).wrapping_add((($index) as u32).wrapping_mul($scale))
            };
        }
        macro_rules! next {
            ($n:expr) => {
                cp = cp.wrapping_add($n)
            };
        }
        macro_rules! jump_near {
            () => {
                cp = cp.wrapping_add(c1!(1) as i8 as i32 as u32)
            };
        }
        macro_rules! jump_far {
            () => {
                cp = cp.wrapping_add(c2!(1) as i16 as i32 as u32)
            };
        }
        // --sp; sp->ival = sp->ival OP (sp+1)->ival; ++cp;
        macro_rules! int_cmp {
            ($op:tt) => {{
                sp -= 1;
                s!(sp) = (ival!(sp) $op ival!(sp + 1)) as u32;
                next!(1);
            }};
        }
        macro_rules! int_math {
            (|$a:ident, $b:ident| $e:expr) => {{
                sp -= 1;
                let $a = ival!(sp);
                let $b = ival!(sp + 1);
                s!(sp) = ($e) as u32;
                next!(1);
            }};
        }
        macro_rules! long_cmp {
            ($op:tt) => {{
                sp -= 3;
                s!(sp) = (wide!(sp) $op wide!(sp + 2)) as u32;
                next!(1);
            }};
        }
        macro_rules! long_math {
            (|$a:ident, $b:ident| $e:expr) => {{
                sp -= 2;
                let $a = wide!(sp - 1);
                let $b = wide!(sp + 1);
                set_wide!(sp - 1, $e);
                next!(1);
            }};
        }
        macro_rules! float_cmp {
            ($op:tt) => {{
                sp -= 1;
                s!(sp) = (fval!(sp) $op fval!(sp + 1)) as u32;
                next!(1);
            }};
        }
        // x87 semantics, see x87.rs
        macro_rules! float_math {
            ($op:expr) => {{
                sp -= 1;
                s!(sp) = x87::f32_arith($op, fval!(sp), fval!(sp + 1)).to_bits();
                next!(1);
            }};
        }
        macro_rules! double_cmp {
            ($op:tt) => {{
                sp -= 3;
                s!(sp) = (dval!(sp) $op dval!(sp + 2)) as u32;
                next!(1);
            }};
        }
        // x87 semantics (double rounding), see x87.rs
        macro_rules! double_math {
            ($op:expr) => {{
                sp -= 2;
                set_dval!(sp - 1, x87::f64_arith($op, dval!(sp - 1), dval!(sp + 1)));
                next!(1);
            }};
        }
        macro_rules! jump_int {
            ($op:tt, near) => {{
                if ival!(sp - 1) $op ival!(sp) {
                    jump_near!();
                } else {
                    next!(2);
                }
                sp -= 2;
            }};
            ($op:tt, far) => {{
                if ival!(sp - 1) $op ival!(sp) {
                    jump_far!();
                } else {
                    next!(3);
                }
                sp -= 2;
            }};
        }
        // common part of Call, CallVirtual: the return cp is already pushed
        macro_rules! call {
            ($addr:expr) => {{
                let addr: u32 = $addr;
                sp += 1;
                s!(sp) = fp as u32; // push old frame pointer
                sp += 1;
                s!(sp) = addr; // push new method pointer
                fp = sp - 2; // update new frame pointer
                num_params = self.mem.load_u8(addr) as isize; // update new num params
                num_locals = self.mem.load_u8(addr.wrapping_add(1)) as isize; // update new num locals
                pp = fp - num_params; // update param 0 pointer
                lp = fp + 3; // update local 0 pointer
                sp += num_locals; // make space for locals
                cp = addr.wrapping_add(2); // advance code pointer to first opcode
            }};
        }
        // common part of the returns: pop the frame of the caller
        macro_rules! unwind {
            () => {{
                fp = s!(fp + 1) as isize; // pop old frame pointer
                let addr = s!(fp + 2); // pop old method pointer
                num_params = self.mem.load_u8(addr) as isize; // update old num params
                num_locals = self.mem.load_u8(addr.wrapping_add(1)) as isize; // update old num locals
                pp = fp - num_params; // update param 0 pointer
                lp = fp + 3; // update local 0 pointer
            }};
        }

        let mut op: u8 = Nop;

        // loop forever
        loop {
            // an invalid memory access by the previous instruction is the
            // port's equivalent of a segmentation fault
            if let Some(addr) = self.mem.fault {
                return self.handle_invalid_memory_access(addr, op, fp as usize);
            }

            op = self.mem.load_u8(cp);

            // check for null pointer
            let offset = if (op as usize) < NumOpcodes { OpcodePointerOffsets[op as usize] } else { -1 };
            if offset >= 0 && s!(sp - offset as isize) == 0 {
                return self.handle_null_pointer(op, fp as usize);
            }

            // check for stack overflow
            if sp >= max_stack {
                return self.handle_stack_overflow(op, fp as usize);
            }

            // process next opcode
            match op {
                ////////////////////////////////////////////////////////////////////
                // literals
                ////////////////////////////////////////////////////////////////////
                Nop => next!(1),
                LoadIM1 => { sp += 1; s!(sp) = -1i32 as u32; next!(1); }
                LoadNull | LoadI0 => { sp += 1; s!(sp) = 0; next!(1); }
                LoadI1 => { sp += 1; s!(sp) = 1; next!(1); }
                LoadNullBool | LoadI2 => { sp += 1; s!(sp) = 2; next!(1); }
                LoadI3 => { sp += 1; s!(sp) = 3; next!(1); }
                LoadI4 => { sp += 1; s!(sp) = 4; next!(1); }
                LoadI5 => { sp += 1; s!(sp) = 5; next!(1); }
                LoadIntU1 => { sp += 1; s!(sp) = c1!(1) as u32; next!(2); }
                LoadIntU2 => { sp += 1; s!(sp) = c2!(1) as u32; next!(3); }
                LoadL0 => { sp += 1; set_wide!(sp, 0i64); sp += 1; next!(1); }
                LoadL1 => { sp += 1; set_wide!(sp, 1i64); sp += 1; next!(1); }
                LoadF0 => { sp += 1; s!(sp) = 0.0f32.to_bits(); next!(1); }
                LoadF1 => { sp += 1; s!(sp) = 1.0f32.to_bits(); next!(1); }
                LoadNullFloat => { sp += 1; s!(sp) = NULLFLOAT; next!(1); }
                LoadNullDouble => { sp += 1; set_wide!(sp, NULLDOUBLE); sp += 1; next!(1); }
                LoadD0 => { sp += 1; set_dval!(sp, 0.0f64); sp += 1; next!(1); }
                LoadD1 => { sp += 1; set_dval!(sp, 1.0f64); sp += 1; next!(1); }
                LoadInt | LoadFloat => {
                    let u2 = c2!(1);
                    sp += 1;
                    s!(sp) = self.mem.load_u32(block2addr(cb, u2));
                    next!(3);
                }
                LoadLong | LoadDouble => {
                    let u2 = c2!(1);
                    sp += 2;
                    set_wide!(sp - 1, self.mem.load_u64(block2addr(cb, u2)));
                    next!(3);
                }
                LoadStr | LoadBuf | LoadType | LoadSlot => {
                    let u2 = c2!(1);
                    sp += 1;
                    s!(sp) = block2addr(cb, u2);
                    next!(3);
                }

                ////////////////////////////////////////////////////////////////////
                // params
                ////////////////////////////////////////////////////////////////////

                // parm load
                LoadParam0 => { sp += 1; s!(sp) = s!(pp); next!(1); }
                LoadParam1 => { sp += 1; s!(sp) = s!(pp + 1); next!(1); }
                LoadParam2 => { sp += 1; s!(sp) = s!(pp + 2); next!(1); }
                LoadParam3 => { sp += 1; s!(sp) = s!(pp + 3); next!(1); }
                LoadParam => { sp += 1; s!(sp) = s!(pp + c1!(1) as isize); next!(2); }
                LoadParamWide => { sp += 1; set_wide!(sp, wide!(pp + c1!(1) as isize)); sp += 1; next!(2); }

                // param store
                StoreParam => { s!(pp + c1!(1) as isize) = s!(sp); sp -= 1; next!(2); }
                StoreParamWide => { set_wide!(pp + c1!(1) as isize, wide!(sp - 1)); sp -= 2; next!(2); }

                ////////////////////////////////////////////////////////////////////
                // locals
                ////////////////////////////////////////////////////////////////////

                // load local
                LoadLocal0 => { sp += 1; s!(sp) = s!(lp); next!(1); }
                LoadLocal1 => { sp += 1; s!(sp) = s!(lp + 1); next!(1); }
                LoadLocal2 => { sp += 1; s!(sp) = s!(lp + 2); next!(1); }
                LoadLocal3 => { sp += 1; s!(sp) = s!(lp + 3); next!(1); }
                LoadLocal4 => { sp += 1; s!(sp) = s!(lp + 4); next!(1); }
                LoadLocal5 => { sp += 1; s!(sp) = s!(lp + 5); next!(1); }
                LoadLocal6 => { sp += 1; s!(sp) = s!(lp + 6); next!(1); }
                LoadLocal7 => { sp += 1; s!(sp) = s!(lp + 7); next!(1); }
                LoadLocal => { sp += 1; s!(sp) = s!(lp + c1!(1) as isize); next!(2); }
                LoadLocalWide => { sp += 1; set_wide!(sp, wide!(lp + c1!(1) as isize)); sp += 1; next!(2); }

                // store local
                StoreLocal0 => { s!(lp) = s!(sp); sp -= 1; next!(1); }
                StoreLocal1 => { s!(lp + 1) = s!(sp); sp -= 1; next!(1); }
                StoreLocal2 => { s!(lp + 2) = s!(sp); sp -= 1; next!(1); }
                StoreLocal3 => { s!(lp + 3) = s!(sp); sp -= 1; next!(1); }
                StoreLocal4 => { s!(lp + 4) = s!(sp); sp -= 1; next!(1); }
                StoreLocal5 => { s!(lp + 5) = s!(sp); sp -= 1; next!(1); }
                StoreLocal6 => { s!(lp + 6) = s!(sp); sp -= 1; next!(1); }
                StoreLocal7 => { s!(lp + 7) = s!(sp); sp -= 1; next!(1); }
                StoreLocal => { s!(lp + c1!(1) as isize) = s!(sp); sp -= 1; next!(2); }
                StoreLocalWide => { set_wide!(lp + c1!(1) as isize, wide!(sp - 1)); sp -= 2; next!(2); }

                ////////////////////////////////////////////////////////////////////
                // int
                ////////////////////////////////////////////////////////////////////

                // int compare
                IntEq => int_cmp!(==),
                IntNotEq => int_cmp!(!=),
                IntGt => int_cmp!(>),
                IntGtEq => int_cmp!(>=),
                IntLt => int_cmp!(<),
                IntLtEq => int_cmp!(<=),

                // int math (32-bit two's complement: wraps like the x86
                // instructions the C compiles to; shl/sar use the low 5 bits
                // of the count; idiv traps on /0 and INT_MIN/-1)
                IntMul => int_math!(|a, b| a.wrapping_mul(b)),
                IntDiv => {
                    let b = ival!(sp);
                    if b == 0 || (b == -1 && ival!(sp - 1) == i32::MIN) {
                        return self.handle_divide_by_zero(op, fp as usize);
                    }
                    int_math!(|a, b| a / b)
                }
                IntMod => {
                    let b = ival!(sp);
                    if b == 0 || (b == -1 && ival!(sp - 1) == i32::MIN) {
                        return self.handle_divide_by_zero(op, fp as usize);
                    }
                    int_math!(|a, b| a % b)
                }
                IntAdd => int_math!(|a, b| a.wrapping_add(b)),
                IntSub => int_math!(|a, b| a.wrapping_sub(b)),
                IntOr => int_math!(|a, b| a | b),
                IntXor => int_math!(|a, b| a ^ b),
                IntAnd => int_math!(|a, b| a & b),
                IntNot => { s!(sp) = !s!(sp); next!(1); }
                IntNeg => { s!(sp) = ival!(sp).wrapping_neg() as u32; next!(1); }
                IntShiftL => int_math!(|a, b| a.wrapping_shl(b as u32)),
                IntShiftR => int_math!(|a, b| a.wrapping_shr(b as u32)),
                IntInc => { s!(sp) = s!(sp).wrapping_add(1); next!(1); }
                IntDec => { s!(sp) = s!(sp).wrapping_sub(1); next!(1); }

                ////////////////////////////////////////////////////////////////////
                // long
                ////////////////////////////////////////////////////////////////////

                // long compare
                LongEq => long_cmp!(==),
                LongNotEq => long_cmp!(!=),
                LongGt => long_cmp!(>),
                LongGtEq => long_cmp!(>=),
                LongLt => long_cmp!(<),
                LongLtEq => long_cmp!(<=),

                // long math (on the 32-bit target / and % are the libgcc
                // routines __divdi3 and __moddi3, which wrap for
                // LLONG_MIN/-1 and trap only for a zero divisor; the shifts
                // use the low 6 bits of the count)
                LongMul => long_math!(|a, b| a.wrapping_mul(b)),
                LongDiv => {
                    if wide!(sp - 1) == 0 {
                        return self.handle_divide_by_zero(op, fp as usize);
                    }
                    long_math!(|a, b| a.wrapping_div(b))
                }
                LongMod => {
                    if wide!(sp - 1) == 0 {
                        return self.handle_divide_by_zero(op, fp as usize);
                    }
                    long_math!(|a, b| a.wrapping_rem(b))
                }
                LongAdd => long_math!(|a, b| a.wrapping_add(b)),
                LongSub => long_math!(|a, b| a.wrapping_sub(b)),
                LongOr => long_math!(|a, b| a | b),
                LongXor => long_math!(|a, b| a ^ b),
                LongAnd => long_math!(|a, b| a & b),
                LongNot => { set_wide!(sp - 1, !wide!(sp - 1)); next!(1); }
                LongNeg => { set_wide!(sp - 1, wide!(sp - 1).wrapping_neg()); next!(1); }
                LongShiftL => { sp -= 1; set_wide!(sp - 1, wide!(sp - 1).wrapping_shl(s!(sp + 1))); next!(1); }
                LongShiftR => { sp -= 1; set_wide!(sp - 1, wide!(sp - 1).wrapping_shr(s!(sp + 1))); next!(1); }

                ////////////////////////////////////////////////////////////////////
                // float
                ////////////////////////////////////////////////////////////////////
                FloatEq => {
                    sp -= 1;
                    if fval!(sp).is_nan() && fval!(sp + 1).is_nan() {
                        // special case for Sedona
                        s!(sp) = 1;
                    } else {
                        // regular float comparison
                        s!(sp) = (fval!(sp) == fval!(sp + 1)) as u32;
                    }
                    next!(1);
                }
                FloatNotEq => {
                    sp -= 1;
                    if fval!(sp).is_nan() && fval!(sp + 1).is_nan() {
                        // special case for Sedona
                        s!(sp) = 0;
                    } else {
                        // regular float comparison
                        s!(sp) = (fval!(sp) != fval!(sp + 1)) as u32;
                    }
                    next!(1);
                }
                FloatGt => float_cmp!(>),
                FloatGtEq => float_cmp!(>=),
                FloatLt => float_cmp!(<),
                FloatLtEq => float_cmp!(<=),

                // float math
                FloatMul => float_math!(x87::Op::Mul),
                FloatDiv => float_math!(x87::Op::Div),
                FloatAdd => float_math!(x87::Op::Add),
                FloatSub => float_math!(x87::Op::Sub),
                FloatNeg => { s!(sp) = x87::f32_neg(fval!(sp)).to_bits(); next!(1); }

                ////////////////////////////////////////////////////////////////////
                // double
                ////////////////////////////////////////////////////////////////////
                DoubleEq => {
                    sp -= 3;
                    if dval!(sp).is_nan() && dval!(sp + 2).is_nan() {
                        // special case for Sedona
                        s!(sp) = 1;
                    } else {
                        // regular double comparison
                        s!(sp) = (dval!(sp) == dval!(sp + 2)) as u32;
                    }
                    next!(1);
                }
                DoubleNotEq => {
                    sp -= 3;
                    if dval!(sp).is_nan() && dval!(sp + 2).is_nan() {
                        // special case for Sedona
                        s!(sp) = 0;
                    } else {
                        // regular double comparison
                        s!(sp) = (dval!(sp) != dval!(sp + 2)) as u32;
                    }
                    next!(1);
                }
                DoubleGt => double_cmp!(>),
                DoubleGtEq => double_cmp!(>=),
                DoubleLt => double_cmp!(<),
                DoubleLtEq => double_cmp!(<=),

                // double math
                DoubleMul => double_math!(x87::Op::Mul),
                DoubleDiv => double_math!(x87::Op::Div),
                DoubleAdd => double_math!(x87::Op::Add),
                DoubleSub => double_math!(x87::Op::Sub),
                DoubleNeg => { set_dval!(sp - 1, x87::f64_neg(dval!(sp - 1))); next!(1); }

                ////////////////////////////////////////////////////////////////////
                // obj
                ////////////////////////////////////////////////////////////////////

                // obj compare
                ObjEq => { sp -= 1; s!(sp) = (s!(sp) == s!(sp + 1)) as u32; next!(1); }
                ObjNotEq => { sp -= 1; s!(sp) = (s!(sp) != s!(sp + 1)) as u32; next!(1); }

                ////////////////////////////////////////////////////////////////////
                // general purpose
                ////////////////////////////////////////////////////////////////////
                EqZero => { s!(sp) = (s!(sp) == 0) as u32; next!(1); }
                NotEqZero => { s!(sp) = (s!(sp) != 0) as u32; next!(1); }

                ////////////////////////////////////////////////////////////////////
                // casting
                ////////////////////////////////////////////////////////////////////
                LongToInt => { sp -= 1; s!(sp) = wide!(sp) as i32 as u32; next!(1); }
                FloatToInt => { s!(sp) = f2i(fval!(sp) as f64) as u32; next!(1); }
                DoubleToInt => { sp -= 1; s!(sp) = f2i(dval!(sp)) as u32; next!(1); }

                IntToLong => { set_wide!(sp, ival!(sp) as i64); sp += 1; next!(1); }
                FloatToLong => { set_wide!(sp, f2l(fval!(sp) as f64)); sp += 1; next!(1); }
                DoubleToLong => { set_wide!(sp - 1, f2l(dval!(sp - 1))); next!(1); }

                IntToFloat => { s!(sp) = (ival!(sp) as f32).to_bits(); next!(1); }
                LongToFloat => { sp -= 1; s!(sp) = (wide!(sp) as f32).to_bits(); next!(1); }
                DoubleToFloat => { sp -= 1; s!(sp) = (dval!(sp) as f32).to_bits(); next!(1); }

                IntToDouble => { set_dval!(sp, ival!(sp) as f64); sp += 1; next!(1); }
                LongToDouble => { set_dval!(sp - 1, wide!(sp - 1) as f64); next!(1); }
                FloatToDouble => { set_dval!(sp, fval!(sp) as f64); sp += 1; next!(1); }

                ////////////////////////////////////////////////////////////////////
                // stack manipulation
                ////////////////////////////////////////////////////////////////////
                Dup => { sp += 1; s!(sp) = s!(sp - 1); next!(1); }
                Dup2 => { sp += 2; s!(sp) = s!(sp - 2); s!(sp - 1) = s!(sp - 3); next!(1); }
                DupDown2 => {
                    sp += 1;
                    s!(sp) = s!(sp - 1);
                    s!(sp - 1) = s!(sp - 2);
                    s!(sp - 2) = s!(sp);
                    next!(1);
                }
                DupDown3 => {
                    sp += 1;
                    s!(sp) = s!(sp - 1);
                    s!(sp - 1) = s!(sp - 2);
                    s!(sp - 2) = s!(sp - 3);
                    s!(sp - 3) = s!(sp);
                    next!(1);
                }
                Dup2Down2 => {
                    sp += 2;
                    s!(sp) = s!(sp - 2);
                    s!(sp - 1) = s!(sp - 3);
                    s!(sp - 2) = s!(sp - 4);
                    s!(sp - 3) = s!(sp);
                    s!(sp - 4) = s!(sp - 1);
                    next!(1);
                }
                Dup2Down3 => {
                    sp += 2;
                    s!(sp) = s!(sp - 2);
                    s!(sp - 1) = s!(sp - 3);
                    s!(sp - 2) = s!(sp - 4);
                    s!(sp - 3) = s!(sp - 5);
                    s!(sp - 4) = s!(sp);
                    s!(sp - 5) = s!(sp - 1);
                    next!(1);
                }

                Pop => { sp -= 1; next!(1); }
                Pop2 => { sp -= 2; next!(1); }
                Pop3 => { sp -= 3; next!(1); }

                ////////////////////////////////////////////////////////////////////
                // near jumps
                ////////////////////////////////////////////////////////////////////
                Jump => jump_near!(),

                JumpZero => {
                    if s!(sp) == 0 { jump_near!(); } else { next!(2); }
                    sp -= 1;
                }

                JumpNonZero => {
                    if s!(sp) != 0 { jump_near!(); } else { next!(2); }
                    sp -= 1;
                }

                Foreach => {
                    s!(sp) = s!(sp).wrapping_add(1);
                    if ival!(sp) >= ival!(sp - 1) {
                        jump_near!();
                    } else {
                        // push array, counter onto stack; the compiler
                        // emits the LoadxxxArray instruction for array type
                        sp += 1;
                        s!(sp) = s!(sp - 3);
                        sp += 1;
                        s!(sp) = s!(sp - 2);
                        next!(2);
                    }
                }

                ////////////////////////////////////////////////////////////////////
                // far jumps
                ////////////////////////////////////////////////////////////////////
                JumpFar => jump_far!(),

                JumpFarZero => {
                    if s!(sp) == 0 { jump_far!(); } else { next!(3); }
                    sp -= 1;
                }

                JumpFarNonZero => {
                    if s!(sp) != 0 { jump_far!(); } else { next!(3); }
                    sp -= 1;
                }

                ForeachFar => {
                    s!(sp) = s!(sp).wrapping_add(1);
                    if ival!(sp) >= ival!(sp - 1) {
                        jump_far!();
                    } else {
                        // push array, counter onto stack; the compiler
                        // emits the LoadxxxArray instruction for array type
                        sp += 1;
                        s!(sp) = s!(sp - 3);
                        sp += 1;
                        s!(sp) = s!(sp - 2);
                        next!(3);
                    }
                }

                ////////////////////////////////////////////////////////////////////
                // int compare near jumps
                ////////////////////////////////////////////////////////////////////
                JumpIntEq => jump_int!(==, near),
                JumpIntNotEq => jump_int!(!=, near),
                JumpIntGt => jump_int!(>, near),
                JumpIntGtEq => jump_int!(>=, near),
                JumpIntLt => jump_int!(<, near),
                JumpIntLtEq => jump_int!(<=, near),

                ////////////////////////////////////////////////////////////////////
                // int compare far jumps
                ////////////////////////////////////////////////////////////////////
                JumpFarIntEq => jump_int!(==, far),
                JumpFarIntNotEq => jump_int!(!=, far),
                JumpFarIntGt => jump_int!(>, far),
                JumpFarIntGtEq => jump_int!(>=, far),
                JumpFarIntLt => jump_int!(<, far),
                JumpFarIntLtEq => jump_int!(<=, far),

                ////////////////////////////////////////////////////////////////////
                // storage
                ////////////////////////////////////////////////////////////////////
                LoadDataAddr => { sp += 1; s!(sp) = db; next!(1); }

                // load 8-bit fields
                Load8BitFieldU1 => { let (o, n) = off!(U1); s!(sp) = self.mem.load_u8(s!(sp).wrapping_add(o)) as u32; next!(n); }
                Load8BitFieldU2 => { let (o, n) = off!(U2); s!(sp) = self.mem.load_u8(s!(sp).wrapping_add(o)) as u32; next!(n); }
                Load8BitFieldU4 => { let (o, n) = off!(U4); s!(sp) = self.mem.load_u8(s!(sp).wrapping_add(o)) as u32; next!(n); }
                Load8BitArray => { sp -= 1; s!(sp) = self.mem.load_u8(elem!(s!(sp), s!(sp + 1), 1)) as u32; next!(1); }
                Add8BitArray => { sp -= 1; s!(sp) = elem!(s!(sp), s!(sp + 1), 1); next!(1); }

                // store 8-bit fields
                Store8BitFieldU1 => { let (o, n) = off!(U1); self.mem.store_u8(s!(sp - 1).wrapping_add(o), s!(sp) as u8); sp -= 2; next!(n); }
                Store8BitFieldU2 => { let (o, n) = off!(U2); self.mem.store_u8(s!(sp - 1).wrapping_add(o), s!(sp) as u8); sp -= 2; next!(n); }
                Store8BitFieldU4 => { let (o, n) = off!(U4); self.mem.store_u8(s!(sp - 1).wrapping_add(o), s!(sp) as u8); sp -= 2; next!(n); }
                Store8BitArray => { self.mem.store_u8(elem!(s!(sp - 2), s!(sp - 1), 1), s!(sp) as u8); sp -= 3; next!(1); }

                // load 16-bit fields
                Load16BitFieldU1 => { let (o, n) = off!(U1); s!(sp) = self.mem.load_u16(s!(sp).wrapping_add(o)) as u32; next!(n); }
                Load16BitFieldU2 => { let (o, n) = off!(U2); s!(sp) = self.mem.load_u16(s!(sp).wrapping_add(o)) as u32; next!(n); }
                Load16BitFieldU4 => { let (o, n) = off!(U4); s!(sp) = self.mem.load_u16(s!(sp).wrapping_add(o)) as u32; next!(n); }
                Load16BitArray => { sp -= 1; s!(sp) = self.mem.load_u16(elem!(s!(sp), s!(sp + 1), 2)) as u32; next!(1); }
                Add16BitArray => { sp -= 1; s!(sp) = elem!(s!(sp), s!(sp + 1), 2); next!(1); }

                // store 16-bit fields
                Store16BitFieldU1 => { let (o, n) = off!(U1); self.mem.store_u16(s!(sp - 1).wrapping_add(o), s!(sp) as u16); sp -= 2; next!(n); }
                Store16BitFieldU2 => { let (o, n) = off!(U2); self.mem.store_u16(s!(sp - 1).wrapping_add(o), s!(sp) as u16); sp -= 2; next!(n); }
                Store16BitFieldU4 => { let (o, n) = off!(U4); self.mem.store_u16(s!(sp - 1).wrapping_add(o), s!(sp) as u16); sp -= 2; next!(n); }
                Store16BitArray => { self.mem.store_u16(elem!(s!(sp - 2), s!(sp - 1), 2), s!(sp) as u16); sp -= 3; next!(1); }

                // load 32-bit fields
                Load32BitFieldU1 => { let (o, n) = off!(U1); s!(sp) = self.mem.load_u32(s!(sp).wrapping_add(o)); next!(n); }
                Load32BitFieldU2 => { let (o, n) = off!(U2); s!(sp) = self.mem.load_u32(s!(sp).wrapping_add(o)); next!(n); }
                Load32BitFieldU4 => { let (o, n) = off!(U4); s!(sp) = self.mem.load_u32(s!(sp).wrapping_add(o)); next!(n); }
                Load32BitArray => { sp -= 1; s!(sp) = self.mem.load_u32(elem!(s!(sp), s!(sp + 1), 4)); next!(1); }
                Add32BitArray => { sp -= 1; s!(sp) = elem!(s!(sp), s!(sp + 1), 4); next!(1); }

                // store 32-bit fields
                Store32BitFieldU1 => { let (o, n) = off!(U1); self.mem.store_u32(s!(sp - 1).wrapping_add(o), s!(sp)); sp -= 2; next!(n); }
                Store32BitFieldU2 => { let (o, n) = off!(U2); self.mem.store_u32(s!(sp - 1).wrapping_add(o), s!(sp)); sp -= 2; next!(n); }
                Store32BitFieldU4 => { let (o, n) = off!(U4); self.mem.store_u32(s!(sp - 1).wrapping_add(o), s!(sp)); sp -= 2; next!(n); }
                Store32BitArray => { self.mem.store_u32(elem!(s!(sp - 2), s!(sp - 1), 4), s!(sp)); sp -= 3; next!(1); }

                // load 64-bit fields
                Load64BitFieldU1 => { let (o, n) = off!(U1); set_wide!(sp, self.mem.load_u64(s!(sp).wrapping_add(o))); sp += 1; next!(n); }
                Load64BitFieldU2 => { let (o, n) = off!(U2); set_wide!(sp, self.mem.load_u64(s!(sp).wrapping_add(o))); sp += 1; next!(n); }
                Load64BitFieldU4 => { let (o, n) = off!(U4); set_wide!(sp, self.mem.load_u64(s!(sp).wrapping_add(o))); sp += 1; next!(n); }
                Load64BitArray => { sp -= 1; set_wide!(sp, self.mem.load_u64(elem!(s!(sp), s!(sp + 1), 8))); next!(1); sp += 1; }
                Add64BitArray => { sp -= 1; s!(sp) = elem!(s!(sp), s!(sp + 1), 8); next!(1); }

                // store 64-bit fields
                Store64BitFieldU1 => { let (o, n) = off!(U1); self.mem.store_u64(s!(sp - 2).wrapping_add(o), wide!(sp - 1) as u64); sp -= 3; next!(n); }
                Store64BitFieldU2 => { let (o, n) = off!(U2); self.mem.store_u64(s!(sp - 2).wrapping_add(o), wide!(sp - 1) as u64); sp -= 3; next!(n); }
                Store64BitFieldU4 => { let (o, n) = off!(U4); self.mem.store_u64(s!(sp - 2).wrapping_add(o), wide!(sp - 1) as u64); sp -= 3; next!(n); }
                Store64BitArray => { self.mem.store_u64(elem!(s!(sp - 3), s!(sp - 2), 8), wide!(sp - 1) as u64); sp -= 4; next!(1); }

                // load ref fields (variable width based on pointer size)
                LoadRefFieldU1 => { let (o, n) = off!(U1); s!(sp) = self.mem.load_u32(s!(sp).wrapping_add(o)); next!(n); }
                LoadRefFieldU2 => { let (o, n) = off!(U2); s!(sp) = self.mem.load_u32(s!(sp).wrapping_add(o)); next!(n); }
                LoadRefFieldU4 => { let (o, n) = off!(U4); s!(sp) = self.mem.load_u32(s!(sp).wrapping_add(o)); next!(n); }
                LoadRefArray => { sp -= 1; s!(sp) = self.mem.load_u32(elem!(s!(sp), s!(sp + 1), REF_SIZE as u32)); next!(1); }
                AddRefArray => { sp -= 1; s!(sp) = elem!(s!(sp), s!(sp + 1), REF_SIZE as u32); next!(1); }

                // load const fields (block index into scode section)
                LoadConstFieldU1 => {
                    let (o, n) = off!(U1);
                    let u2 = self.mem.load_u16(s!(sp).wrapping_add(o));
                    s!(sp) = if u2 != 0 { block2addr(cb, u2) } else { 0 };
                    next!(n);
                }
                LoadConstFieldU2 => {
                    let (o, n) = off!(U2);
                    let u2 = self.mem.load_u16(s!(sp).wrapping_add(o));
                    s!(sp) = if u2 != 0 { block2addr(cb, u2) } else { 0 };
                    next!(n);
                }
                LoadConstArray => {
                    sp -= 1;
                    let u2 = self.mem.load_u16(elem!(s!(sp), s!(sp + 1), 2));
                    s!(sp) = if u2 != 0 { block2addr(cb, u2) } else { 0 };
                    next!(1);
                }
                LoadConstStatic => {
                    let u2 = c2!(1);
                    sp += 1;
                    s!(sp) = if u2 != 0 { block2addr(cb, u2) } else { 0 };
                    next!(3);
                }

                // store ref fields (variable width based on pointer size)
                StoreRefFieldU1 => { let (o, n) = off!(U1); self.mem.store_u32(s!(sp - 1).wrapping_add(o), s!(sp)); sp -= 2; next!(n); }
                StoreRefFieldU2 => { let (o, n) = off!(U2); self.mem.store_u32(s!(sp - 1).wrapping_add(o), s!(sp)); sp -= 2; next!(n); }
                StoreRefFieldU4 => { let (o, n) = off!(U4); self.mem.store_u32(s!(sp - 1).wrapping_add(o), s!(sp)); sp -= 2; next!(n); }
                StoreRefArray => { self.mem.store_u32(elem!(s!(sp - 2), s!(sp - 1), REF_SIZE as u32), s!(sp)); sp -= 3; next!(1); }

                // load inline
                LoadInlineFieldU1 => { let (o, n) = off!(U1); s!(sp) = s!(sp).wrapping_add(o); next!(n); }
                LoadInlineFieldU2 => { let (o, n) = off!(U2); s!(sp) = s!(sp).wrapping_add(o); next!(n); }
                LoadInlineFieldU4 => { let (o, n) = off!(U4); s!(sp) = s!(sp).wrapping_add(o); next!(n); }

                // load param0 inline
                LoadParam0InlineFieldU1 => { let (o, n) = off!(U1); sp += 1; s!(sp) = s!(pp).wrapping_add(o); next!(n); }
                LoadParam0InlineFieldU2 => { let (o, n) = off!(U2); sp += 1; s!(sp) = s!(pp).wrapping_add(o); next!(n); }
                LoadParam0InlineFieldU4 => { let (o, n) = off!(U4); sp += 1; s!(sp) = s!(pp).wrapping_add(o); next!(n); }

                // load static inline
                LoadDataInlineFieldU1 => { let (o, n) = off!(U1); sp += 1; s!(sp) = db.wrapping_add(o); next!(n); }
                LoadDataInlineFieldU2 => { let (o, n) = off!(U2); sp += 1; s!(sp) = db.wrapping_add(o); next!(n); }
                LoadDataInlineFieldU4 => { let (o, n) = off!(U4); sp += 1; s!(sp) = db.wrapping_add(o); next!(n); }

                ////////////////////////////////////////////////////////////////////
                // method calling
                ////////////////////////////////////////////////////////////////////
                LoadParam0Call | Call => {
                    if op == LoadParam0Call {
                        sp += 1;
                        s!(sp) = s!(pp);
                        // fall thru
                    }
                    // non-virtual call
                    let u2 = c2!(1); // get block index (unaligned, little endian)
                    let addr = block2addr(cb, u2); // address of target method
                    sp += 1;
                    s!(sp) = cp.wrapping_add(3); // push return cp onto stack
                    call!(addr); // start execution
                }

                CallVirtual => {
                    // vtable dereference
                    num_params = c1!(3) as isize; // num params in scode itself
                    let this = s!(sp - num_params + 1); // address of this pointer
                    let vtable = self.mem.load_u16(this); // vtable block index (always first field)
                    // a null (or bad) this: C segfaults right here, so report
                    // the fault in the caller's frame instead of calling a
                    // bogus method first
                    if let Some(addr) = self.mem.fault {
                        return self.handle_invalid_memory_access(addr, op, fp as usize);
                    }
                    let vtable = block2addr(cb, vtable); // vtable block index to address pointer
                    let index = c2!(1); // get method index (unaligned, little endian)
                    let u2 = self.mem.load_u16(elem!(vtable, index, 2)); // lookup method's block index
                    let addr = block2addr(cb, u2); // address of target method
                    sp += 1;
                    s!(sp) = cp.wrapping_add(4); // push return cp onto stack
                    call!(addr); // reuse common call implementation
                }

                CallNative => {
                    let (kit_id, method_id) = (c1!(1), c1!(2));
                    let Some(native) = self.native_table.get(kit_id, method_id) else {
                        return self.missing_native(kit_id, method_id);
                    };
                    let u2 = c1!(3) as isize; // num params in scode itself
                    self.sp = sp as usize & STACK_MASK; // save stack pointer before calling out
                    let cell = native(self, (sp - u2 + 1) as usize & STACK_MASK); // call native method
                    // port addition: a vmCall made by the native hit what kills
                    // the C process; unwind this vmCall too
                    if let Some(code) = self.fatal_error {
                        return code;
                    }
                    next!(4); // advance to next instruction
                    sp -= u2 - 1; // pop stack back down to param0
                    s!(sp) = cell as u32; // push result on stack
                }

                CallNativeWide => {
                    let (kit_id, method_id) = (c1!(1), c1!(2));
                    let Some(native) = self.native_table.get(kit_id, method_id) else {
                        return self.missing_native(kit_id, method_id);
                    };
                    let u2 = c1!(3) as isize; // num params in scode itself
                    self.sp = sp as usize & STACK_MASK; // save stack pointer before calling out
                    let s8 = native(self, (sp - u2 + 1) as usize & STACK_MASK); // call native method
                    // port addition: a vmCall made by the native hit what kills
                    // the C process; unwind this vmCall too
                    if let Some(code) = self.fatal_error {
                        return code;
                    }
                    next!(4); // advance to next instruction
                    sp -= u2 - 1; // pop stack back down to param0
                    set_wide!(sp, s8); // push result on stack
                    sp += 1;
                }

                CallNativeVoid => {
                    let (kit_id, method_id) = (c1!(1), c1!(2));
                    // The C code calls through the table without a check
                    // here, i.e. it jumps to NULL for a missing native.
                    let Some(native) = self.native_table.get(kit_id, method_id) else {
                        return self.missing_native(kit_id, method_id);
                    };
                    let u2 = c1!(3) as isize; // num params in scode itself
                    self.sp = sp as usize & STACK_MASK; // save stack pointer before calling out
                    native(self, (sp - u2 + 1) as usize & STACK_MASK); // call native method
                    // port addition: a vmCall made by the native hit what kills
                    // the C process; unwind this vmCall too
                    if let Some(code) = self.fatal_error {
                        return code;
                    }
                    next!(4); // advance to next instruction
                    sp -= u2; // pop stack back down to param0-1
                }

                ReturnPop => {
                    // check stack balancing on unwind
                    if sp - num_locals != lp {
                        self.stack_imbalance(fp, lp, sp, sp - num_locals);
                    }
                    let cell = s!(sp); // save result
                    sp = fp - num_params; // pop stack back down to param0
                    cp = s!(fp); // pop code pointer
                    if cp == 0 {
                        // if unwinding main method itself
                        return cell as i32;
                    }
                    unwind!();
                    s!(sp) = cell; // push result onto stack
                }

                ReturnPopWide => {
                    // check stack balancing on unwind
                    if sp - 1 - num_locals != lp {
                        self.stack_imbalance(fp, lp, sp, sp - num_locals);
                    }
                    let s8 = wide!(sp - 1); // save result
                    sp = fp - num_params; // pop stack back down to param0
                    cp = s!(fp); // pop code pointer
                    if cp == 0 {
                        // if unwinding main method itself
                        return 0;
                    }
                    unwind!();
                    set_wide!(sp, s8); // push result onto stack
                    sp += 1;
                }

                ReturnVoid => {
                    // check stack balancing on unwind
                    if sp - num_locals + 1 != lp {
                        self.stack_imbalance(fp, lp, sp, sp - num_locals + 1);
                    }
                    sp = fp - num_params - 1; // pop stack back down to param0-1
                    cp = s!(fp); // pop code pointer
                    if cp == 0 {
                        // if unwinding main method itself
                        return ival!(sp);
                    }
                    unwind!();
                }

                ////////////////////////////////////////////////////////////////////
                // misc
                ////////////////////////////////////////////////////////////////////
                InitArray => {
                    self.init_array(s!(sp - 2), ival!(sp - 1), ival!(sp));
                    sp -= 3;
                    next!(1);
                }

                InitVirt => {
                    let u2 = c2!(1);
                    self.mem.store_u16(s!(sp), u2);
                    sp -= 1;
                    next!(3);
                }

                InitComp => {
                    let u2 = c2!(1);
                    self.mem.store_u16(s!(sp).wrapping_add(2), u2);
                    sp -= 1;
                    next!(3);
                }

                Assert => {
                    let cond = s!(sp);
                    sp -= 1;
                    if cond == 0 {
                        let u2 = c2!(1); // get line num
                        self.assert_failures = self.assert_failures.wrapping_add(1);
                        if let Some(on_assert_failure) = self.on_assert_failure {
                            let location = self.cur_method(fp as usize);
                            on_assert_failure(self, &location, u2);
                        }
                    } else {
                        self.assert_successes = self.assert_successes.wrapping_add(1);
                    }
                    next!(3);
                }

                Switch => {
                    // u1 Switch
                    // u2 num
                    // u2 jump0
                    // ...
                    // u2 jumpN
                    let u2 = c2!(1) as i32; // get number of items in jump table
                    let cond = ival!(sp);
                    if cond >= u2 || cond < 0 {
                        // if cond not bounded by 0-num, then jump over
                        next!(3 + u2 as u32 * 2);
                    } else {
                        // get jump offset from jump table
                        cp = cp.wrapping_add(c2!(3 + cond as u32 * 2) as i16 as i32 as u32);
                    }
                    sp -= 1;
                }

                MetaSlot => {
                    // ignore including block index arg
                    next!(3);
                }

                /****************************************/
                /*  Unaccepted opcodes                  */
                /****************************************/

                // Currently never appears in scode; replaced by LoadBuf
                // This should never be in scode, for Java bytecode only
                // These should never be in scode - they are just for IR
                LoadArrayLiteral | Cast | SizeOf | LoadDefine => {
                    self.mem.fault = None;
                    return ERR_UNKNOWN_OPCODE;
                }

                _ => {
                    vprintf!(self, "Unknown opcode {}\n", opcode_to_name(op as i32));
                    self.mem.fault = None;
                    return ERR_UNKNOWN_OPCODE;
                }
            }
        }
    }

    fn stack_imbalance(&mut self, fp: isize, lp: isize, sp: isize, sp_locals: isize) {
        let method = self.cur_method(fp as usize);
        self.print(b"WARNING: stack imbalance in ");
        self.print(&method);
        // the C code prints these pointers with %p; the port's stack
        // pointers are indices into the stack
        vprintf!(self, "\n  lp        = {}\n  sp        = {}\n  sp-locals = {}\n", lp, sp, sp_locals);
        self.dump_stack(sp);
    }

    pub fn dump_stack(&mut self, sp: isize) {
        let mut i = sp;
        while i >= 0 {
            let cell = self.stack[i as usize & STACK_MASK];
            // "  Stack %2d [%p]:  0x%8p  %10i  %f\n" with sp, sp->aval,
            // sp->ival, sp->fval; the cell's own address has no
            // counterpart here, its index is printed instead
            let aval = if cell == 0 { "(nil)".to_string() } else { format!("0x{:x}", cell) };
            vprintf!(
                self,
                "  Stack {:2} [{}]:  0x{:>8}  {:10}  {}\n",
                i,
                i,
                aval,
                cell as i32,
                crate::printf::fmt_f(f32::from_bits(cell) as f64)
            );
            i -= 1;
        }
    }
}

pub fn opcode_to_name(opcode: i32) -> String {
    if 0 <= opcode && (opcode as usize) < NumOpcodes {
        OpcodeNames[opcode as usize].to_string()
    } else {
        format!("0x{:x}", opcode)
    }
}

//////////////////////////////////////////////////////////////////////////
// Casts
//////////////////////////////////////////////////////////////////////////

/// `(int)f` as the x86 target computes it: truncation toward zero, and the
/// "integer indefinite" value 0x80000000 for NaN and anything that does not
/// fit (both the x87 `fistp` and SSE `cvtt*2si` instructions do this).
#[inline]
pub fn f2i(f: f64) -> i32 {
    if f > -2147483649.0 && f < 2147483648.0 {
        f as i32
    } else {
        i32::MIN
    }
}

/// `(int64_t)f` as the x86 target computes it: truncation toward zero,
/// 0x8000000000000000 for NaN and anything that does not fit.
#[inline]
pub fn f2l(f: f64) -> i64 {
    if (-9223372036854775808.0..9223372036854775808.0).contains(&f) {
        f as i64
    } else {
        i64::MIN
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn float_to_int_casts() {
        assert_eq!(f2i(0.0), 0);
        assert_eq!(f2i(-0.0), 0);
        assert_eq!(f2i(1.9), 1);
        assert_eq!(f2i(-1.9), -1);
        assert_eq!(f2i(2147483647.0), i32::MAX);
        assert_eq!(f2i(2147483647.9), i32::MAX);
        assert_eq!(f2i(-2147483648.0), i32::MIN);
        assert_eq!(f2i(-2147483648.9), i32::MIN);
        // out of range and NaN give the x86 integer indefinite
        assert_eq!(f2i(2147483648.0), i32::MIN);
        assert_eq!(f2i(1e30), i32::MIN);
        assert_eq!(f2i(-1e30), i32::MIN);
        assert_eq!(f2i(f64::INFINITY), i32::MIN);
        assert_eq!(f2i(f64::NAN), i32::MIN);
    }

    #[test]
    fn float_to_long_casts() {
        assert_eq!(f2l(1.9), 1);
        assert_eq!(f2l(-1.9), -1);
        assert_eq!(f2l(4294967296.0), 4294967296);
        assert_eq!(f2l(-9223372036854775808.0), i64::MIN);
        assert_eq!(f2l(9223372036854775808.0), i64::MIN);
        assert_eq!(f2l(f64::NEG_INFINITY), i64::MIN);
        assert_eq!(f2l(f64::NAN), i64::MIN);
    }

    /// A dump which reads corrupt debug metadata must not leave a fault
    /// latched after a recoverable error (null pointer, stack overflow).
    #[test]
    fn recoverable_error_dump_leaves_no_fault() {
        use crate::memory::CODE_BASE;
        use crate::nativetable::NativeTable;
        // method at offset 16: two header bytes, then MetaSlot with a
        // block index far outside the image
        let mut code = [0u8; 64];
        code[18] = MetaSlot;
        code[19] = 0xff;
        code[20] = 0xff;
        for handler in [SedonaVm::handle_null_pointer, SedonaVm::handle_stack_overflow] {
            let mut vm = SedonaVm::new(&code, NativeTable::new(), Box::new(std::io::sink()));
            vm.stack[2] = CODE_BASE + 16;
            let _ = handler(&mut vm, Nop, 0);
            assert_eq!(vm.mem.fault, None);
            assert_eq!(vm.fatal_error, None);
        }
        // a fault already latched before the dump stays latched
        let mut vm = SedonaVm::new(&code, NativeTable::new(), Box::new(std::io::sink()));
        vm.stack[2] = CODE_BASE + 16;
        vm.mem.set_fault(0x1234);
        assert_eq!(vm.handle_null_pointer(Nop, 0), ERR_NULL_POINTER);
        assert_eq!(vm.mem.fault, Some(0x1234));
    }

    #[test]
    fn opcode_names() {
        assert_eq!(opcode_to_name(0), "Nop");
        assert_eq!(opcode_to_name(239), "LoadSlotId");
        assert_eq!(opcode_to_name(240), "0xf0");
    }
}
