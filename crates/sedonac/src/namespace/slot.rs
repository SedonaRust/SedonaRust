//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   15 Feb 07  Brian Frank  Creation
//

//! Port of the interfaces `sedonac.namespace.Slot`, `Field` and `Method`, implemented by
//! `SlotDef` (`FieldDef`, `MethodDef`) and `IrSlot` (`IrField`, `IrMethod`).
//!
//! Calling a `Field` method on a method (or the reverse) is a `ClassCastException` in the
//! original and panics here.

use super::{throw, type_util, Namespace, SlotRef, TypeRef};
use crate::ast::{ExprId, SlotDefKind};
use crate::ir::IrSlotKind;
use sedona::Facets;
use std::fmt;

// These flags must be kept in sync with the Slot.sedona definitions
pub const RT_ACTION: i32 = sedona::schema::Slot::ACTION;
pub const RT_CONFIG: i32 = sedona::schema::Slot::CONFIG;
pub const RT_AS_STR: i32 = sedona::schema::Slot::AS_STR;
pub const RT_OPERATOR: i32 = sedona::schema::Slot::OPERATOR;

pub const ABSTRACT: i32 = 0x0001;
pub const ACTION: i32 = 0x0002;
pub const CONST: i32 = 0x0004;
pub const DEFINE: i32 = 0x0008;
pub const INLINE: i32 = 0x0010;
pub const INTERNAL: i32 = 0x0020;
pub const NATIVE: i32 = 0x0040;
pub const OVERRIDE: i32 = 0x0080;
pub const PUBLIC: i32 = 0x0100;
pub const PRIVATE: i32 = 0x0200;
pub const PROPERTY: i32 = 0x0400;
pub const PROTECTED: i32 = 0x0800;
pub const STATIC: i32 = 0x1000;
pub const VIRTUAL: i32 = 0x2000;

/// `Method.INSTANCE_INIT`
pub const INSTANCE_INIT: &str = "_iInit";
/// `Method.STATIC_INIT`
pub const STATIC_INIT: &str = "_sInit";

/// A `Slot` reference together with the namespace that can answer questions about it.
#[derive(Clone, Copy)]
pub struct SlotView<'a> {
    pub ns: &'a Namespace,
    pub s: SlotRef,
}

impl Namespace {
    /// View a slot to call the `Slot` / `Field` / `Method` interface methods on it.
    pub fn s(&self, s: SlotRef) -> SlotView<'_> {
        SlotView { ns: self, s }
    }
}

impl<'a> SlotView<'a> {
    /// Get the parent Type of this slot.
    pub fn parent(&self) -> TypeRef {
        match self.s {
            SlotRef::Def(id) => TypeRef::Def(self.ns.ast.slot(id).parent),
            SlotRef::Ir(id) => TypeRef::Ir(self.ns.ir.slot(id).parent),
        }
    }

    /// Get the simple name of this slot.
    pub fn name(&self) -> &'a str {
        match self.s {
            SlotRef::Def(id) => &self.ns.ast.slot(id).name,
            SlotRef::Ir(id) => &self.ns.ir.slot(id).name,
        }
    }

    /// Get the fully qualified name of this slot such as "sys::Component.name".
    pub fn qname(&self) -> &'a str {
        match self.s {
            SlotRef::Def(id) => &self.ns.ast.slot(id).qname,
            SlotRef::Ir(id) => &self.ns.ir.slot(id).qname,
        }
    }

    /// Get facets metadata (an AST slot throws until `ResolveFacets` has run).
    pub fn facets(&self) -> &'a Facets {
        match self.s {
            SlotRef::Def(id) => self.ns.ast.slot(id).node.facets(),
            SlotRef::Ir(id) => &self.ns.ir.slot(id).facets,
        }
    }

    /// Is this a Field slot.
    pub fn is_field(&self) -> bool {
        match self.s {
            SlotRef::Def(id) => matches!(self.ns.ast.slot(id).kind, SlotDefKind::Field(_)),
            SlotRef::Ir(id) => matches!(self.ns.ir.slot(id).kind, IrSlotKind::Field(_)),
        }
    }

    /// Is this a Method slot.
    pub fn is_method(&self) -> bool {
        !self.is_field()
    }

    /// Is this slot inherited, routed to TypeUtil.isInherited()
    pub fn is_inherited(&self, into: TypeRef) -> bool {
        type_util::is_inherited(self.ns, self.s, into)
    }

    /// Return if this slot is an action or property.
    pub fn is_reflective(&self) -> bool {
        self.is_action() || self.is_property()
    }

    /// Runtime flags (`SlotDef` throws `IllegalStateException` until they are resolved).
    pub fn rt_flags(&self) -> i32 {
        match self.s {
            SlotRef::Def(id) => {
                let d = self.ns.ast.slot(id);
                if d.rt_flags == -1 {
                    throw("java.lang.IllegalStateException", "rtFlags not resolved yet");
                }
                d.rt_flags
            }
            SlotRef::Ir(id) => self.ns.ir.slot(id).rt_flags,
        }
    }
    pub fn is_rt_action(&self) -> bool {
        (self.rt_flags() & RT_ACTION) != 0
    }
    pub fn is_rt_config(&self) -> bool {
        (self.rt_flags() & RT_CONFIG) != 0
    }

    pub fn flags(&self) -> i32 {
        match self.s {
            SlotRef::Def(id) => self.ns.ast.slot(id).flags,
            SlotRef::Ir(id) => self.ns.ir.slot(id).flags,
        }
    }
    pub fn is_abstract(&self) -> bool {
        (self.flags() & ABSTRACT) != 0
    }
    pub fn is_action(&self) -> bool {
        (self.flags() & ACTION) != 0
    }
    pub fn is_const(&self) -> bool {
        (self.flags() & CONST) != 0
    }
    pub fn is_define(&self) -> bool {
        (self.flags() & DEFINE) != 0
    }
    pub fn is_inline(&self) -> bool {
        (self.flags() & INLINE) != 0
    }
    pub fn is_internal(&self) -> bool {
        (self.flags() & INTERNAL) != 0
    }
    pub fn is_native(&self) -> bool {
        (self.flags() & NATIVE) != 0
    }
    pub fn is_override(&self) -> bool {
        (self.flags() & OVERRIDE) != 0
    }
    pub fn is_private(&self) -> bool {
        (self.flags() & PRIVATE) != 0
    }
    pub fn is_property(&self) -> bool {
        (self.flags() & PROPERTY) != 0
    }
    pub fn is_protected(&self) -> bool {
        (self.flags() & PROTECTED) != 0
    }
    pub fn is_public(&self) -> bool {
        (self.flags() & PUBLIC) != 0
    }
    pub fn is_static(&self) -> bool {
        (self.flags() & STATIC) != 0
    }
    pub fn is_virtual(&self) -> bool {
        (self.flags() & VIRTUAL) != 0
    }

    fn class_cast(&self, to: &str) -> ! {
        throw("java.lang.ClassCastException", format!("{} cannot be cast to {}", self.qname(), to))
    }

    // ----- Field -----

    /// `Field.type()`
    pub fn type_(&self) -> TypeRef {
        match self.s {
            SlotRef::Def(id) => match &self.ns.ast.slot(id).kind {
                SlotDefKind::Field(f) => f.ty,
                _ => self.class_cast("Field"),
            },
            SlotRef::Ir(id) => match &self.ns.ir.slot(id).kind {
                IrSlotKind::Field(f) => f.ty,
                _ => self.class_cast("Field"),
            },
        }
    }

    /// `Field.define()`: if a define field, the literal expr.  For a `FieldDef` this is
    /// `(Expr.Literal)init`: a `ClassCastException` (here a panic) when the initializer is
    /// not a literal.  Use [`SlotView::try_define`] where a Java `catch` can see it.
    pub fn define(&self) -> Option<ExprId> {
        self.try_define().unwrap_or_else(|e| crate::ast::expr::rethrow(e))
    }

    /// `Field.define()` with the `FieldDef` cast failure as a Java exception.
    pub fn try_define(&self) -> Result<Option<ExprId>, sedona::util::Exception> {
        Ok(match self.s {
            SlotRef::Def(id) => match &self.ns.ast.slot(id).kind {
                SlotDefKind::Field(f) => match f.init {
                    None => None,
                    Some(init) => {
                        let x = self.ns.ast.expr(init);
                        if !x.is_literal() {
                            return Err(sedona::util::Exception::new(
                                "java.lang.ClassCastException",
                                format!("{} cannot be cast to sedonac.ast.Expr$Literal", x.kind.class_name()),
                            ));
                        }
                        Some(init)
                    }
                },
                _ => self.class_cast("Field"),
            },
            SlotRef::Ir(id) => match &self.ns.ir.slot(id).kind {
                IrSlotKind::Field(f) => f.define,
                _ => self.class_cast("Field"),
            },
        })
    }

    /// `Field.ctorLengthParam()`: index of constructor parameter used to specify
    /// the length of this field's unsized array (-1 if none).
    pub fn ctor_length_param(&self) -> i32 {
        match self.s {
            SlotRef::Def(id) => match &self.ns.ast.slot(id).kind {
                SlotDefKind::Field(f) => f.ctor_length_param,
                _ => self.class_cast("Field"),
            },
            SlotRef::Ir(id) => match &self.ns.ir.slot(id).kind {
                IrSlotKind::Field(f) => f.ctor_length_param,
                _ => self.class_cast("Field"),
            },
        }
    }

    // ----- Method -----

    /// `Method.returnType()`
    pub fn return_type(&self) -> TypeRef {
        match self.s {
            SlotRef::Def(id) => match &self.ns.ast.slot(id).kind {
                SlotDefKind::Method(m) => m.ret,
                _ => self.class_cast("Method"),
            },
            SlotRef::Ir(id) => match &self.ns.ir.slot(id).kind {
                IrSlotKind::Method(m) => m.ret,
                _ => self.class_cast("Method"),
            },
        }
    }

    /// `Method.paramTypes()`
    pub fn param_types(&self) -> Vec<TypeRef> {
        match self.s {
            SlotRef::Def(id) => match &self.ns.ast.slot(id).kind {
                SlotDefKind::Method(m) => m.params.iter().map(|p| self.ns.ast.param(*p).ty).collect(),
                _ => self.class_cast("Method"),
            },
            SlotRef::Ir(id) => match &self.ns.ir.slot(id).kind {
                IrSlotKind::Method(m) => m.params.clone(),
                _ => self.class_cast("Method"),
            },
        }
    }

    /// Get the number of parameters which takes into
    /// account the implicit this and wide parameters.
    pub fn num_params(&self) -> i32 {
        if self.is_field() {
            self.class_cast("Method");
        }
        type_util::num_params(self.ns, self.s)
    }

    /// Is the name INSTANCE_INIT
    pub fn is_instance_init(&self) -> bool {
        if self.is_field() {
            self.class_cast("Method");
        }
        self.name() == INSTANCE_INIT
    }

    /// Is the name STATIC_INIT
    pub fn is_static_init(&self) -> bool {
        if self.is_field() {
            self.class_cast("Method");
        }
        self.name() == STATIC_INIT
    }
}

/// `toString()`: `IrSlot` prints its qname.  (`FieldDef` / `MethodDef` print their
/// declarations; that is `crate::ast::slot_def` `to_string`.)
impl fmt::Display for SlotView<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.s {
            SlotRef::Ir(_) => f.write_str(self.qname()),
            SlotRef::Def(id) => f.write_str(&self.ns.slot_def_to_string(id)),
        }
    }
}

impl fmt::Debug for SlotView<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}({})", self.s, self.qname())
    }
}
