//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   16 Aug 06  Brian Frank  Creation
//

//! Port of `sedonac.ast.TypeDef`.
//!
//! The `Type` interface methods are on [`crate::namespace::TypeView`].

use super::{Ast, Block, FacetDef, FacetsNode, KitDefId, SlotDefId, SlotDefKind, TypeDefId};
use crate::ir::IrTypeId;
use crate::namespace::slot::{INSTANCE_INIT, STATIC, STATIC_INIT};
use crate::namespace::{type_util, Namespace, SlotRef, TypeRef};
use std::collections::HashMap;

/// `sedonac.ast.TypeDef`.  (The original also declares an unused `FacetDef[] facets`
/// field; it is never assigned and is left out.)
#[derive(Debug, Clone)]
pub struct TypeDef {
    /// `FacetsNode` (loc, facet defs, resolved facets)
    pub node: FacetsNode,
    pub kit: KitDefId,
    pub flags: i32,
    pub name: String,
    /// `kit.name + "::" + name`
    pub qname: String,
    pub base: Option<TypeRef>,
    pub doc: Option<String>,
    /// if reflective (`TypeUtil.predefinedId(qname)` initially)
    pub id: i32,
    /// declared only
    pub reflective_slots: Option<Vec<SlotDefId>>,
    /// once assembled
    pub ir: Option<IrTypeId>,
    /// All slots in order: declared, then inherited ones appended by `Inherit`.
    pub slots: Vec<SlotRef>,
    /// Only looked up, never iterated.
    pub slots_by_name: HashMap<String, SlotRef>,
}

impl TypeDef {
    pub fn loc(&self) -> &crate::location::Location {
        &self.node.loc
    }
}

impl Namespace {
    /// `new TypeDef(loc, kit, flags, name, facets)` (not added to the kit).
    pub fn new_type_def(&mut self, loc: crate::location::Location, kit: KitDefId, flags: i32, name: impl Into<String>, facets: Vec<FacetDef>) -> TypeDefId {
        let name = name.into();
        let qname = format!("{}::{}", self.ast.kit(kit).name, name);
        let id = type_util::predefined_id(&qname);
        self.ast.add_type_def(TypeDef {
            node: FacetsNode::new(loc, facets),
            kit,
            flags,
            name,
            qname,
            base: None,
            doc: None,
            id,
            reflective_slots: None,
            ir: None,
            slots: Vec::new(),
            slots_by_name: HashMap::new(),
        })
    }

    /// `makeInstanceInit(ns)`: the `_iInit` method, created (synthetic, empty) if missing.
    pub fn make_instance_init(&mut self, t: TypeDefId) -> SlotDefId {
        self.make_init(t, INSTANCE_INIT, 0)
    }

    /// `makeStaticInit(ns)`: the `_sInit` method, created (synthetic, static, empty) if
    /// missing.
    pub fn make_static_init(&mut self, t: TypeDefId) -> SlotDefId {
        self.make_init(t, STATIC_INIT, STATIC)
    }

    fn make_init(&mut self, t: TypeDefId, name: &str, flags: i32) -> SlotDefId {
        // (MethodDef)slotsByName.get(name): a ClassCastException if it is not a MethodDef
        if let Some(existing) = self.ast.type_def(t).slots_by_name.get(name).copied() {
            match existing {
                SlotRef::Def(id) if matches!(self.ast.slot(id).kind, SlotDefKind::Method(_)) => return id,
                _ => crate::namespace::throw("java.lang.ClassCastException", format!("{} is not a MethodDef", name)),
            }
        }
        let loc = self.ast.type_def(t).node.loc.clone();
        let block = self.ast.add_block(Block::new(loc.clone()));
        let void = self.void_type;
        let m = self.new_method_def(loc, t, flags, name, Vec::new(), void, Vec::new(), Some(block));
        self.ast.slot_mut(m).synthetic = true;
        self.add_slot(TypeRef::Def(t), SlotRef::Def(m));
        m
    }
}

impl Ast {
    /// `slotDefs()`: my definitions only (`slot.parent() == this`), in slot order.
    pub fn slot_defs(&self, t: TypeDefId) -> Vec<SlotDefId> {
        self.type_def(t)
            .slots
            .iter()
            .filter_map(|s| match s {
                SlotRef::Def(id) if self.slot(*id).parent == t => Some(*id),
                _ => None,
            })
            .collect()
    }

    /// `methodDefs()`: every `MethodDef` in `slots` -- despite the original's comment this
    /// includes inherited AST methods of the same kit.
    pub fn method_defs(&self, t: TypeDefId) -> Vec<SlotDefId> {
        self.type_def(t)
            .slots
            .iter()
            .filter_map(|s| match s {
                SlotRef::Def(id) if matches!(self.slot(*id).kind, SlotDefKind::Method(_)) => Some(*id),
                _ => None,
            })
            .collect()
    }

    /// `fieldDefs()`: every `FieldDef` in `slots` (inherited AST fields included).
    pub fn field_defs(&self, t: TypeDefId) -> Vec<SlotDefId> {
        self.type_def(t)
            .slots
            .iter()
            .filter_map(|s| match s {
                SlotRef::Def(id) if matches!(self.slot(*id).kind, SlotDefKind::Field(_)) => Some(*id),
                _ => None,
            })
            .collect()
    }
}
