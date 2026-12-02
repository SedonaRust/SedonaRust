//
// Original Work:
//   Copyright (c) 2006, Brian Frank and Andy Frank
// 
// Derivative Work:
//   Copyright (c) 2007 Tridium, Inc.
//   Licensed under the Academic Free License version 3.0
//
// History:
//   28 Mar 07  Brian Frank  Creation
//

//! Port of `sedonac.steps.OrderAstTypes`.
//!
//! Extends `OrderTypes`: orders the AST types with [`super::order_types`].

use crate::compiler::Compiler;
use crate::compiler_exception::CResult;
use crate::compiler_step::{CompilerStep, StepState};
use crate::namespace::{throw, TypeRef};

/// OrderAstTypes orders the AST TypeDef list
pub struct OrderAstTypes<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
}

impl<'a> OrderAstTypes<'a> {
    pub fn new(c: &'a mut Compiler) -> OrderAstTypes<'a> {
        OrderAstTypes { c, step: StepState::default() }
    }
}

impl CompilerStep for OrderAstTypes<'_> {
    fn run(&mut self) -> CResult<()> {
        let kit = self.c.ast.unwrap_or_else(|| throw("java.lang.NullPointerException", "compiler.ast"));
        let mut types: Vec<TypeRef> = self.c.ns.ast.kit(kit).types.iter().map(|t| TypeRef::Def(*t)).collect();
        // `order` sorts the array in place, also when it then fails
        let r = super::order_types::order(self.c, &mut types);
        self.c.ns.ast.kit_mut(kit).types = types
            .into_iter()
            .map(|t| match t {
                TypeRef::Def(id) => id,
                _ => throw("java.lang.ArrayStoreException", "not a TypeDef"),
            })
            .collect();
        r
    }
}
