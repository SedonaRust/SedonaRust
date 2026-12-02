//! Port of package `sedonac.namespace`.
//!
//! The Java interfaces `Kit`, `Type`, `Slot`, `Field` and `Method` are implemented by
//! several classes (AST definitions, IR, arrays, primitives, stubs, unresolved names).
//! Here each interface is a small `Copy` enum of typed ids ([`KitRef`], [`TypeRef`],
//! [`SlotRef`]) and the interface methods are on views borrowed from the [`Namespace`],
//! which owns every arena:
//!
//! ```ignore
//! ns.t(ty).is_int()            // ty.isInt()
//! ns.t(ty).qname()             // ty.qname()
//! ns.s(slot).qname()           // slot.qname()
//! ns.s(field).type_()          // ((Field)slot).type()
//! ns.k(kit).type_("Obj")       // kit.type("Obj")
//! ```
//!
//! `==` on the enums is Java reference identity (`a == b`); Java `equals` on types (same
//! signature) is [`type_ref::TypeView::equals`] / [`type_util::equals`].

pub mod array_type;
pub mod kit;
pub mod namespace;
pub mod native_id;
pub mod primitive_type;
pub mod slot;
pub mod stub_type;
pub mod type_ref;
pub mod type_util;

pub use array_type::{ArrayLen, ArrayType};
pub use kit::KitView;
pub use namespace::Namespace;
pub use native_id::NativeId;
pub use primitive_type::PrimitiveType;
pub use slot::SlotView;
pub use stub_type::StubType;
pub use type_ref::TypeView;

use crate::ast::{KitDefId, SlotDefId, TypeDefId};
use crate::ir::{IrKitId, IrSlotId, IrTypeId};

define_id!(
    /// Index into [`Namespace::primitives`].
    PrimitiveId
);
define_id!(
    /// Index into [`Namespace::stubs`].
    StubId
);
define_id!(
    /// Index into [`Namespace::arrays`]; every `new ArrayType(...)` is a new id.
    ArrayTypeId
);
define_id!(
    /// Index into [`Namespace::array_lens`]: one `ArrayType.Len` object.  `Len.equals`
    /// checks identity first, and two `ArrayType`s can share one `Len`
    /// (`new ArrayType(a.loc, a.of, a.len, true)` in `ResolveTypes` / `ResolveIR`), so lens
    /// are objects with ids, not inline values.
    ArrayLenId
);
define_id!(
    /// Index into [`Namespace::unresolved`]; every `new UnresolvedType(...)` is a new id.
    UnresolvedTypeId
);

/// A reference to an object implementing `sedonac.namespace.Type`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TypeRef {
    /// `PrimitiveType` (including the static `Namespace.error`).
    Primitive(PrimitiveId),
    /// `StubType`: bootstrap `sys` types used before `sys` is mounted.
    Stub(StubId),
    /// `sedonac.ast.TypeDef`
    Def(TypeDefId),
    /// `sedonac.ir.IrType`
    Ir(IrTypeId),
    /// `ArrayType`
    Array(ArrayTypeId),
    /// `sedonac.ast.UnresolvedType`
    Unresolved(UnresolvedTypeId),
}

/// A reference to an object implementing `sedonac.namespace.Slot` (and `Field` or
/// `Method`): an AST `SlotDef` (`FieldDef` / `MethodDef`) or an `IrSlot`
/// (`IrField` / `IrMethod`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SlotRef {
    Def(SlotDefId),
    Ir(IrSlotId),
}

/// A reference to an object implementing `sedonac.namespace.Kit`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KitRef {
    /// `sedonac.ast.KitDef`
    Def(KitDefId),
    /// `sedonac.ir.IrKit`
    Ir(IrKitId),
}

/// Panics the way a Java runtime exception would (see `DESIGN.md`, "Errors"): the
/// message starts with the Java exception class.
#[track_caller]
pub(crate) fn throw(class: &str, msg: impl std::fmt::Display) -> ! {
    panic!("{}: {}", class, msg)
}

/// `throw new IllegalStateException()` (no message: Java prints only the class name)
#[track_caller]
pub(crate) fn illegal_state() -> ! {
    panic!("java.lang.IllegalStateException")
}

/// `throw new UnsupportedOperationException()`
#[track_caller]
pub(crate) fn unsupported() -> ! {
    panic!("java.lang.UnsupportedOperationException")
}
