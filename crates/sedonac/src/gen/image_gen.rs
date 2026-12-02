//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   4 Mar 07  Brian Frank  Creation
//

//! Port of `sedonac.gen.ImageGen`.

use super::ConstPool;
use crate::compiler::Compiler;
use crate::compiler_exception::{CResult, CompilerError};
use crate::ir::{AddrRef, IrKitId, IrOp, IrSlotId, IrTypeId};
use crate::location::Location;
use crate::namespace::slot::INSTANCE_INIT;
use crate::namespace::{illegal_state, throw, type_util, SlotRef, TypeRef};
use crate::scode::scode as SCode;
use crate::scode::SCodeImage;
use sedona::schema::Schema;
use sedona::util::{java, text_util};
use sedona::Buf;

/// `ImageGen.Backpatch`: a location in the code buffer to fill with a block index.  The
/// Java linked list (newest first) is a `Vec` here; patch in the same order.
#[derive(Debug, Clone)]
pub struct Backpatch {
    /// offset into code buffer
    pub off: usize,
    /// construct to backpatch once we know its block index
    pub ir: AddrRef,
}

/// ImageGen generates the scode image.
pub struct ImageGen<'a> {
    pub c: &'a mut Compiler,
    pub loc: Option<Location>,
    pub code: Buf,
    pub image: SCodeImage,
    /// all kits being generated into image
    pub kits: Vec<IrKitId>,
    /// all types across all kits
    pub types: Vec<IrTypeId>,
    /// all methods across all kits/types
    pub methods: Vec<IrSlotId>,
    /// all static initializers across all kits/types
    pub static_inits: Vec<IrSlotId>,
    /// all static fields across all kits/types
    pub static_fields: Vec<IrSlotId>,
    /// map of addressable constants
    pub const_pool: ConstPool,
    /// list of locations to back patch
    pub backpatch: Vec<Backpatch>,
}

/// Java `int` remainder `a % b`: `ArithmeticException: / by zero` on a zero divisor (a
/// `blockSize="0"` image), the sign of the dividend otherwise.
pub(crate) fn java_rem(a: i32, b: i32) -> i32 {
    if b == 0 {
        throw("java.lang.ArithmeticException", "/ by zero");
    }
    a.wrapping_rem(b)
}

/// `blockIndex()`: the block index of the end of `code`, which must be block aligned.
pub(crate) fn block_index(code: &Buf, block_size: i32) -> i32 {
    let ix = code.size as i32;
    if java_rem(ix, block_size) != 0 {
        illegal_state();
    }
    ix.wrapping_div(block_size)
}

/// `blockAlign()`: `code.align(image.blockSize)` with Java `int` arithmetic, so a zero
/// block size throws `ArithmeticException` and a negative one pads nothing (`Buf.pad` of
/// a negative count only moves the position to the end).
pub(crate) fn block_align(code: &mut Buf, block_size: i32) {
    let rem = java_rem(code.size as i32, block_size);
    if rem == 0 {
        return;
    }
    let num = block_size.wrapping_sub(rem);
    if num > 0 {
        code.pad(num as usize);
    } else {
        code.pos = code.size;
    }
}

impl<'a> ImageGen<'a> {
    /// `new ImageGen(compiler)`
    pub fn new(c: &'a mut Compiler) -> ImageGen<'a> {
        let image = c.image.clone().unwrap_or_else(|| throw("java.lang.NullPointerException", "compiler.image"));
        let kits = c.kits.clone();
        ImageGen {
            c,
            loc: None,
            code: Buf::with_capacity(32768),
            image,
            kits,
            types: Vec::new(),
            methods: Vec::new(),
            static_inits: Vec::new(),
            static_fields: Vec::new(),
            const_pool: ConstPool::new(),
            backpatch: Vec::new(),
        }
    }

    /// `generate()`: returns the image with its `code` set (the Java method sets
    /// `compiler.image.code`, the same object).
    pub fn generate(&mut self) -> CResult<SCodeImage> {
        self.code.big_endian = self.image.endian == SCode::vmBigEndian;
        self.code.check_alignment = true;
        self.header()?;
        self.bootstrap()?;
        self.vtables();
        self.kits_()?;
        self.types_()?;
        self.slots()?;
        self.logs()?;
        self.methods_()?;
        self.tests();
        let bs = self.image.block_size;
        self.const_pool.write_ints(&mut self.code, bs);
        self.const_pool.write_floats(&mut self.code, bs);
        self.const_pool.write_longs(&mut self.code, bs);
        self.const_pool.write_doubles(&mut self.code, bs, self.image.arm_double);
        if let Err(msg) = self.const_pool.write_strings(&mut self.code, bs) {
            return Err(self.c.err(&msg).into());
        }
        self.const_pool.write_bufs(&mut self.code, bs);
        if let Err(msg) = self.const_pool.write_arrays(&self.c.ns, &mut self.code, bs, self.image.arm_double) {
            return Err(self.c.err(&msg).into());
        }
        self.const_pool.write_qname_types(&mut self.code, bs);
        self.const_pool.write_qname_slots(&mut self.code, bs);
        self.backpatch_()?;
        self.finish();
        Ok(self.image.clone())
    }

    fn flat(&self) -> &crate::ir::IrFlat {
        self.c.flat.as_ref().unwrap_or_else(|| throw("java.lang.NullPointerException", "flat"))
    }

    fn flat_mut(&mut self) -> &mut crate::ir::IrFlat {
        self.c.flat.as_mut().unwrap_or_else(|| throw("java.lang.NullPointerException", "flat"))
    }

    ////////////////////////////////////////////////////////////////
    // Header
    ////////////////////////////////////////////////////////////////

    fn header(&mut self) -> CResult<()> {
        self.code.i4(SCode::vmMagic); //  0 magic
        self.code.u1(SCode::vmMajorVer); //  4 major version
        self.code.u1(SCode::vmMinorVer); //  5 minor version
        self.code.u1(self.image.block_size); //  6 sedona block size in bytes
        self.code.u1(self.image.ref_size); //  7 pointer size in bytes
        self.code.i4(-1); //  8 spacer for image size in bytes
        self.code.i4(self.c.data_size); // 12 data size in bytes
        self.code.u2(-1); // 16 spacer for main method block index
        self.code.u2(-1); // 18 spacer for test table
        self.code.u2(-1); // 20 spacer for kits block index
        let num_kits = self.flat().kits.len() as i32;
        self.code.u1(num_kits); // 22 num kits
        let flags = self.scode_flags();
        self.code.u1(flags); // 23 scode flags
        self.resume_block_index()?; // 24 resume method block index
        self.block_align();
        Ok(())
    }

    fn resume_block_index(&mut self) -> CResult<()> {
        let resume = self.image.resume.clone();
        let m = self.find_main(resume.as_deref())?;
        let addr = self.c.ns.ir.method(m).code_addr;
        self.add_block_index(AddrRef::Impl(addr));
        Ok(())
    }

    fn scode_flags(&self) -> i32 {
        let mut flags = 0;
        if self.image.debug {
            flags |= SCode::scodeDebug;
        }
        if self.image.test {
            flags |= SCode::scodeTest;
        }
        flags
    }

    ////////////////////////////////////////////////////////////////
    // Bootstrap
    ////////////////////////////////////////////////////////////////

    fn bootstrap(&mut self) -> CResult<()> {
        // set main block index to current location
        let bi = self.block_index();
        self.code.u2_at(16, bi);

        // 2 params and 0 locals
        self.code.u1(2);
        self.code.u1(0);

        // if debug
        let main_name = self.image.main.clone();
        let main = self.find_main(main_name.as_deref())?;
        if self.image.debug {
            self.pad_arg(2);
            self.code.u1(SCode::MetaSlot);
            let x = self.const_pool.qname_slot(&self.c.ns, SlotRef::Ir(main));
            self.add_block_index(AddrRef::Const(x));
        }

        // call the static initializer of all the types
        for s in self.flat().static_inits.clone() {
            self.pad_arg(2);
            self.code.u1(SCode::Call);
            let addr = self.c.ns.ir.method(s).code_addr;
            self.add_block_index(AddrRef::Impl(addr));
        }

        // call main method and return its value
        self.code.u1(SCode::LoadParam0);
        self.code.u1(SCode::LoadParam1);
        self.pad_arg(2);
        self.code.u1(SCode::Call);
        let addr = self.c.ns.ir.method(main).code_addr;
        self.add_block_index(AddrRef::Impl(addr));
        self.code.u1(SCode::ReturnPop);
        self.block_align();
        Ok(())
    }

    fn find_main(&mut self, qname: Option<&str>) -> CResult<IrSlotId> {
        let main = self.flat().methods.iter().copied().find(|m| Some(self.c.ns.ir.slot(*m).qname.as_str()) == qname);
        let qname = qname.unwrap_or("null");

        let main = match main {
            Some(m) => m,
            None => return Err(self.err(&format!("Unresolved main method: {}", qname))),
        };

        let ns = &self.c.ns;
        let m = ns.ir.method(main);
        let bad_sig = m.params.len() != 2
            || !ns.t(m.params[0]).is_array()
            || !ns.t(ns.t(m.params[0]).array_of()).is_str()
            || !ns.t(m.params[1]).is_int();
        if bad_sig {
            return Err(self.err(&format!("Invalid signature for main, method must be (Str[], int): {}", qname)));
        }

        if !ns.t(m.ret).is_int() {
            return Err(self.err(&format!("Main method must return int: {}", qname)));
        }

        let v = ns.s(SlotRef::Ir(main));
        if !v.is_static() {
            return Err(self.err(&format!("Main method must be static: {}", qname)));
        }

        if v.is_native() {
            return Err(self.err(&format!("Main method cannot be static: {}", qname)));
        }

        Ok(main)
    }

    ////////////////////////////////////////////////////////////////
    // Virtual Tables
    ////////////////////////////////////////////////////////////////

    fn vtables(&mut self) {
        for t in self.flat().virt_types.clone() {
            self.vtable(t);
        }
    }

    fn vtable(&mut self, t: IrTypeId) {
        // always align vtables types on at least 2 byte
        // boundaries regardless of block size
        self.code.align(2);
        let bi = self.block_index();
        let methods = match self.c.ns.ir.type_mut(t).vtable.as_mut() {
            Some(v) => {
                v.block_index = bi;
                v.methods.clone()
            }
            None => throw("java.lang.NullPointerException", "vtable"),
        };

        // write out the vtable (starting at offset 0 for now)
        for m in methods {
            if self.c.ns.s(SlotRef::Ir(m)).is_abstract() {
                self.code.u2(0);
            } else {
                let addr = self.c.ns.ir.method(m).code_addr;
                self.add_block_index(AddrRef::Impl(addr));
            }
        }

        // align on start of next block
        self.block_align();
    }

    ////////////////////////////////////////////////////////////////
    // Kit Metadata
    ////////////////////////////////////////////////////////////////

    /// The `IrField` offset of `<type>.<name>` (the layout sanity checks).
    fn field_offset(&self, t: TypeRef, name: &str) -> i32 {
        match self.c.ns.t(t).slot(name) {
            Some(SlotRef::Ir(f)) => self.c.ns.ir.field(f).offset,
            Some(SlotRef::Def(_)) => throw("java.lang.ClassCastException", "sedonac.ast.FieldDef cannot be cast to sedonac.ir.IrField"),
            None => throw("java.lang.NullPointerException", name),
        }
    }

    fn resolve_ir_type(&self, qname: &str) -> CResult<TypeRef> {
        match self.c.ns.resolve_type(qname)? {
            Some(t @ TypeRef::Ir(_)) => Ok(t),
            Some(_) => throw("java.lang.ClassCastException", format!("{} cannot be cast to sedonac.ir.IrType", qname)),
            None => throw("java.lang.NullPointerException", qname),
        }
    }

    fn resolve_ir_field(&self, qname: &str) -> CResult<IrSlotId> {
        match self.c.ns.resolve_slot(qname, false)? {
            Some(SlotRef::Ir(f)) => Ok(f),
            Some(SlotRef::Def(_)) => throw("java.lang.ClassCastException", "sedonac.ast.FieldDef cannot be cast to sedonac.ir.IrField"),
            None => throw("java.lang.NullPointerException", qname),
        }
    }

    fn kits_(&mut self) -> CResult<()> {
        // sanity check that I'm using the same memory
        // layout as FieldLayout computed for Type fields
        let x = self.resolve_ir_type("sys::Kit")?;
        if self.field_offset(x, "id") != 0
            || self.field_offset(x, "typesLen") != 1
            || self.field_offset(x, "name") != 2
            || self.field_offset(x, "version") != 4
            || self.field_offset(x, "checksum") != 8
            || self.field_offset(x, "types") != 12
        {
            throw("java.lang.IllegalStateException", "Mismatch kit field layout");
        }

        // sanity check number of kits
        if self.flat().kits.len() >= 255 {
            return Err(self.err("Too many kits"));
        }

        // sort kits by name according to standard schema order; flat.kits is
        // compiler.kits and ImageGen.kits too (one array in Java)
        let mut named: Vec<(IrKitId, String)> = self.flat().kits.iter().map(|k| (*k, self.c.ns.ir.kit(*k).name.clone())).collect();
        Schema::sort_kits(&mut named, |k| k.1.as_str())?;
        let kits: Vec<IrKitId> = named.into_iter().map(|k| k.0).collect();
        self.flat_mut().kits = kits.clone();
        self.c.kits = kits.clone();
        self.kits = kits.clone();

        // write out all the kit instances
        for (i, k) in kits.iter().enumerate() {
            self.c.ns.ir.kit_mut(*k).id = i as i32;
            self.kit(*k)?;

            // sanity check that kits are in alphabetic order (sys
            // is always zero though) - this guarantees reusable
            // schemas when this list of kits is reused
            if i == 0 && self.c.ns.ir.kit(kits[0]).name != "sys" {
                return Err(self.err("Sys kit id not 0!"));
            }
            if i >= 2 {
                let a = self.c.ns.ir.kit(kits[i - 1]).name.clone();
                let b = self.c.ns.ir.kit(kits[i]).name.clone();
                if java::compare_to(&a, &b) != std::cmp::Ordering::Less {
                    return Err(self.err(&format!("Kits are not sorted by name: {} >= {}", a, b)));
                }
            }
        }

        // write Sys.kits list
        self.code.align(2);
        let sys_kits = self.resolve_ir_field("sys::Sys.kits")?;
        let bi = self.block_index();
        let storage = self.c.ns.ir.field(sys_kits).storage;
        self.c.ns.ir.addr_mut(storage).block_index = bi;
        self.code.u2_at(20, bi); // header to kits
        for k in kits {
            self.add_block_index(AddrRef::Kit(k));
        }
        self.block_align();
        Ok(())
    }

    fn kit(&mut self, k: IrKitId) -> CResult<()> {
        // always align comp types on at least 4
        // byte boundaries regardless of block size
        self.code.align(4);
        let bi = self.block_index();
        self.c.ns.ir.kit_mut(k).block_index = bi;

        // sanity check number of types
        let name = self.c.ns.ir.kit(k).name.clone();
        let is_sys = name == "sys";
        let mut types = self.c.ns.ir_kit_reflective_types(k);
        let mut types_len = types.len() as i32;

        let num_primitives = self.flat().primitives.len();
        if is_sys {
            types_len += num_primitives as i32;
        }
        if types_len >= 255 {
            return Err(self.err(&format!("Too many types in kit '{}'", name)));
        }

        // create a map of qname -> type manifest (only looked up)
        let manifest = self.c.ns.ir.kit(k).manifest.clone().unwrap_or_else(|| throw("java.lang.NullPointerException", "IrKit.manifest"));
        let by_qname: std::collections::HashMap<&str, i32> = manifest.types.iter().map(|mf| (mf.qname.as_str(), mf.id)).collect();

        // Assign IrType ids based on TypeManifest ids.
        for &ir in &types {
            let qname = self.c.ns.ir.type_(ir).qname.clone();
            match by_qname.get(qname.as_str()) {
                Some(id) => self.c.ns.ir.type_mut(ir).id = *id,
                None => return Err(self.err(&format!("IrType doesn't have manifest entry: {}", qname))),
            }
        }

        // Now sort the types based on id
        {
            let ns = &self.c.ns;
            types.sort_by(|a, b| ns.ir.type_(*a).id.wrapping_sub(ns.ir.type_(*b).id).cmp(&0));
        }

        // write instance fields
        // NOTE: must keep this in sync with SCodeParser
        let kit_id = self.c.ns.ir.kit(k).id;
        self.code.u1(kit_id);
        self.code.u1(types_len);
        let x = self.const_pool.string(&name);
        self.add_block_index(AddrRef::Const(x));
        let version = match &self.c.ns.ir.kit(k).version {
            Some(v) => v.to_string(),
            None => throw("java.lang.NullPointerException", "IrKit.version"),
        };
        let x = self.const_pool.string(&version);
        self.add_block_index(AddrRef::Const(x));
        self.code.u2(0); // padding
        self.code.i4(manifest.checksum);

        // write types array; if sys we have to write predefined first
        if is_sys {
            for i in 0..num_primitives {
                self.add_block_index(AddrRef::Primitive(i));
            }
        }
        for (i, &t) in types.iter().enumerate() {
            if self.c.ns.ir.type_(t).id < 0 {
                return Err(self.err(&format!("Type id not mapped correct: {}", i)));
            }
            self.add_block_index(AddrRef::Type(t));
        }

        // align on start of next block
        self.block_align();
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // Type Metadata
    ////////////////////////////////////////////////////////////////

    fn types_(&mut self) -> CResult<()> {
        // sanity check that I'm using the same memory
        // layout as FieldLayout computed for Type fields
        let x = self.resolve_ir_type("sys::Type")?;
        if self.field_offset(x, "id") != 0
            || self.field_offset(x, "slotsLen") != 1
            || self.field_offset(x, "name") != 2
            || self.field_offset(x, "kit") != 4
            || self.field_offset(x, "base") != 6
            || self.field_offset(x, "sizeof") != 8
            || self.field_offset(x, "instanceInitMethod") != 10
            || self.field_offset(x, "slots") != 12
        {
            throw("java.lang.IllegalStateException", "Mismatch type field layout");
        }

        // write out the primitive types instances
        for i in 0..self.flat().primitives.len() {
            self.primitive_type(i)?;
        }

        // write out all the type instances
        for t in self.flat().reflective_types.clone() {
            self.type_(t)?;
        }
        Ok(())
    }

    fn type_(&mut self, t: IrTypeId) -> CResult<()> {
        // always align comp types on at least 2 byte
        // boundaries regardless of block size
        self.code.align(2);
        let bi = self.block_index();
        self.c.ns.ir.type_mut(t).block_index = bi;

        // sanity check number of slots
        let slots = self.c.ns.ir.type_(t).reflective_slots.clone().unwrap_or_default();
        if slots.len() >= 255 {
            let qname = self.c.ns.ir.type_(t).qname.clone();
            return Err(self.err(&format!("Too many slots in type '{}'", qname)));
        }

        // write instance fields
        let ty = self.c.ns.ir.type_(t);
        let (id, name, kit, base) = (ty.id, ty.name.clone(), ty.kit, ty.base);
        self.code.u1(id);
        self.code.u1(slots.len() as i32);
        let x = self.const_pool.string(&name);
        self.add_block_index(AddrRef::Const(x));
        self.add_block_index(AddrRef::Kit(kit));
        let base = base.unwrap_or_else(|| throw("java.lang.NullPointerException", "base"));
        if !self.c.ns.t(base).isa_component() {
            self.code.u2(0);
        } else {
            match base {
                TypeRef::Ir(b) => self.add_block_index(AddrRef::Type(b)),
                _ => throw("java.lang.ClassCastException", "base cannot be cast to sedonac.ir.IrType"),
            }
        }
        let sizeof = self.c.ns.ir.type_(t).sizeof;
        self.code.u2(sizeof);
        let init = match self.c.ns.t(TypeRef::Ir(t)).slot(INSTANCE_INIT) {
            Some(SlotRef::Ir(m)) => self.c.ns.ir.method(m).code_addr,
            Some(SlotRef::Def(_)) => throw("java.lang.ClassCastException", "sedonac.ast.MethodDef cannot be cast to sedonac.ir.IrMethod"),
            None => throw("java.lang.NullPointerException", INSTANCE_INIT),
        };
        self.add_block_index(AddrRef::Impl(init));
        for (i, &slot) in slots.iter().enumerate() {
            let s = self.c.ns.ir.slot(slot);
            if s.id != i as i32 {
                throw("java.lang.IllegalStateException", format!("slot id mismatch {}", s.qname));
            }
            let reflect = s.reflect;
            self.add_block_index(AddrRef::Impl(reflect));
        }

        // align on start of next block
        self.block_align();
        Ok(())
    }

    fn primitive_type(&mut self, i: usize) -> CResult<()> {
        self.code.align(2);
        let bi = self.block_index();
        self.flat_mut().primitives[i].block_index = bi;

        // write instance fields
        let ty = self.flat().primitives[i].ty;
        let (id, name) = (self.c.ns.t(ty).id(), self.c.ns.t(ty).name().to_string());
        self.code.u1(id);
        self.code.u1(0);
        let x = self.const_pool.string(&name);
        self.add_block_index(AddrRef::Const(x));
        match self.c.ns.resolve_kit("sys") {
            Some(crate::namespace::KitRef::Ir(k)) => self.add_block_index(AddrRef::Kit(k)),
            Some(_) => throw("java.lang.ClassCastException", "sedonac.ast.KitDef cannot be cast to sedonac.ir.IrKit"),
            None => throw("java.lang.NullPointerException", "sys"),
        }

        self.block_align();
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // Reflective Slots
    ////////////////////////////////////////////////////////////////

    fn slots(&mut self) -> CResult<()> {
        // sanity check that I'm using the same memory
        // layout as FieldLayout computed for Type fields
        let x = self.resolve_ir_type("sys::Slot")?;
        if self.field_offset(x, "id") != 0
            || self.field_offset(x, "flags") != 1
            || self.field_offset(x, "name") != 2
            || self.field_offset(x, "type") != 4
            || self.field_offset(x, "handle") != 6
        {
            throw("java.lang.IllegalStateException", "Mismatch slot field layout");
        }

        // write out each slot's reflection meta-data (this is
        // different than a const static's storage location or
        // a method's code implementation)
        for s in self.flat().reflective_slots.clone() {
            self.slot(s)?;
        }
        Ok(())
    }

    fn slot(&mut self, slot: IrSlotId) -> CResult<()> {
        self.code.align(2);
        let bi = self.block_index();
        let s = self.c.ns.ir.slot(slot);
        let (reflect, id, rt_flags, name, qname) = (s.reflect, s.id, s.rt_flags, s.name.clone(), s.qname.clone());
        self.c.ns.ir.addr_mut(reflect).block_index = bi;

        self.code.u1(id);
        self.code.u1(rt_flags);
        let x = self.const_pool.string(&name);
        self.add_block_index(AddrRef::Const(x));
        if self.c.ns.ir.slot(slot).is_field() {
            let f = self.c.ns.ir.field(slot);
            let (ty, offset) = (f.ty, f.offset);
            self.add_type_block_index(ty);
            self.code.u2(offset);
        } else {
            let m = self.c.ns.ir.method(slot);
            let (params, vindex) = (m.params.clone(), m.vindex);
            if params.is_empty() {
                let void = self.c.ns.void_type;
                self.add_type_block_index(void);
            } else if params.len() == 1 {
                self.add_type_block_index(params[0]);
            } else {
                return Err(self.c.err_str("Invalid number of params for action: ", &qname).into());
            }
            // all actions are by definition virtual
            self.code.u2_check(vindex, false);
        }

        self.block_align();
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // Log Metadata
    ////////////////////////////////////////////////////////////////

    fn logs(&mut self) -> CResult<()> {
        // sanity check that I'm using the same memory
        // layout as FieldLayout computed for Type fields
        let x = self.resolve_ir_type("sys::Log")?;
        if self.field_offset(x, "id") != 0 || self.field_offset(x, "qname") != 2 {
            throw("java.lang.IllegalStateException", "Mismatch log field layout");
        }

        // get the complete list of logs
        let mut logs = self.flat().log_defines.clone();

        // sanity check number of kits
        if logs.len() >= 0x7fff {
            return Err(self.err("Too many logs"));
        }

        // sort by qname (in place: flat.logDefines is the array sorted)
        {
            let ns = &self.c.ns;
            logs.sort_by(|a, b| java::compare_to(&ns.ir.slot(*a).qname, &ns.ir.slot(*b).qname));
        }
        self.flat_mut().log_defines = logs.clone();

        // write out all the log instances
        for (i, &f) in logs.iter().enumerate() {
            self.c.ns.ir.slot_mut(f).id = i as i32;
            self.log(f);
        }

        // write Sys.logs list
        self.code.align(2);
        let sys_logs = self.resolve_ir_field("sys::Sys.logs")?;
        let bi = self.block_index();
        let storage = self.c.ns.ir.field(sys_logs).storage;
        self.c.ns.ir.addr_mut(storage).block_index = bi;
        for f in logs {
            let storage = self.c.ns.ir.field(f).storage;
            self.add_block_index(AddrRef::Impl(storage));
        }
        self.block_align();
        Ok(())
    }

    fn log(&mut self, f: IrSlotId) {
        // always align logs types on 2 byte
        // boundaries regardless of block size
        self.code.align(2);
        let bi = self.block_index();
        let storage = self.c.ns.ir.field(f).storage;
        self.c.ns.ir.addr_mut(storage).block_index = bi;

        // write instance fields
        let id = self.c.ns.ir.slot(f).id;
        self.code.u2(id);
        let name = type_util::to_log_name(&self.c.ns, SlotRef::Ir(f));
        let x = self.const_pool.string(&name);
        self.add_block_index(AddrRef::Const(x));

        // align on start of next block
        self.block_align();
    }

    ////////////////////////////////////////////////////////////////
    // Methods
    ////////////////////////////////////////////////////////////////

    fn methods_(&mut self) -> CResult<()> {
        for m in self.flat().methods.clone() {
            self.method(m)?;
        }
        Ok(())
    }

    fn method(&mut self, m: IrSlotId) -> CResult<()> {
        let v = self.c.ns.s(SlotRef::Ir(m));
        if v.is_abstract() || v.is_native() {
            return Ok(());
        }

        let num_params = v.num_params();

        let qname = self.c.ns.ir.slot(m).qname.clone();
        self.loc = Some(Location::from_string(&qname));
        let bi = self.block_index();
        let code_addr = self.c.ns.ir.method(m).code_addr;
        self.c.ns.ir.addr_mut(code_addr).block_index = bi;
        self.code.u1(num_params);
        let max_locals = self.c.ns.ir.method(m).max_locals;
        self.code.u1(max_locals);
        if self.image.debug {
            self.pad_arg(2);
            self.code.u1(SCode::MetaSlot);
            let x = self.const_pool.qname_slot(&self.c.ns, SlotRef::Ir(m));
            self.add_block_index(AddrRef::Const(x));
        }
        if let Some(mut ops) = self.c.ns.ir.method_mut(m).code.take() {
            let r = self.ops(&mut ops);
            self.c.ns.ir.method_mut(m).code = Some(ops);
            r?;
        }
        self.block_align();
        self.loc = Some(Location::from_string("ImageGen"));
        Ok(())
    }

    fn ops(&mut self, ops: &mut [IrOp]) -> CResult<()> {
        // keep redoing the generation until we get
        // all our farjmps right (typically this should
        // be no more than twice unless we hit a really
        // weird boundary condition)
        let start = self.code.size;
        let orig_backpatch = self.backpatch.len();
        loop {
            // write all the ops
            for op in ops.iter_mut() {
                self.op(op)?;
            }

            // map jump indices to offsets and check if we
            // we need to redo the loop with far jumps
            let mut redo = false;
            for i in 0..ops.len() {
                if ops[i].is_jump() {
                    redo |= self.patch_jump(ops, i)?;
                }
            }

            // either done or start over
            if !redo {
                break;
            }
            self.code.pos = start;
            self.code.size = start;
            self.backpatch.truncate(orig_backpatch);
        }

        // backpatch switches
        for i in 0..ops.len() {
            if ops[i].opcode == SCode::Switch {
                self.patch_switch(ops, i)?;
            }
        }
        Ok(())
    }

    fn patch_jump(&mut self, ops: &mut [IrOp], jump: usize) -> CResult<bool> {
        // get target operation
        let index = ops[jump].arg_to_int()?;
        let target = self.jump_target(ops, index)?;

        // calculate jump offset (based on jump opcode pos)
        let off = self.jump_offset(&ops[jump], &ops[target])?;
        let op = &mut ops[jump];

        // if already a far jump, then patch it and we are done
        if op.arg_type() == SCode::jmpfarArg {
            self.code.s2_at(op.pos as usize + 1, off);
            return Ok(false);
        }

        // check if this needs to become a far jump
        if off < i8::MIN as i32 || off > i8::MAX as i32 {
            op.opcode = match op.opcode {
                SCode::Jump => SCode::JumpFar,
                SCode::JumpNonZero => SCode::JumpFarNonZero,
                SCode::JumpZero => SCode::JumpFarZero,
                SCode::Foreach => SCode::ForeachFar,
                SCode::JumpIntEq => SCode::JumpFarIntEq,
                SCode::JumpIntNotEq => SCode::JumpFarIntNotEq,
                SCode::JumpIntGt => SCode::JumpFarIntGt,
                SCode::JumpIntGtEq => SCode::JumpFarIntGtEq,
                SCode::JumpIntLt => SCode::JumpFarIntLt,
                SCode::JumpIntLtEq => SCode::JumpFarIntLtEq,
                _ => throw("java.lang.IllegalStateException", format!("missing jmp to jmpfar {}", op)),
            };
            return Ok(true);
        }

        // write near jump
        self.code.s1_at(op.pos as usize + 1, off);
        Ok(false)
    }

    fn patch_switch(&mut self, ops: &[IrOp], switch_op: usize) -> CResult<()> {
        let arg = ops[switch_op].arg.clone().unwrap_or_else(|| throw("java.lang.NullPointerException", "arg"));
        let tokens = text_util::split(&arg, ',');
        for (i, tok) in tokens.iter().enumerate() {
            let target = self.jump_target(ops, java::parse_int(tok)?)?;
            let off = self.jump_offset(&ops[switch_op], &ops[target])?;
            self.code.s2_at(ops[switch_op].pos as usize + 3 + i * 2, off);
        }
        Ok(())
    }

    fn jump_target(&mut self, ops: &[IrOp], index: i32) -> CResult<usize> {
        if index < 0 || index as usize >= ops.len() {
            return Err(self.err(&format!("Invalid jump index {}", index)));
        }
        Ok(index as usize)
    }

    fn jump_offset(&mut self, jump: &IrOp, target: &IrOp) -> CResult<i32> {
        // calculate jump offset (based on jump opcode pos)
        let off = target.pos.wrapping_sub(jump.pos);

        // check that jump fits in signed 16 bit
        if off < i16::MIN as i32 || off > i16::MAX as i32 {
            return Err(self.err("Jump too far"));
        }

        Ok(off)
    }

    fn op(&mut self, op: &mut IrOp) -> CResult<()> {
        let align = self.arg_alignment(op);
        self.pad_arg(align); // nop padding so that args are aligned
        op.pos = self.code.size as i32; // save position of operation
        if op.is_field_op() {
            self.field_op(op)?; // handle field opcodes specially
        } else if op.opcode == SCode::CallVirtual {
            self.call_virtual(op);
        } else if op.opcode == SCode::CallNative || op.opcode == SCode::CallNativeWide || op.opcode == SCode::CallNativeVoid {
            self.call_native(op);
        } else if op.opcode == SCode::Switch {
            self.switch_op(op);
        } else if op.opcode == SCode::LoadArrayLiteral {
            // array literals use an internal bytecode which actually
            // gets written as LoadBuf (to maintain compatibility with
            // older SVMs); but effectively all we are doing is loading
            // a pointer to the code section which is exactly what the
            // LoadBuf opcode does
            self.code.u1(SCode::LoadBuf);
            self.op_arg(op)?;
        } else if op.opcode == SCode::LoadSlotId {
            // LoadSlotId qname
            // Optimize as constant integer load
            let arg = op.arg.clone().unwrap_or_else(|| throw("java.lang.NullPointerException", "arg"));
            let slot = match self.c.ns.resolve_slot(&arg, false)? {
                Some(SlotRef::Ir(s)) => s,
                Some(SlotRef::Def(_)) => throw("java.lang.ClassCastException", "sedonac.ast.SlotDef cannot be cast to sedonac.ir.IrSlot"),
                None => throw("java.lang.NullPointerException", arg),
            };
            let id = self.c.ns.ir.slot(slot).id;
            match id {
                0 => self.code.u1(SCode::LoadI0),
                1 => self.code.u1(SCode::LoadI1),
                2 => self.code.u1(SCode::LoadI2),
                3 => self.code.u1(SCode::LoadI3),
                4 => self.code.u1(SCode::LoadI4),
                5 => self.code.u1(SCode::LoadI5),
                _ => {
                    self.code.u1(SCode::LoadIntU1);
                    self.code.u1(id);
                }
            }
        } else {
            self.code.u1(op.opcode); // write opcode
            self.op_arg(op)?; // argument
        }
        Ok(())
    }

    fn arg_ir_slot(op: &IrOp) -> IrSlotId {
        match op.arg_to_slot() {
            Some(SlotRef::Ir(s)) => s,
            Some(SlotRef::Def(_)) => throw("java.lang.ClassCastException", "sedonac.ast.SlotDef cannot be cast to sedonac.ir.IrSlot"),
            None => throw("java.lang.NullPointerException", "resolvedArg"),
        }
    }

    fn op_arg(&mut self, op: &IrOp) -> CResult<()> {
        match op.arg_type() {
            SCode::noArg => {}
            SCode::u1Arg => self.code.u1(op.arg_to_int()?),
            SCode::u2Arg => self.code.u2(op.arg_to_int()?),
            SCode::s4Arg => self.code.i4(op.arg_to_int()?),
            SCode::intArg => {
                let x = self.const_pool.to_int(op.arg_to_int()?);
                self.add_block_index(AddrRef::Const(x));
            }
            SCode::longArg => {
                let x = self.const_pool.to_long(op.arg_to_long()?);
                self.add_block_index(AddrRef::Const(x));
            }
            SCode::floatArg => {
                let x = self.const_pool.to_float(op.arg_to_float()?);
                self.add_block_index(AddrRef::Const(x));
            }
            SCode::doubleArg => {
                let x = self.const_pool.to_double(op.arg_to_double()?);
                self.add_block_index(AddrRef::Const(x));
            }
            SCode::strArg => {
                let x = self.const_pool.string(&op.arg_to_str()?);
                self.add_block_index(AddrRef::Const(x));
            }
            SCode::bufArg => {
                let x = self.const_pool.buf(&op.arg_to_buf()?);
                self.add_block_index(AddrRef::Const(x));
            }
            SCode::arrayArg => {
                let lit = op.arg_to_literal().unwrap_or_else(|| throw("java.lang.NullPointerException", "resolvedArg"));
                let x = self.const_pool.array(&self.c.ns, lit);
                self.add_block_index(AddrRef::Const(x));
            }
            SCode::methodArg => {
                let m = Self::arg_ir_slot(op);
                let addr = self.c.ns.ir.method(m).code_addr;
                self.add_block_index(AddrRef::Impl(addr));
            }
            SCode::jmpArg => self.code.s1(0xff),
            SCode::jmpfarArg => self.code.s2(0xffff),
            SCode::slotArg => {
                let s = Self::arg_ir_slot(op);
                let reflect = self.c.ns.ir.slot(s).reflect;
                self.add_block_index(AddrRef::Impl(reflect));
            }
            SCode::typeArg => {
                let t = op.arg_to_type().unwrap_or_else(|| throw("java.lang.NullPointerException", "resolvedArg"));
                if op.opcode == SCode::InitVirt {
                    match t {
                        TypeRef::Ir(t) => self.add_block_index(AddrRef::VTable(t)),
                        _ => throw("java.lang.ClassCastException", "cannot be cast to sedonac.ir.IrType"),
                    }
                } else {
                    self.add_type_block_index(t);
                }
            }
            _ => throw("java.lang.IllegalStateException", SCode::name(op.opcode)),
        }
        Ok(())
    }

    fn arg_alignment(&self, op: &IrOp) -> i32 {
        match op.arg_type() {
            SCode::noArg => 0,
            SCode::u1Arg => 0,
            SCode::u2Arg => 2,
            SCode::s4Arg => 4,
            SCode::intArg => 2,
            SCode::longArg => 2,
            SCode::floatArg => 2,
            SCode::doubleArg => 2,
            SCode::strArg => 2,
            SCode::bufArg => 2,
            SCode::fieldArg => self.c.ns.ir.slot(Self::arg_ir_slot(op)).offset_width(),
            SCode::methodArg => 0, // methods block indices not aligned
            SCode::slotArg => 2,   // const ref to slot literal
            SCode::typeArg => 2,   // const ref to type literal (or vtable)
            SCode::jmpArg => 0,
            SCode::jmpfarArg => 2,
            SCode::switchArg => 2,
            SCode::arrayArg => 2, // const ref to literal in code section
            _ => throw("java.lang.IllegalStateException", SCode::name(op.opcode)),
        }
    }

    fn pad_arg(&mut self, arg_alignment: i32) {
        if arg_alignment < 2 {
            return;
        }

        // pad such that once we add the a one byte opcode the
        // argument will be aligned on the specified byte boundary
        let a = arg_alignment as usize;
        let len = self.code.size + 1;
        let rem = len % a;
        if rem == 0 {
            return;
        }
        self.code.pad(a - rem);
        if (self.code.size + 1) % a != 0 {
            illegal_state();
        }
    }

    fn call_virtual(&mut self, op: &IrOp) {
        let m = Self::arg_ir_slot(op);
        let vindex = self.c.ns.ir.method(m).vindex;
        if vindex < 0 {
            throw("java.lang.IllegalStateException", format!("Method not assigned vindex: {}", self.c.ns.ir.slot(m).qname));
        }
        let num_params = self.c.ns.s(SlotRef::Ir(m)).num_params();
        self.code.u1(op.opcode);
        self.code.u2_check(vindex, false);
        self.code.u1(num_params);
    }

    fn call_native(&mut self, op: &IrOp) {
        let m = Self::arg_ir_slot(op);
        let (kit_id, method_id) = match &self.c.ns.ir.method(m).native_id {
            Some(id) => (id.kit_id, id.method_id),
            None => throw("java.lang.IllegalStateException", format!("Method not assigned native id: {}", self.c.ns.ir.slot(m).qname)),
        };
        let num_params = self.c.ns.s(SlotRef::Ir(m)).num_params();
        self.code.u1(op.opcode);
        self.code.u1(kit_id);
        self.code.u1(method_id);
        self.code.u1(num_params);
    }

    fn field_op(&mut self, op: &IrOp) -> CResult<()> {
        let f = Self::arg_ir_slot(op);
        let slot = self.c.ns.ir.slot(f);
        let width = slot.offset_width();
        let field = self.c.ns.ir.field(f);
        let offset = field.offset;
        let storage = field.storage;
        let qname = slot.qname.clone();

        // const static is written as block index
        if op.opcode == SCode::LoadConstStatic {
            self.code.u1(op.opcode);
            self.add_block_index(AddrRef::Impl(storage));
            return Ok(());
        }

        // sanity checking
        if offset < 0 {
            return Err(self.err(&format!("Field offset not set: {}", qname)));
        }

        // sanity check that IR used a field u1 opcode
        match op.opcode {
            SCode::Load8BitFieldU1
            | SCode::Store8BitFieldU1
            | SCode::Load16BitFieldU1
            | SCode::Store16BitFieldU1
            | SCode::Load32BitFieldU1
            | SCode::Store32BitFieldU1
            | SCode::Load64BitFieldU1
            | SCode::Store64BitFieldU1
            | SCode::LoadRefFieldU1
            | SCode::StoreRefFieldU1
            | SCode::LoadConstFieldU1
            | SCode::LoadInlineFieldU1
            | SCode::LoadDataInlineFieldU1
            | SCode::LoadParam0InlineFieldU1 => {}
            _ => {
                let loc = format!("{} {}", qname, SCode::name(op.opcode));
                return Err(self.c.err_str("Invalid field opcode used for IR", &loc).into());
            }
        }

        // switch to a bigger opcode based on width taking
        // advantage that U1, U2, and U4 opcodes are contiguous
        if width == 1 {
            self.code.u1(op.opcode);
            self.code.u1(offset);
        } else if width == 2 {
            self.code.u1(op.opcode + 1);
            if self.code.size % 2 != 0 {
                illegal_state();
            }
            self.code.u2(offset);
        } else {
            // there isn't a U4 version of LoadConst
            if op.opcode == SCode::LoadConstFieldU1 {
                throw("java.lang.IllegalStateException", format!("Const field too wide: {}", qname));
            }

            self.code.u1(op.opcode + 2);
            if self.code.size % 4 != 0 {
                illegal_state();
            }
            self.code.i4(offset);
        }
        Ok(())
    }

    fn switch_op(&mut self, op: &IrOp) {
        let arg = op.arg.clone().unwrap_or_else(|| throw("java.lang.NullPointerException", "arg"));
        let num = text_util::split(&arg, ',').len();

        self.code.u1(op.opcode);
        self.code.u2(num as i32);
        for _ in 0..num {
            self.code.s2(0xffff);
        }
    }

    ////////////////////////////////////////////////////////////////
    // Tests
    ////////////////////////////////////////////////////////////////

    fn tests(&mut self) {
        // set tests table block index to current location
        self.code.align(2);
        if self.image.test {
            let bi = self.block_index();
            self.code.u2_at(18, bi);
        } else {
            self.code.u2_at(18, 0);
            return;
        }

        // write out tests table
        let test_methods = self.c.test_methods.clone();
        self.code.u2(test_methods.len() as i32);
        for m in test_methods {
            let x = self.const_pool.qname_slot(&self.c.ns, SlotRef::Ir(m));
            self.add_block_index(AddrRef::Const(x));
            let addr = self.c.ns.ir.method(m).code_addr;
            self.add_block_index(AddrRef::Impl(addr));
        }
        self.block_align();
    }

    ////////////////////////////////////////////////////////////////
    // Backpatch
    ////////////////////////////////////////////////////////////////

    fn backpatch_(&mut self) -> CResult<()> {
        // the linked list is newest first
        for i in (0..self.backpatch.len()).rev() {
            let bp = self.backpatch[i].clone();
            let bi = self.get_block_index(bp.ir);
            if bi == 0 {
                let s = self.addr_to_string(bp.ir);
                return Err(self.err(&format!("Attempt to back patch IR with no block index: {}", s)));
            }

            let align = self.align_block_index(bp.ir);
            self.code.u2_at_check(bp.off, bi, align);
        }
        Ok(())
    }

    fn finish(&mut self) {
        let size = self.code.size as i32;
        self.code.i4_at(8, size);
        self.image.code = Some(self.code.trim());
    }

    ////////////////////////////////////////////////////////////////
    // Utils
    ////////////////////////////////////////////////////////////////

    /// `blockIndex()`
    pub fn block_index(&self) -> i32 {
        block_index(&self.code, self.image.block_size)
    }

    /// `blockAlign()`
    pub fn block_align(&mut self) {
        block_align(&mut self.code, self.image.block_size);
    }

    /// `err(String msg)`: overridden to report at the current location.
    fn err(&mut self, msg: &str) -> CompilerError {
        let loc = self.loc.clone();
        self.c.err_loc(msg, loc).into()
    }

    /// `IrAddressable.getBlockIndex()`
    fn get_block_index(&self, ir: AddrRef) -> i32 {
        let ns = &self.c.ns;
        match ir {
            AddrRef::Kit(k) => ns.ir.kit(k).block_index,
            AddrRef::Type(t) => ns.ir.type_(t).block_index,
            AddrRef::Primitive(i) => self.flat().primitives[i].block_index,
            AddrRef::VTable(t) => match &ns.ir.type_(t).vtable {
                Some(v) => v.block_index,
                None => throw("java.lang.NullPointerException", "vtable"),
            },
            AddrRef::Impl(a) => ns.ir.addr(a).block_index,
            AddrRef::Const(i) => self.const_pool.block_index_of(i),
        }
    }

    /// `IrAddressable.alignBlockIndex()`
    fn align_block_index(&self, ir: AddrRef) -> bool {
        match ir {
            AddrRef::Impl(a) => self.c.ns.ir.addr(a).align,
            _ => true,
        }
    }

    /// `toString()` of an addressable (only for the backpatch error).
    fn addr_to_string(&self, ir: AddrRef) -> String {
        let ns = &self.c.ns;
        match ir {
            AddrRef::Kit(k) => ns.ir.kit(k).name.clone(),
            AddrRef::Type(t) => ns.ir.type_(t).qname.clone(),
            AddrRef::Primitive(i) => self.flat().primitives[i].to_java_string(ns),
            AddrRef::VTable(_) => "sedonac.ir.IrVTable".to_string(),
            AddrRef::Impl(a) => ns.ir.addr(a).to_string(),
            AddrRef::Const(_) => "sedonac.gen.ConstPool$IrConst".to_string(),
        }
    }

    fn add_block_index(&mut self, ir: AddrRef) {
        // create backpatch record
        let bp = Backpatch { off: self.code.size, ir };

        // add to link list
        self.backpatch.push(bp);

        // leave two byte space for block index to backpatch later
        let align = self.align_block_index(ir);
        self.code.u2_check(0xffff, align);
    }

    /// `addTypeBlockIndex(type)`
    pub fn add_type_block_index(&mut self, ty: TypeRef) {
        match ty {
            TypeRef::Ir(t) => self.add_block_index(AddrRef::Type(t)),
            TypeRef::Primitive(_) => {
                let id = self.c.ns.t(ty).id();
                self.add_block_index(AddrRef::Primitive(id as usize));
            }
            _ => throw("java.lang.ClassCastException", format!("{} cannot be cast to sedonac.namespace.PrimitiveType", self.c.ns.t(ty))),
        }
    }
}
