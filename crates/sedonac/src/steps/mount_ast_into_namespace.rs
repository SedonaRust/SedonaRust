//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   8 Mar 07  Brian Frank  Creation
//

//! Port of `sedonac.steps.MountAstIntoNamespace`.

use crate::compiler::Compiler;
use crate::compiler_exception::CResult;
use crate::compiler_step::{CompilerStep, StepState};
use crate::namespace::{throw, KitRef};
use std::collections::HashMap;

/// MountAstIntoNamespace walks the AST types and slots:
///  - checks for duplicate type/slot names
///  - creates by name hashmaps
///  - mounts AST kit into Namespace
pub struct MountAstIntoNamespace<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
}

impl<'a> MountAstIntoNamespace<'a> {
    pub fn new(c: &'a mut Compiler) -> MountAstIntoNamespace<'a> {
        MountAstIntoNamespace { c, step: StepState::default() }
    }
}

impl CompilerStep for MountAstIntoNamespace<'_> {
    fn run(&mut self) -> CResult<()> {
        self.c.log.debug("  MountAstIntoNamespace");
        let kit = self.c.ast.unwrap_or_else(|| throw("java.lang.NullPointerException", "compiler.ast"));
        self.map_types(kit);
        self.c.ns.mount(KitRef::Def(kit))?;
        self.c.quit_if_errors()
    }
}

impl MountAstIntoNamespace<'_> {
    fn map_types(&mut self, kit: crate::ast::KitDefId) {
        let mut map = HashMap::new();
        let types = self.c.ns.ast.kit(kit).types.clone();
        for t in types {
            let def = self.c.ns.ast.type_def(t);
            if map.contains_key(&def.name) {
                let (msg, loc) = (format!("Duplicate type name '{}'", def.name), def.loc().clone());
                self.c.err_loc(&msg, Some(loc));
            } else {
                map.insert(def.name.clone(), t);
            }
        }
        self.c.ns.ast.kit_mut(kit).types_by_name = Some(map);
    }
}
