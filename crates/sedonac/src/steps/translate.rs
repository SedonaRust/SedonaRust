//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   15 Mar 07  Brian Frank  Creation
//

//! Port of `sedonac.steps.Translate`.
//!
//! Unreachable: `Compiler.translate()` throws "translate not supported yet" before any
//! translate step runs.  Port only if translation is ever revived.

use crate::compiler::Compiler;
use crate::compiler_exception::CResult;
use crate::compiler_step::{CompilerStep, StepState};

/// The Translate step translate Sedona AST into Java or C code.
pub struct Translate<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
}

impl<'a> Translate<'a> {
    pub fn new(c: &'a mut Compiler) -> Translate<'a> {
        Translate { c, step: StepState::default() }
    }
}

impl CompilerStep for Translate<'_> {
    fn run(&mut self) -> CResult<()> {
        todo!("port Translate.run")
    }
}
