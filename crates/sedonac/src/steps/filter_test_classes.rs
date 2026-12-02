//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   30 May 07  Brian Frank  Creation
//

//! Port of `sedonac.steps.FilterTestClasses`.

use crate::compiler::Compiler;
use crate::compiler_exception::CResult;
use crate::compiler_step::{CompilerStep, StepState};
use crate::ir::IrKitId;
use crate::namespace::{type_util, TypeRef};
use std::collections::HashMap;

/// FilterTestClasses
pub struct FilterTestClasses<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
}

impl<'a> FilterTestClasses<'a> {
    pub fn new(c: &'a mut Compiler) -> FilterTestClasses<'a> {
        FilterTestClasses { c, step: StepState::default() }
    }
}

impl CompilerStep for FilterTestClasses<'_> {
    fn run(&mut self) -> CResult<()> {
        self.c.log.debug("  FilterTestClasses");
        for kit in self.c.kits.clone() {
            self.filter(kit)?;
        }
        Ok(())
    }
}

impl FilterTestClasses<'_> {
    fn filter(&mut self, kit: IrKitId) -> CResult<()> {
        // skip if test turned on for this kit
        if self.c.ns.ir.kit(kit).test {
            return Ok(());
        }

        let mut types = Vec::new();
        let mut types_by_name = HashMap::new();

        for t in self.c.ns.ir.kit(kit).types.clone() {
            // skip it
            if type_util::is_test_only(&self.c.ns, TypeRef::Ir(t))? {
                continue;
            }

            // keep it
            types.push(t);
            types_by_name.insert(self.c.ns.ir.type_(t).name.clone(), t);
        }

        let k = self.c.ns.ir.kit_mut(kit);
        k.types = types;
        k.types_by_name = Some(types_by_name);
        Ok(())
    }
}
