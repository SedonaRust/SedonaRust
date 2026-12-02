//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   6 Mar 07  Brian Frank  Creation
//

//! Port of `sedonac.steps.Generate`.

use crate::compiler::Compiler;
use crate::compiler_exception::CResult;
use crate::compiler_step::{CompilerStep, StepState};
use crate::gen::ImageGen;

/// Generate translates IR into a scode image.
pub struct Generate<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
}

impl<'a> Generate<'a> {
    pub fn new(c: &'a mut Compiler) -> Generate<'a> {
        Generate { c, step: StepState::default() }
    }
}

impl CompilerStep for Generate<'_> {
    fn run(&mut self) -> CResult<()> {
        self.c.log.debug("  Generate");

        let image = ImageGen::new(self.c).generate()?;
        self.c.image = Some(image);

        self.c.quit_if_errors()
    }
}
