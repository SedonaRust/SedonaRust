//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   14 Mar 07  Brian Frank  Creation
//

//! Port of `sedonac.ir.IrFlat`: flat lists of all the kits, types and slots of an image
//! compile.
//!
//! Array aliasing in Java that the `Vec` copies here drop, and that the port must restore
//! by writing back:
//! * `flat.kits` *is* `compiler.kits` (and `ImageGen.kits`): `Schema.sortKits(flat.kits)`
//!   in `ImageGen` reorders all of them, so after sorting `flat.kits` assign the result
//!   to `compiler.kits` and `ImageGen.kits` too;
//! * `ImageGen.logs` sorts `flat.logDefines` in place, `FieldLayout.dumpFields` (only with
//!   `-layout`) sorts `flat.staticFields` in place, and `OrderStaticInits` sorts
//!   `flat.staticInits` in place: sort the `IrFlat` field itself, not a copy.

use super::{IrKitId, IrPrimitive, IrSlotId, IrTypeId};
use crate::namespace::{throw, ArrayLen, Namespace, SlotRef, TypeRef};

/// `sedonac.ir.IrFlat`
#[derive(Debug, Clone, Default)]
pub struct IrFlat {
    // kits
    pub kits: Vec<IrKitId>,

    // types
    pub primitives: Vec<IrPrimitive>,
    /// doesn't include primitives
    pub types: Vec<IrTypeId>,
    /// doesn't include primitives
    pub reflective_types: Vec<IrTypeId>,
    pub virt_types: Vec<IrTypeId>,
    pub comp_types: Vec<IrTypeId>,

    // slots
    pub reflective_slots: Vec<IrSlotId>,

    // fields
    pub fields: Vec<IrSlotId>,
    /// does not include defines, or consts
    pub static_fields: Vec<IrSlotId>,
    pub log_defines: Vec<IrSlotId>,

    // methods
    pub methods: Vec<IrSlotId>,
    pub static_inits: Vec<IrSlotId>,
}

impl IrFlat {
    /// `new IrFlat(ns, kits)`
    pub fn new(ns: &Namespace, kits: &[IrKitId]) -> IrFlat {
        // primitive types
        let primitives: Vec<IrPrimitive> = ns.primitive_types().iter().map(|t| IrPrimitive::new(*t)).collect();
        for (i, p) in primitives.iter().enumerate() {
            if ns.t(p.ty).id() != i as i32 {
                throw("java.lang.IllegalStateException", "IrFlat primitives");
            }
        }

        // kits and types
        let mut types = Vec::new();
        for k in kits {
            types.extend(ns.ir.kit(*k).types.iter().copied());
        }

        IrFlat { kits: kits.to_vec(), primitives, types, ..IrFlat::default() }
    }

    /// `preResolve()`: collect fields, static fields, methods, static inits and reflective
    /// slots.
    pub fn pre_resolve(&mut self, ns: &Namespace) {
        let mut fields = Vec::new();
        let mut static_fields = Vec::new();
        let mut methods = Vec::new();
        let mut static_inits = Vec::new();
        let mut reflective_slots = Vec::new();

        for t in &self.types {
            for slot in &ns.ir.type_(*t).declared {
                let slot = *slot;
                let v = ns.s(SlotRef::Ir(slot));
                if v.is_property() || v.is_action() {
                    reflective_slots.push(slot);
                }

                if v.is_method() {
                    methods.push(slot);
                    if v.is_static_init() {
                        static_inits.push(slot);
                    }
                } else {
                    fields.push(slot);
                    if v.is_static() && !v.is_define() && !v.is_const() {
                        static_fields.push(slot);
                    }
                }
            }
        }

        self.fields = fields;
        self.static_fields = static_fields;
        self.methods = methods;
        self.static_inits = static_inits;
        self.reflective_slots = reflective_slots;
    }

    /// `postResolve()`: collect component / virtual / reflective types and log defines, and
    /// size `sys::Sys.logLevels` (mutates that field's `ArrayType`).
    pub fn post_resolve(&mut self, ns: &mut Namespace) {
        let mut comp_types = Vec::new();
        let mut virt_types = Vec::new();
        let mut reflective_types = Vec::new();
        let mut log_defines = Vec::new();

        for t in &self.types {
            let tv = ns.t(TypeRef::Ir(*t));
            if tv.isa_component() {
                comp_types.push(*t);
            }
            if tv.isa_virtual() {
                virt_types.push(*t);
            }
            if tv.is_reflective() {
                reflective_types.push(*t);
            }

            for slot in &ns.ir.type_(*t).declared {
                let v = ns.s(SlotRef::Ir(*slot));
                if v.is_field() && v.is_define() && ns.t(v.type_()).is_log() {
                    log_defines.push(*slot);
                }
            }
        }

        self.comp_types = comp_types;
        self.virt_types = virt_types;
        self.reflective_types = reflective_types;
        self.log_defines = log_defines;

        for f in &self.fields {
            if ns.ir.slot(*f).qname == "sys::Sys.logLevels" {
                let len = ns.new_array_len(ArrayLen::Literal(self.log_defines.len() as i32));
                match ns.ir.field(*f).ty {
                    TypeRef::Array(a) => ns.array_mut(a).len = Some(len),
                    _ => throw("java.lang.ClassCastException", "sys::Sys.logLevels is not an ArrayType"),
                }
                break;
            }
        }
    }

    /// `dumpTypes()` (debug output to stdout)
    pub fn dump_types(&self, ns: &Namespace) {
        out_println!("-- IrFlat.dumpTypes ---");
        for (i, t) in self.types.iter().enumerate() {
            out_println!("  {}:  {}", i, ns.ir.type_(*t).qname);
        }
    }
}
