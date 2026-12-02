//
// Copyright (c) 2006 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   15 Mar 07  Brian Frank  Creation
//

//! Port of `sedonac.steps.InitTranslate`.
//!
//! Unreachable: `Compiler.translate()` throws "translate not supported yet" before any
//! translate step runs.  Port only if translation is ever revived.

use crate::compiler::Compiler;
use crate::compiler_exception::CResult;
use crate::compiler_step::{CompilerStep, StepState};

/// InitTranslate parses the XML file to get the meta-data and kit
/// list for translation into Java/C.  Then we parse all the source
/// files in each kit into a set of KitDef AST graphs.
pub struct InitTranslate<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
}

impl<'a> InitTranslate<'a> {
    pub fn new(c: &'a mut Compiler) -> InitTranslate<'a> {
        InitTranslate { c, step: StepState::default() }
    }
}

impl CompilerStep for InitTranslate<'_> {
    fn run(&mut self) -> CResult<()> {
        todo!("port InitTranslate.run")
    }
}
