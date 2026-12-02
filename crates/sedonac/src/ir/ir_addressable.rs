//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   14 Mar 07  Brian Frank  Creation
//

//! Port of `sedonac.ir.IrAddressable` (and `IrAddressable.Impl`).
//!
//! The interface is implemented by `IrKit`, `IrType`, `IrPrimitive`, `IrVTable`,
//! `IrAddressable.Impl` (the storage / reflect / code addresses of slots) and the constant
//! pool entries of `gen.ConstPool`.  [`AddrRef`] names any of them; the image generator
//! resolves it to the object's `blockIndex`.

use super::{AddrId, IrKitId, IrTypeId};
use std::fmt;

/// `IrAddressable.Impl`
#[derive(Debug, Clone)]
pub struct IrAddressableImpl {
    pub name: String,
    pub block_index: i32,
    pub align: bool,
}

impl IrAddressableImpl {
    /// `new Impl(name, align)` (`new Impl(name)` aligns).
    pub fn new(name: String, align: bool) -> IrAddressableImpl {
        IrAddressableImpl { name, block_index: 0, align }
    }
}

impl fmt::Display for IrAddressableImpl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "IrAddressable.Impl [{}]", self.name)
    }
}

/// Anything implementing `IrAddressable` (`getBlockIndex` / `setBlockIndex` /
/// `alignBlockIndex`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AddrRef {
    Kit(IrKitId),
    Type(IrTypeId),
    /// `IrFlat.primitives[i]`
    Primitive(usize),
    /// the vtable of a type (`IrType.vtable`)
    VTable(IrTypeId),
    /// an `IrAddressable.Impl`
    Impl(AddrId),
    /// an entry of the image generator's constant pool (`gen::const_pool` defines the
    /// numbering)
    Const(u32),
}
