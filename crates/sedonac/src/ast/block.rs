//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   16 Aug 06  Brian Frank  Creation
//

//! Port of `sedonac.ast.Block` (also a `LocalScope`).

use super::{Ast, BlockId, StmtId, StmtKind};
use crate::location::Location;
use crate::namespace::Namespace;

/// `sedonac.ast.Block`: a list of statements.  Steps insert and remove statements in
/// place (`Normalize`, `InstanceInit`), so this is a plain `Vec`.
#[derive(Debug, Clone)]
pub struct Block {
    pub loc: Location,
    pub stmts: Vec<StmtId>,
}

impl Block {
    pub fn new(loc: Location) -> Block {
        Block { loc, stmts: Vec::new() }
    }

    pub fn is_empty(&self) -> bool {
        self.stmts.is_empty()
    }

    /// `add(stmt)`
    pub fn add(&mut self, stmt: StmtId) {
        self.stmts.push(stmt);
    }

    /// `add(index, stmt)`
    pub fn add_at(&mut self, index: usize, stmt: StmtId) {
        self.stmts.insert(index, stmt);
    }
}

impl Ast {
    /// `Block.getLocals()`: the `LocalDef` statements directly in the block.
    pub fn block_get_locals(&self, b: BlockId) -> Vec<StmtId> {
        self.block(b).stmts.iter().copied().filter(|s| matches!(self.stmt(*s).kind, StmtKind::LocalDef(_))).collect()
    }

    /// `Block.resolveLocal(name)`
    pub fn block_resolve_local(&self, b: BlockId, name: &str) -> Option<StmtId> {
        self.block(b).stmts.iter().copied().find(|s| self.stmt(*s).is_local(name))
    }

    /// `Block.isExit()`: is the last statement an exit.
    pub fn block_is_exit(&self, b: BlockId) -> bool {
        match self.block(b).stmts.last() {
            None => false,
            Some(s) => self.stmt_is_exit(*s),
        }
    }
}

impl Namespace {
    /// `Block.maxStack()`
    pub fn block_max_stack(&self, b: BlockId) -> i32 {
        let mut stack = 0;
        for s in &self.ast.block(b).stmts {
            stack = stack.max(self.stmt_max_stack(*s));
        }
        stack
    }

    /// `Stmt.maxStack()`
    pub fn stmt_max_stack(&self, s: StmtId) -> i32 {
        self.stmt_max_stack_impl(s)
    }
}
