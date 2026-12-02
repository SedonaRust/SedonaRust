//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   13 Feb 07  Brian Frank  Creation
//

//! Port of `sedonac.steps.Assemble`.

use crate::asm::KitAsm;
use crate::compiler::Compiler;
use crate::compiler_exception::CResult;
use crate::compiler_step::{CompilerStep, StepState};

/// Assemble translates the AST into IR.
pub struct Assemble<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
}

impl<'a> Assemble<'a> {
    pub fn new(c: &'a mut Compiler) -> Assemble<'a> {
        Assemble { c, step: StepState::default() }
    }
}

impl CompilerStep for Assemble<'_> {
    fn run(&mut self) -> CResult<()> {
        self.c.log.debug("  Assemble");
        let ir = KitAsm::new(&mut *self.c).assemble()?;
        self.c.ir = Some(ir);
        self.c.quit_if_errors()
    }
}
