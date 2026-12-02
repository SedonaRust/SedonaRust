//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   14 Mar 07  Brian Frank  Creation
//

//! Port of `sedonac.ir.IrMethod`.

use super::{AddrId, IrOp};
use crate::namespace::{NativeId, TypeRef};

/// The `IrMethod` fields (the common slot part is [`super::IrSlot`]).
#[derive(Debug, Clone)]
pub struct IrMethod {
    pub ret: TypeRef,
    pub params: Vec<TypeRef>,
    /// null for abstract and native methods
    pub code: Option<Vec<IrOp>>,
    pub max_locals: i32,
    /// only available during kit compile
    pub max_stack: i32,
    /// index in vtable if virtual
    pub vindex: i32,
    pub native_id: Option<NativeId>,
    /// block index of code (`qname + " (code)"`, not aligned)
    pub code_addr: AddrId,
}

impl IrMethod {
    /// The method part before its addressable is allocated (see `Namespace::new_ir_method`).
    pub(crate) fn placeholder(ret: TypeRef, params: Vec<TypeRef>) -> IrMethod {
        IrMethod { ret, params, code: None, max_locals: 0, max_stack: 0, vindex: -1, native_id: None, code_addr: AddrId(u32::MAX) }
    }
}
