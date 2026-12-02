//
// Copyright (c) 2009 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//

//! Port of `sedonac.steps.StaticAnalysis`.

use crate::analysis::dead_code_analysis::DeadCodeAnalysis;
use crate::analysis::definite_assignment_analysis::DefiniteAssignmentAnalysis;
use crate::analysis::unused_code_analysis::UnusedCodeAnalysis;
use crate::analysis::ControlFlowGraph;
use crate::compiler::Compiler;
use crate::compiler_exception::CResult;
use crate::compiler_step::{CompilerStep, StepState};
use crate::namespace::throw;

/// Does additional static code checking
///
/// Unused code (methods, types)
/// Dead code
/// Definite Assignment
///
///
/// @author Matthew Giannini
/// @creation Nov 10, 2009
pub struct StaticAnalysis<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
}

impl<'a> StaticAnalysis<'a> {
    pub fn new(c: &'a mut Compiler) -> StaticAnalysis<'a> {
        StaticAnalysis { c, step: StepState::default() }
    }
}

impl CompilerStep for StaticAnalysis<'_> {
    fn run(&mut self) -> CResult<()> {
        self.c.log.debug("  Static Analysis");
        UnusedCodeAnalysis::new(self.c).run()?;
        self.analyze_methods()?;
        self.c.quit_if_errors()
    }
}

impl StaticAnalysis<'_> {
    fn analyze_methods(&mut self) -> CResult<()> {
        let kit = self.c.ast.unwrap_or_else(|| throw("java.lang.NullPointerException", "compiler.ast"));
        let types = self.c.ns.ast.kit(kit).types.clone();
        for t in types {
            let methods = self.c.ns.ast.method_defs(t);
            for m in methods {
                let cfg = ControlFlowGraph::make(&mut self.c.ns, m)?;
                DeadCodeAnalysis::new(self.c, &cfg).run()?;
                DefiniteAssignmentAnalysis::new(self.c, &cfg).run()?;
            }
        }
        Ok(())
    }
}
