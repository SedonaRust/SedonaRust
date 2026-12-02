//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   30 May 07  Brian Frank  Creation
//

//! Port of `sedonac.steps.FindTestCases`.

use crate::compiler::Compiler;
use crate::compiler_exception::CResult;
use crate::compiler_step::{CompilerStep, StepState};
use crate::compiler_exception::CompilerError;
use crate::ir::{IrSlotId, IrTypeId};
use crate::location::Location;
use crate::namespace::{type_util, Namespace, SlotRef, TypeRef};

/// FindTestCases
pub struct FindTestCases<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
}

impl<'a> FindTestCases<'a> {
    pub fn new(c: &'a mut Compiler) -> FindTestCases<'a> {
        FindTestCases { c, step: StepState::default() }
    }
}

impl CompilerStep for FindTestCases<'_> {
    fn run(&mut self) -> CResult<()> {
        // skip if tests turned off
        if !self.c.image.as_ref().is_some_and(|i| i.test) {
            return Ok(());
        }
        self.c.log.debug("  FindTestCases");

        // find all the tests
        let types = self.c.flat.as_ref().map(|f| f.types.clone()).unwrap_or_default();
        self.c.test_methods = find_test_methods(&self.c.ns, &types, false).map_err(CompilerError::Java)?;

        // check them
        for m in self.c.test_methods.clone() {
            self.check_test_case(m);
        }
        Ok(())
    }
}

impl FindTestCases<'_> {
    fn check_test_case(&mut self, m: IrSlotId) {
        let ns = &self.c.ns;
        let qname = ns.ir.slot(m).qname.clone();
        let loc = Location::from_string(&qname);
        let v = ns.s(SlotRef::Ir(m));
        let method = ns.ir.method(m);
        let has_params = !method.params.is_empty();

        let mut errs = Vec::new();
        if !v.is_public() {
            errs.push(format!("Test method '{}' must be public", qname));
        }
        if !v.is_static() {
            errs.push(format!("Test method '{}' must be static", qname));
        }
        if v.is_abstract() {
            errs.push(format!("Test method '{}' cannot be abstract", qname));
        }
        if v.is_native() {
            errs.push(format!("Test method '{}' cannot be native", qname));
        }
        if !ns.t(method.ret).is_void() {
            errs.push(format!("Test method '{}' return void", qname));
        }
        if has_params {
            errs.push(format!("Test method '{}' cannot have parameters", qname));
        }
        for e in errs {
            self.c.err_loc(&e, Some(loc.clone()));
        }
    }
}

/// `FindTestCases.findTestMethods(types, isJava)`.  A non-bool `javaSkip` facet is the
/// original's `ClassCastException` (only checked when `is_java`).
pub fn find_test_methods(ns: &Namespace, types: &[IrTypeId], is_java: bool) -> Result<Vec<IrSlotId>, sedona::util::Exception> {
    let mut acc = Vec::with_capacity(100);
    for &t in types {
        if !type_util::isa_test(ns, TypeRef::Ir(t)) {
            continue;
        }

        // walk all the methods
        for &slot in &ns.ir.type_(t).declared {
            let s = ns.ir.slot(slot);
            if !s.is_method() {
                continue;
            }
            if !s.name.starts_with("test") {
                continue;
            }
            if is_java && s.facets.getb_or("javaSkip", false)? {
                continue;
            }
            acc.push(slot);
        }
    }
    Ok(acc)
}
