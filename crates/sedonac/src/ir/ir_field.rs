//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   14 Mar 07  Brian Frank  Creation
//

//! Port of `sedonac.ir.IrField`.

use super::{AddrId, IrSlot, IrSlotKind};
use crate::ast::ExprId;
use crate::namespace::TypeRef;

/// The `IrField` fields (the common slot part is [`IrSlot`]).
#[derive(Debug, Clone)]
pub struct IrField {
    pub ty: TypeRef,
    /// bytes from start of static or instance mem
    pub offset: i32,
    /// {...} array initialization
    pub array_init: bool,
    /// if define: an `Expr.Literal`
    pub define: Option<ExprId>,
    /// block index of storage only if const static (`qname + " (storage)"`)
    pub storage: AddrId,
    /// see `sedonac.ast.FieldDef`
    pub ctor_length_param: i32,
    /// argument to ctorLengthParam (Literal or define Field; a `Name` until `ResolveIR`)
    pub ctor_length_arg: Option<ExprId>,
}

impl IrField {
    /// The field part before its addressable is allocated (see `Namespace::new_ir_field`).
    pub(crate) fn placeholder(ty: TypeRef) -> IrField {
        IrField { ty, offset: -1, array_init: false, define: None, storage: AddrId(u32::MAX), ctor_length_param: -1, ctor_length_arg: None }
    }
}

impl IrSlot {
    /// `IrField.offsetWidth()`: the bytes needed to encode the offset in an opcode.
    pub fn offset_width(&self) -> i32 {
        use crate::namespace::slot::{CONST, DEFINE, STATIC};
        let f = match &self.kind {
            IrSlotKind::Field(f) => f,
            IrSlotKind::Method(_) => crate::namespace::throw("java.lang.ClassCastException", "IrMethod cannot be cast to IrField"),
        };
        if (self.flags & CONST) != 0 && (self.flags & STATIC) != 0 {
            return 2;
        }
        if (self.flags & DEFINE) != 0 {
            return 2;
        }
        if f.offset <= 0xff {
            return 1;
        }
        if f.offset <= 0xffff {
            return 2;
        }
        4
    }
}
