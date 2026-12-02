//
// Copyright (c) 2006 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   16 Aug 06  Brian Frank  Creation
//

//! Port of `sedonac.steps.Parse`.

use crate::ast::{expr, LiteralValue};
use crate::compiler::Compiler;
use crate::compiler_exception::{CResult, CompilerError};
use crate::compiler_step::{CompilerStep, StepState};
use crate::parser::Parser;
use crate::source_file::SourceFile;

/// Parse parses the sourceFiles into TypeDefs.
pub struct Parse<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
}

impl<'a> Parse<'a> {
    pub fn new(c: &'a mut Compiler) -> Parse<'a> {
        Parse { c, step: StepState::default() }
    }

    fn parse(&mut self, file: &SourceFile, types: &mut Vec<crate::ast::TypeDefId>) {
        let result = Parser::from_file(self.c, &file.file).and_then(|mut p| p.parse());
        match result {
            Ok(ast_types) => {
                for t in ast_types {
                    if file.test_only {
                        let loc = self.c.ns.ast.type_def(t).node.loc.clone();
                        let val = self.c.ns.new_literal(loc, expr::TRUE_LITERAL, LiteralValue::Bool(true));
                        self.c.ns.ast.type_def_mut(t).node.add_facet_def("testonly", val);
                    }
                    types.push(t);
                }
            }
            Err(CompilerError::Compiler(e)) => {
                // just accumulate
                if self.c.log.is_debug() {
                    self.c.log.debug(&format!("  no log: {}", e));
                }
            }
            Err(CompilerError::Java(e)) => {
                self.c.err_file("Cannot parse", Some(&file.file));
                // e.printStackTrace()
                eprintln!("{}", e.to_java_string());
            }
        }
    }
}

impl CompilerStep for Parse<'_> {
    fn run(&mut self) -> CResult<()> {
        self.c.log.info(&format!("  Parse [{} files]", self.c.source_files.len()));

        let files = self.c.source_files.clone();
        let kit = self.c.ast.ok_or_else(|| CompilerError::Java(sedona::util::Exception::bare("java.lang.NullPointerException")))?;
        let mut types = self.c.ns.ast.kit(kit).types.clone();
        for f in &files {
            self.parse(f, &mut types);
        }

        self.c.quit_if_errors()?;
        self.c.ns.ast.kit_mut(kit).types = types;
        Ok(())
    }
}
