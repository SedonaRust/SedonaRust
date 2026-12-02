//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   14 Mar 07  Brian Frank  Creation
//

//! Port of `sedonac.ir.IrSlot`.
//!
//! The `Slot` interface methods are on [`crate::namespace::SlotView`].

use super::{AddrId, IrField, IrMethod, IrSlotId, IrTypeId};
use crate::namespace::slot::{STATIC, VIRTUAL};
use crate::namespace::{type_util, Namespace, TypeRef};
use sedona::util::Exception;
use sedona::Facets;

/// `sedonac.ir.IrSlot`: the common part of an `IrField` / `IrMethod`.
#[derive(Debug, Clone)]
pub struct IrSlot {
    pub parent: IrTypeId,
    pub flags: i32,
    /// `TypeUtil.rtFlags(this, facets)`
    pub rt_flags: i32,
    pub name: String,
    /// `parent.qname + "." + name`
    pub qname: String,
    /// read-only copy of the facets
    pub facets: Facets,
    /// `qname + " (reflect)"`
    pub reflect: AddrId,
    pub id: i32,
    pub kind: IrSlotKind,
}

/// `IrField` or `IrMethod`.
#[derive(Debug, Clone)]
pub enum IrSlotKind {
    Field(IrField),
    Method(IrMethod),
}

impl IrSlot {
    pub fn is_field(&self) -> bool {
        matches!(self.kind, IrSlotKind::Field(_))
    }
    pub fn is_method(&self) -> bool {
        matches!(self.kind, IrSlotKind::Method(_))
    }
    pub fn is_static(&self) -> bool {
        (self.flags & STATIC) != 0
    }
    pub fn is_virtual(&self) -> bool {
        (self.flags & VIRTUAL) != 0
    }
}

impl Namespace {
    /// The common part of the `IrField` / `IrMethod` constructors (`IrSlot(parent, flags,
    /// name, facets)`); the kind-specific addressables are created by the callers.
    fn new_ir_slot(&mut self, parent: IrTypeId, flags: i32, name: String, facets: Facets, is_method: bool, kind: IrSlotKind) -> Result<IrSlotId, Exception> {
        let qname = format!("{}.{}", self.ir.type_(parent).qname, name);
        let rt_flags = type_util::rt_flags(is_method, &facets)?;
        let reflect = self.ir.new_addr(format!("{} (reflect)", qname), true);
        let id = IrSlotId(self.ir.slots.len() as u32);
        self.ir.slots.push(IrSlot { parent, flags, rt_flags, name, qname, facets: facets.ro(), reflect, id: -1, kind });
        Ok(id)
    }

    /// `new IrField(parent, flags, name, facets, type)`.  A non-bool `config` / `asStr` /
    /// `operator` facet is the original's `ClassCastException`.
    pub fn new_ir_field(&mut self, parent: IrTypeId, flags: i32, name: impl Into<String>, facets: Facets, ty: TypeRef) -> Result<IrSlotId, Exception> {
        let name = name.into();
        let qname = format!("{}.{}", self.ir.type_(parent).qname, name);
        let id = self.new_ir_slot(parent, flags, name, facets, false, IrSlotKind::Field(IrField::placeholder(ty)))?;
        let storage = self.ir.new_addr(format!("{} (storage)", qname), true);
        self.ir.field_mut(id).storage = storage;
        Ok(id)
    }

    /// `new IrMethod(parent, flags, name, facets, ret, params)`
    pub fn new_ir_method(&mut self, parent: IrTypeId, flags: i32, name: impl Into<String>, facets: Facets, ret: TypeRef, params: Vec<TypeRef>) -> Result<IrSlotId, Exception> {
        let name = name.into();
        let qname = format!("{}.{}", self.ir.type_(parent).qname, name);
        let id = self.new_ir_slot(parent, flags, name, facets, true, IrSlotKind::Method(IrMethod::placeholder(ret, params)))?;
        let code_addr = self.ir.new_addr(format!("{} (code)", qname), false);
        self.ir.method_mut(id).code_addr = code_addr;
        Ok(id)
    }

    /// `IrSlot.dump()` (debug output to stdout)
    pub fn ir_slot_dump(&self, s: IrSlotId) {
        let mut out = super::IrWriter::new(self);
        out.write_slot(s);
        out_print!("{}", out.out);
    }
}
