//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   4 Mar 07  Brian Frank  Creation
//

//! Port of `sedonac.asm.KitAsm`.

use crate::ast::KitDefId;
use crate::compiler::Compiler;
use crate::compiler_exception::CResult;
use super::TypeAsm;
use crate::ir::{IrKit, IrKitId};

/// KitAsm translates the AST `KitDef` into an `IrKit` (setting each `TypeDef.ir`).
pub struct KitAsm<'a> {
    pub c: &'a mut Compiler,
    pub ast: Option<KitDefId>,
    pub ir: Option<IrKitId>,
}

impl<'a> KitAsm<'a> {
    pub fn new(c: &'a mut Compiler) -> KitAsm<'a> {
        KitAsm { c, ast: None, ir: None }
    }

    /// `assemble()`
    pub fn assemble(&mut self) -> CResult<IrKitId> {
        self.init();
        self.asm_types()?;
        Ok(self.ir.unwrap_or_else(|| crate::namespace::illegal_state()))
    }

    fn init(&mut self) {
        let ast = self.c.ast.unwrap_or_else(|| crate::namespace::throw("java.lang.NullPointerException", "compiler.ast"));
        self.ast = Some(ast);
        let k = self.c.ns.ast.kit(ast);
        let kit = IrKit { name: k.name.clone(), version: k.version.clone(), ..IrKit::default() };
        self.ir = Some(self.c.ns.ir.add_kit(kit));
    }

    fn asm_types(&mut self) -> CResult<()> {
        let ast = self.ast.unwrap_or_else(|| crate::namespace::illegal_state());
        let kit = self.ir.unwrap_or_else(|| crate::namespace::illegal_state());
        let types = self.c.ns.ast.kit(ast).types.clone();
        let mut ir_types = Vec::with_capacity(types.len());
        for ast_type in types {
            let ir_type = TypeAsm::new(&mut *self.c, kit).assemble(ast_type)?;
            self.c.ns.ast.type_def_mut(ast_type).ir = Some(ir_type);
            ir_types.push(ir_type);
            self.c.ns.ir.kit_mut(kit).types = ir_types.clone();
        }
        Ok(())
    }
}
