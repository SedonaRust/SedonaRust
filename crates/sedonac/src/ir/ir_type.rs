//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   14 Mar 07  Brian Frank  Creation
//

//! Port of `sedonac.ir.IrType`.
//!
//! The `Type` interface methods are on [`crate::namespace::TypeView`].

use super::{IrKitId, IrSlotId, IrTypeId, IrVTable};
use crate::location::Location;
use crate::namespace::{type_util, Namespace, SlotRef, TypeRef};
use sedona::Facets;
use std::collections::HashMap;

/// `sedonac.ir.IrType`
#[derive(Debug, Clone)]
pub struct IrType {
    pub kit: IrKitId,
    pub flags: i32,
    pub name: String,
    /// `kit.name + "::" + name`
    pub qname: String,
    pub facets: Facets,
    /// `TypeUtil.predefinedId(qname)` initially
    pub id: i32,
    pub block_index: i32,
    pub loc: Option<Location>,
    pub base: Option<TypeRef>,
    pub declared: Vec<IrSlotId>,
    pub reflective_slots: Option<Vec<IrSlotId>>,
    /// All slots (declared, then inherited); null for types built by `TypeAsm`.
    pub slots: Option<Vec<SlotRef>>,
    /// Only looked up, never iterated.
    pub slots_by_name: Option<HashMap<String, SlotRef>>,
    pub sizeof: i32,
    pub vtable: Option<IrVTable>,
}

impl Namespace {
    /// `new IrType(kit, flags, name, facets)`
    pub fn new_ir_type(&mut self, kit: IrKitId, flags: i32, name: impl Into<String>, facets: Facets) -> IrTypeId {
        let name = name.into();
        let qname = format!("{}::{}", self.ir.kit(kit).name, name);
        let id = type_util::predefined_id(&qname);
        let t = IrType {
            kit,
            flags,
            name,
            qname,
            facets,
            id,
            block_index: 0,
            loc: None,
            base: None,
            declared: Vec::new(),
            reflective_slots: None,
            slots: None,
            slots_by_name: None,
            sizeof: -1,
            vtable: None,
        };
        let tid = IrTypeId(self.ir.types.len() as u32);
        self.ir.types.push(t);
        tid
    }

    /// `IrType.instanceFields()`: declared non-static fields.
    pub fn ir_instance_fields(&self, t: IrTypeId) -> Vec<IrSlotId> {
        self.ir.type_(t).declared.iter().copied().filter(|s| self.ir.slot(*s).is_field() && !self.ir.slot(*s).is_static()).collect()
    }

    /// `IrType.dump()` (debug output to stdout)
    pub fn ir_type_dump(&self, t: IrTypeId) {
        let mut out = super::IrWriter::new(self);
        out.write_type(t);
        out_print!("{}", out.out);
    }
}
