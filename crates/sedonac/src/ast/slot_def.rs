//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   16 Aug 06  Brian Frank  Creation
//

//! Ports of `sedonac.ast.SlotDef`, `FieldDef` and `MethodDef`.
//!
//! The `Slot` / `Field` / `Method` interface methods are on
//! [`crate::namespace::SlotView`].

use super::{BlockId, ExprId, ExprListId, FacetDef, FacetsNode, ParamDefId, SlotDefId, TypeDefId};
use crate::location::Location;
use crate::namespace::{NativeId, Namespace, SlotRef, TypeRef};

/// `sedonac.ast.SlotDef`: the common part of a field or method definition.
#[derive(Debug, Clone)]
pub struct SlotDef {
    /// `FacetsNode` (loc, facet defs, resolved facets)
    pub node: FacetsNode,
    pub parent: TypeDefId,
    pub name: String,
    /// `parent.qname + "." + name`
    pub qname: String,
    pub flags: i32,
    /// -1 until resolved (`rtFlags()` throws until then)
    pub rt_flags: i32,
    pub synthetic: bool,
    pub doc: Option<String>,
    /// if reflective
    pub declared_id: i32,
    /// used in Inherit step
    pub overrides: Option<SlotRef>,
    pub kind: SlotDefKind,
}

/// `FieldDef` or `MethodDef`.
#[derive(Debug, Clone)]
pub enum SlotDefKind {
    Field(FieldDef),
    Method(MethodDef),
}

/// The `FieldDef` fields.
#[derive(Debug, Clone)]
pub struct FieldDef {
    pub ty: TypeRef,
    pub init: Option<ExprId>,
    /// `ctorArgs`: the `Expr[]` array, shared with the `_iInit` call `Normalize` builds
    /// (see [`crate::ast::ExprListId`]); `None` is Java null.
    pub ctor_args: Option<ExprListId>,
    /// if this field is an inline unsized array, then we allow the
    /// developer specify the length as one of the constructor parameters;
    /// this identifies the parameter index of the length (index 0 is
    /// implicit this).
    pub ctor_length_param: i32,
}

/// The `MethodDef` fields.
#[derive(Debug, Clone)]
pub struct MethodDef {
    pub params: Vec<ParamDefId>,
    pub ret: TypeRef,
    pub code: Option<BlockId>,
    pub max_locals: i32,
    pub native_id: Option<NativeId>,
    /// used to order iInit statements
    pub init_stmt_index: i32,
}

impl SlotDef {
    fn new(loc: Location, parent: TypeDefId, parent_qname: &str, flags: i32, name: String, facets: Vec<FacetDef>, kind: SlotDefKind) -> SlotDef {
        SlotDef {
            node: FacetsNode::new(loc, facets),
            parent,
            qname: format!("{}.{}", parent_qname, name),
            name,
            flags,
            rt_flags: -1,
            synthetic: false,
            doc: None,
            declared_id: -1,
            overrides: None,
            kind,
        }
    }

    pub fn loc(&self) -> &Location {
        &self.node.loc
    }

    pub fn is_static(&self) -> bool {
        (self.flags & crate::namespace::slot::STATIC) != 0
    }
}

impl Namespace {
    /// `new FieldDef(loc, parent, flags, name, facets, type, init, ctorArgs)` (not added to
    /// the parent; call `add_slot`).  `ctor_args` becomes a new `Expr[]` list.
    pub fn new_field_def(
        &mut self,
        loc: Location,
        parent: TypeDefId,
        flags: i32,
        name: impl Into<String>,
        facets: Vec<FacetDef>,
        ty: TypeRef,
        init: Option<ExprId>,
        ctor_args: Option<Vec<ExprId>>,
    ) -> SlotDefId {
        let parent_qname = self.ast.type_def(parent).qname.clone();
        let ctor_args = ctor_args.map(|a| self.ast.add_expr_list(a));
        let kind = SlotDefKind::Field(FieldDef { ty, init, ctor_args, ctor_length_param: -1 });
        self.ast.add_slot(SlotDef::new(loc, parent, &parent_qname, flags, name.into(), facets, kind))
    }

    /// `new MethodDef(loc, parent, flags, name, facets, ret, params, code)` (not added to
    /// the parent; call `add_slot`).
    pub fn new_method_def(
        &mut self,
        loc: Location,
        parent: TypeDefId,
        flags: i32,
        name: impl Into<String>,
        facets: Vec<FacetDef>,
        ret: TypeRef,
        params: Vec<ParamDefId>,
        code: Option<BlockId>,
    ) -> SlotDefId {
        let parent_qname = self.ast.type_def(parent).qname.clone();
        let kind = SlotDefKind::Method(MethodDef { params, ret, code, max_locals: 0, native_id: None, init_stmt_index: 0 });
        self.ast.add_slot(SlotDef::new(loc, parent, &parent_qname, flags, name.into(), facets, kind))
    }

    /// `FieldDef.toString()` / `MethodDef.toString()`: the declaration as source.
    pub fn slot_def_to_string(&self, s: SlotDefId) -> String {
        self.try_slot_def_to_string(s).unwrap_or_else(|e| super::expr::rethrow(e))
    }

    /// `MethodDef.actionType(ns)`: the first parameter type, or void.
    pub fn action_type(&self, m: SlotDefId) -> TypeRef {
        match self.ast.method(m).params.first() {
            None => self.void_type,
            Some(p) => self.ast.param(*p).ty,
        }
    }
}
