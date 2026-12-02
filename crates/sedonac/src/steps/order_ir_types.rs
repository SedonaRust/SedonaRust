//
// Original Work:
//   Copyright (c) 2006, Brian Frank and Andy Frank
// 
// Derivative Work:
//   Copyright (c) 2007 Tridium, Inc.
//   Licensed under the Academic Free License version 3.0
//
// History:
//   28 Mar 07  Brian Frank  Creation
//

//! Port of `sedonac.steps.OrderIrTypes`.
//!
//! Extends `OrderTypes`: creates `compiler.flat` (`IrFlat::new`) and orders its types with
//! [`super::order_types`].

use crate::compiler::Compiler;
use crate::compiler_exception::CResult;
use crate::compiler_step::{CompilerStep, StepState};
use crate::ir::IrFlat;
use crate::namespace::TypeRef;

/// OrderIrTypes orders the IR type list
pub struct OrderIrTypes<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
}

impl<'a> OrderIrTypes<'a> {
    pub fn new(c: &'a mut Compiler) -> OrderIrTypes<'a> {
        OrderIrTypes { c, step: StepState::default() }
    }
}

impl CompilerStep for OrderIrTypes<'_> {
    fn run(&mut self) -> CResult<()> {
        let flat = IrFlat::new(&self.c.ns, &self.c.kits);
        let mut types: Vec<TypeRef> = flat.types.iter().map(|t| TypeRef::Ir(*t)).collect();
        self.c.flat = Some(flat);
        super::order_types::order(self.c, &mut types)?;
        // order() sorts compiler.flat.types in place
        let ordered = types
            .iter()
            .map(|t| match t {
                TypeRef::Ir(id) => *id,
                _ => unreachable!("OrderIrTypes: only IR types are ordered"),
            })
            .collect();
        if let Some(flat) = self.c.flat.as_mut() {
            flat.types = ordered;
        }
        self.c.quit_if_errors()
    }
}
