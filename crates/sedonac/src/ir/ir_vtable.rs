//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   14 Mar 07  Brian Frank  Creation
//

//! Port of `sedonac.ir.IrVTable`.

use super::IrSlotId;

/// `sedonac.ir.IrVTable`: the virtual methods of a type, by vtable index.
#[derive(Debug, Clone, Default)]
pub struct IrVTable {
    pub block_index: i32,
    pub methods: Vec<IrSlotId>,
}
