//! Port of package `sedonac.ir`: the intermediate representation stored in kit files and
//! read back for image compiles.
//!
//! Kits, types and slots live in the arenas of [`Ir`] (owned by the
//! [`crate::namespace::Namespace`]) and are referenced by typed ids.  `IrOp`s are owned by
//! their method's code vector; references to an op (jump backpatching in `CodeAsm`,
//! `Stmt.Goto.op`) are indices into that vector.

pub mod ir_addressable;
pub mod ir_field;
pub mod ir_flat;
pub mod ir_kit;
pub mod ir_method;
pub mod ir_op;
pub mod ir_primitive;
pub mod ir_reader;
pub mod ir_slot;
pub mod ir_type;
pub mod ir_vtable;
pub mod ir_writer;

pub use ir_addressable::{AddrRef, IrAddressableImpl};
pub use ir_field::IrField;
pub use ir_flat::IrFlat;
pub use ir_kit::IrKit;
pub use ir_method::IrMethod;
pub use ir_op::{IrOp, ResolvedArg};
pub use ir_primitive::IrPrimitive;
pub use ir_reader::IrReader;
pub use ir_slot::{IrSlot, IrSlotKind};
pub use ir_type::IrType;
pub use ir_vtable::IrVTable;
pub use ir_writer::IrWriter;

define_id!(
    /// Index into [`Ir::kits`] (`IrKit`).
    IrKitId
);
define_id!(
    /// Index into [`Ir::types`] (`IrType`).
    IrTypeId
);
define_id!(
    /// Index into [`Ir::slots`] (`IrSlot`: an `IrField` or an `IrMethod`).
    IrSlotId
);
define_id!(
    /// Index into [`Ir::addrs`] (`IrAddressable.Impl`).
    AddrId
);

/// The IR arenas.
#[derive(Debug, Default)]
pub struct Ir {
    pub kits: Vec<IrKit>,
    pub types: Vec<IrType>,
    pub slots: Vec<IrSlot>,
    pub addrs: Vec<IrAddressableImpl>,
}

impl Ir {
    pub fn add_kit(&mut self, kit: IrKit) -> IrKitId {
        let id = IrKitId(self.kits.len() as u32);
        self.kits.push(kit);
        id
    }

    pub fn kit(&self, id: IrKitId) -> &IrKit {
        &self.kits[id.index()]
    }

    pub fn kit_mut(&mut self, id: IrKitId) -> &mut IrKit {
        &mut self.kits[id.index()]
    }

    pub fn type_(&self, id: IrTypeId) -> &IrType {
        &self.types[id.index()]
    }

    pub fn type_mut(&mut self, id: IrTypeId) -> &mut IrType {
        &mut self.types[id.index()]
    }

    pub fn slot(&self, id: IrSlotId) -> &IrSlot {
        &self.slots[id.index()]
    }

    pub fn slot_mut(&mut self, id: IrSlotId) -> &mut IrSlot {
        &mut self.slots[id.index()]
    }

    /// The `IrField` part of a slot (`ClassCastException` for a method).
    pub fn field(&self, id: IrSlotId) -> &IrField {
        match &self.slot(id).kind {
            IrSlotKind::Field(f) => f,
            IrSlotKind::Method(_) => crate::namespace::throw("java.lang.ClassCastException", "IrMethod cannot be cast to IrField"),
        }
    }

    pub fn field_mut(&mut self, id: IrSlotId) -> &mut IrField {
        match &mut self.slot_mut(id).kind {
            IrSlotKind::Field(f) => f,
            IrSlotKind::Method(_) => crate::namespace::throw("java.lang.ClassCastException", "IrMethod cannot be cast to IrField"),
        }
    }

    /// The `IrMethod` part of a slot (`ClassCastException` for a field).
    pub fn method(&self, id: IrSlotId) -> &IrMethod {
        match &self.slot(id).kind {
            IrSlotKind::Method(m) => m,
            IrSlotKind::Field(_) => crate::namespace::throw("java.lang.ClassCastException", "IrField cannot be cast to IrMethod"),
        }
    }

    pub fn method_mut(&mut self, id: IrSlotId) -> &mut IrMethod {
        match &mut self.slot_mut(id).kind {
            IrSlotKind::Method(m) => m,
            IrSlotKind::Field(_) => crate::namespace::throw("java.lang.ClassCastException", "IrField cannot be cast to IrMethod"),
        }
    }

    pub fn addr(&self, id: AddrId) -> &IrAddressableImpl {
        &self.addrs[id.index()]
    }

    pub fn addr_mut(&mut self, id: AddrId) -> &mut IrAddressableImpl {
        &mut self.addrs[id.index()]
    }

    /// `new IrAddressable.Impl(name, align)`
    pub fn new_addr(&mut self, name: String, align: bool) -> AddrId {
        let id = AddrId(self.addrs.len() as u32);
        self.addrs.push(IrAddressableImpl::new(name, align));
        id
    }
}
