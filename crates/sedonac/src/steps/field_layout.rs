//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   14 Mar 07  Brian Frank  Creation
//

//! Port of `sedonac.steps.FieldLayout`.

use crate::compiler::Compiler;
use crate::compiler_exception::CResult;
use crate::compiler_step::{CompilerStep, StepState};
use crate::ast::ExprKind;
use crate::ir::{IrSlotId, IrTypeId};
use crate::location::Location;
use crate::namespace::{illegal_state, throw, type_util, SlotRef};
use crate::util::java_sort;
use sedona::util::java_hash_map::JavaHashMap;
use sedona::util::{java, text_util};
use std::cmp::Ordering;
use std::collections::HashSet;

/// FieldLayout walks a set of fields and lays them out in memory
/// by assigning an offset from a base pointer taking into account
/// alignment.
///
/// Used by both pipelines: the image compile lays out every type of the image, the kit
/// compile also lays out the types of the kit being assembled (`compiler.ir`).  The
/// results are `IrType.sizeof`, `IrField.offset` and `compiler.dataSize`.
pub struct FieldLayout<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
    loc: Option<Location>,
    /// list of types to process
    types: Vec<IrTypeId>,
    /// map of qname to types being processed (only looked up)
    processing: HashSet<String>,
    /// map of qname to types left to process
    todo: JavaHashMap<IrTypeId>,
    /// size of pointer in bytes
    ref_size: i32,
}

impl<'a> FieldLayout<'a> {
    pub fn new(c: &'a mut Compiler) -> FieldLayout<'a> {
        let ref_size = c.image.as_ref().map_or(4, |i| i.ref_size);
        FieldLayout { c, step: StepState::default(), loc: None, types: Vec::new(), processing: HashSet::new(), todo: JavaHashMap::default(), ref_size }
    }
}

impl CompilerStep for FieldLayout<'_> {
    fn run(&mut self) -> CResult<()> {
        self.c.log.debug("  FieldLayout");
        self.find_ir_types();
        self.layout_instance_fields()?;
        self.layout_static_fields()?;
        if self.c.dump_layout {
            self.dump();
        }
        self.c.quit_if_errors()
    }
}

impl FieldLayout<'_> {
    ////////////////////////////////////////////////////////////////
    // Find Ir Types
    ////////////////////////////////////////////////////////////////

    fn find_ir_types(&mut self) {
        self.todo = JavaHashMap::default();

        // create a todo list which includes all the types
        let flat_types = self.c.flat.as_ref().map(|f| f.types.clone()).unwrap_or_default();
        for t in flat_types {
            let qname = self.c.ns.ir.type_(t).qname.clone();
            self.todo.put(&qname, t);
        }

        // if assembling an AST, then include that too
        if let Some(ir) = self.c.ir {
            for t in self.c.ns.ir.kit(ir).types.clone() {
                let qname = self.c.ns.ir.type_(t).qname.clone();
                self.todo.put(&qname, t);
            }
        }

        // flatten todo list
        self.types = self.todo.iter().map(|(_, t)| *t).collect();
    }

    ////////////////////////////////////////////////////////////////
    // Instance Fields
    ////////////////////////////////////////////////////////////////

    fn layout_instance_fields(&mut self) -> CResult<()> {
        self.processing = HashSet::new();

        // process each type
        for t in self.types.clone() {
            self.layout_type_instance_fields(t);
        }
        self.c.quit_if_errors()?;

        // verify we processed all the types
        for t in &self.types {
            if self.c.ns.ir.type_(*t).sizeof < 0 {
                illegal_state();
            }
        }
        Ok(())
    }

    fn layout_type_instance_fields(&mut self, t: IrTypeId) {
        // check that this type is still in the todo
        // list, otherwise we've already processed it
        let qname = self.c.ns.ir.type_(t).qname.clone();
        if !self.todo.contains_key(&qname) {
            return;
        }

        // check if this guy is in the processing queue,
        // in which case we have cyclic inlining
        if self.processing.contains(&qname) {
            let loc = self.loc.clone();
            self.c.err_loc(&format!("Cyclic inline field in '{}'", qname), loc);
            return;
        }
        self.processing.insert(qname.clone());

        // layout the fields
        self.loc = Some(Location::from_string(&qname));

        // compute starting offset for instance fields which are always
        // laid out after their base class's fields (or the vtable)
        let mut off = 0;
        if let Some(base) = self.c.ns.ir.type_(t).base {
            // check if we need to recursive layout the base class
            if self.c.ns.t(base).sizeof() < 0 {
                let ir = type_util::ir(&self.c.ns, Some(base)).unwrap_or_else(|| unreachable!());
                self.layout_type_instance_fields(ir);
            }

            // optimize for virtual which will have sizeof 4,
            // but only needs two bytes to vtable (this optimization
            // for base classes with padding should be more generic)
            if self.c.ns.t(base).is_virtual() {
                off += 2;
            } else {
                off = self.c.ns.t(base).sizeof();
            }
        }
        if off < 0 {
            throw("java.lang.IllegalStateException", &qname);
        }

        // layout the fields
        let fields = self.c.ns.ir_instance_fields(t);
        let size = self.layout_fields(off, &fields);
        self.c.ns.ir.type_mut(t).sizeof = size;

        // now that is has been processed, removed it the
        // todo and processing maps
        self.processing.remove(&qname);
        self.todo.remove(&qname);
    }

    ////////////////////////////////////////////////////////////////
    // Static Fields
    ////////////////////////////////////////////////////////////////

    fn layout_static_fields(&mut self) -> CResult<()> {
        let fields = self.c.flat.as_ref().map(|f| f.static_fields.clone()).unwrap_or_default();
        let data_size = self.layout_fields(0, &fields);
        if data_size < 0 {
            // CompilerSupport.err(String): no location
            return Err(self.c.err("Data size could not be computed").into());
        }
        self.c.data_size = data_size;
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // Utils
    ////////////////////////////////////////////////////////////////

    fn offset(&self, f: IrSlotId) -> i32 {
        self.c.ns.ir.field(f).offset
    }

    fn set_offset(&mut self, f: IrSlotId, off: i32) {
        self.c.ns.ir.field_mut(f).offset = off;
    }

    fn layout_fields(&mut self, mut off: i32, fields: &[IrSlotId]) -> i32 {
        // layout 1, 2, then 4 bytes fields; putting the smaller fields
        // first ensures that maximize access to the first 255 bytes which
        // use the more compact opcodes (we pad everything out to 4 bytes
        // no matter what anyways)

        // one byte fields
        off = self.layout_fields_of_size(fields, off, 1);

        // two byte fields
        while off % 2 != 0 {
            off += 1;
        }
        off = self.layout_fields_of_size(fields, off, 2);

        // four byte fields (includes 8 byte fields too)
        while off % 4 != 0 {
            off += 1;
        }
        off = self.layout_fields_of_size(fields, off, 4);

        // anything left over is odd sized inlines
        let mut unsized_array: Option<IrSlotId> = None;
        for &f in fields {
            // skip fields already assigned an offset
            if self.offset(f) != -1 {
                continue;
            }
            let fq = self.c.ns.ir.slot(f).qname.clone();
            self.loc = Some(Location::from_string(&fq));

            // we should never reach this point unless an inline field
            let fv = self.c.ns.s(SlotRef::Ir(f));
            if !fv.is_inline() {
                throw("java.lang.IllegalStateException", &fq);
            }

            // if const field, then everything is laid out by
            // the compiler - just mark the field's offset at the
            // end of the fixed sized slots
            if fv.is_const() {
                self.set_offset(f, off);
                continue;
            }

            // if this an unsized array, then we will lay
            // it out last after this for loop
            if self.c.ns.ir.field(f).ctor_length_param >= 0 {
                if unsized_array.is_some() {
                    throw("java.lang.IllegalStateException", format!("More than one unsized array? {}", fq));
                }
                unsized_array = Some(f);
                continue;
            }

            // check if we need to recurse and layout the type
            // of this field before we proceed (for arrays we
            // check the of type)
            let ty = self.c.ns.ir.field(f).ty;
            let array_init = self.c.ns.ir.field(f).array_init;
            let is_ref_array = self.c.ns.t(ty).is_array() && self.c.ns.t(self.c.ns.t(ty).array_of()).is_ref();
            let mut recurse = Some(ty);
            if is_ref_array {
                if array_init {
                    recurse = Some(self.c.ns.t(ty).array_of());
                } else {
                    recurse = None; // don't need size, just refs
                }
            }

            // if the field type hasn't been laid out yet
            if let Some(recurse) = recurse {
                if self.c.ns.t(recurse).sizeof() < 0 {
                    // try to lay it out now
                    let ir = type_util::ir(&self.c.ns, Some(recurse)).unwrap_or_else(|| unreachable!());
                    self.layout_type_instance_fields(ir);

                    // if we detect a cyclic inline then just bail
                    if self.c.ns.t(recurse).sizeof() < 0 {
                        return -1;
                    }
                }
            }

            // compute size
            let size = if is_ref_array {
                // size to fit n references/pointers
                let ns = &self.c.ns;
                let of = ns.t(ty).array_of();
                let len = match ns.t(ty).array_length() {
                    Some(len) => ns.len_val(len),
                    None => throw("java.lang.NullPointerException", "arrayLength"),
                };
                let mut size = len.wrapping_mul(self.ref_size);

                // if {...} initializer, also size to fit n instances
                if array_init {
                    size = size.wrapping_add(len.wrapping_mul(ns.t(of).sizeof()));
                }
                size
            }
            // handle inline non-array instances
            else {
                // size to fit one instance; if ctor args provided then
                // we might need to compute a dynamic size
                if self.c.ns.ir.field(f).ctor_length_arg.is_some() {
                    self.calc_dynamic_size(f)
                } else {
                    self.c.ns.t(ty).sizeof()
                }
            };

            // sanity
            if size < 0 {
                illegal_state();
            }

            // everything should be started at 4-byte alignment
            if off % 4 != 0 {
                illegal_state();
            }

            // inline enough memory to whole an instance of the type
            self.set_offset(f, off);
            off = off.wrapping_add(size);
            while off % 4 != 0 {
                off += 1;
            }
        }

        // if there is an unsized array, it is always
        // laid out last in the memory
        if let Some(f) = unsized_array {
            self.set_offset(f, off);
        }

        // everything is sized in multiples of 4 for alignment
        if off % 4 != 0 {
            illegal_state();
        }

        // return size of fields
        off
    }

    fn layout_fields_of_size(&mut self, fields: &[IrSlotId], mut off: i32, sizeof: i32) -> i32 {
        if off % sizeof != 0 {
            illegal_state();
        }
        for &f in fields {
            let ns = &self.c.ns;
            let fv = ns.s(SlotRef::Ir(f));
            let ty = ns.t(ns.ir.field(f).ty);
            let mut off_incr = sizeof;

            let size_match = if ty.is_primitive() {
                if ty.sizeof() == 8 {
                    off_incr = 8;
                    sizeof == 4 // align long/double on 4 byte boundaries
                } else {
                    ty.sizeof() == sizeof
                }
            } else if fv.is_const() && !fv.is_inline() {
                // const instance fields are 2 byte block index
                sizeof == 2
            } else {
                sizeof == self.ref_size && !fv.is_inline()
            };

            if size_match {
                self.set_offset(f, off);
                off += off_incr;
            }
        }
        off
    }

    fn calc_dynamic_size(&self, field: IrSlotId) -> i32 {
        let ns = &self.c.ns;
        let f = ns.ir.field(field);

        // this code is run in a scenerio like this:
        //   inline Buf(5) buf

        // get the length argument we are passing to the constructor
        let arg = f.ctor_length_arg.unwrap_or_else(|| unreachable!());
        let len = match &ns.ast.expr(arg).kind {
            ExprKind::Literal { .. } => ns.ast.expr(arg).as_int(),
            ExprKind::Field { field: fs, .. } => {
                let define = ns.s(*fs).define().unwrap_or_else(|| throw("java.lang.NullPointerException", "define"));
                ns.ast.expr(define).as_int()
            }
            _ => throw("java.lang.ClassCastException", format!("{} cannot be cast to sedonac.ast.Expr$Field", ns.ast.expr(arg).kind.class_name())),
        };

        // this is the base size of the field's instance
        let base_size = ns.t(f.ty).sizeof();

        // this is the unsized field within the field's instance
        // we are dynamically sizing via the ctor argument
        let unsized_field = type_util::get_unsized_array_field(ns, f.ty).unwrap_or_else(|| throw("java.lang.NullPointerException", "unsizedField"));
        let unsized_of = ns.t(ns.s(unsized_field).type_()).array_of();

        // get the width of a single item in that unsized array
        let unsized_of_size = if ns.t(unsized_of).is_ref() { self.ref_size } else { ns.t(unsized_of).sizeof() };

        // the total instance size if the base size, plus the
        // memory to store len items in the instance's unsized array
        base_size.wrapping_add(unsized_of_size.wrapping_mul(len))
    }

    ////////////////////////////////////////////////////////////////
    // Dump
    ////////////////////////////////////////////////////////////////

    fn dump(&mut self) {
        out_println!("==== FieldLayout =====");

        let mut types = self.types.clone();
        {
            let ns = &self.c.ns;
            types.sort_by(|a, b| java::compare_to(&ns.ir.type_(*a).qname, &ns.ir.type_(*b).qname));
        }
        for t in types {
            let mut ifields = self.c.ns.ir_instance_fields(t);
            if ifields.is_empty() {
                continue;
            }
            let ty = self.c.ns.ir.type_(t);
            out_println!("  --- {} [sizeof {}] ---", ty.qname, ty.sizeof);
            self.dump_fields(&mut ifields);
        }

        out_println!("  --- static fields [dataSize {}] ---", self.c.data_size);
        // sorts flat.staticFields in place
        let mut statics = self.c.flat.as_ref().map(|f| f.static_fields.clone()).unwrap_or_default();
        self.dump_fields(&mut statics);
        if let Some(flat) = self.c.flat.as_mut() {
            flat.static_fields = statics;
        }
        out_println!("  ---------------------");
    }

    fn dump_fields(&self, fields: &mut [IrSlotId]) {
        let ns = &self.c.ns;
        // the comparator never returns 0 (inconsistent for equal offsets), so the
        // permutation is TimSort's
        let r = java_sort::sort_by(fields, |a, b| if ns.ir.field(*a).offset > ns.ir.field(*b).offset { Ordering::Greater } else { Ordering::Less });
        if let Err(e) = r {
            crate::ast::expr::rethrow(e);
        }

        for f in fields.iter() {
            let s = ns.ir.slot(*f);
            out_println!("    {}{}", text_util::pad(&format!("{}: ", ns.ir.field(*f).offset), 5), s.qname);
        }
    }
}
