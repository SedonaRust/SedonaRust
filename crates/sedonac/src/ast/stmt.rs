//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   16 Aug 06  Brian Frank  Creation
//

//! Port of `sedonac.ast.Stmt` and its nested subclasses.
//!
//! A [`Stmt`] is the common part (`loc`, `id`, `label`, `mark`) plus a [`StmtKind`] with
//! the subclass fields.  Statements live in [`super::Ast::stmts`] because other nodes point
//! at them (`Expr.Local.def`, `Stmt.Goto.destStmt`, `Stmt.For.init`, `Stmt.Foreach.local`).

use super::{Ast, BlockId, ExprId, StmtId};
use crate::location::Location;
use crate::namespace::{throw, TypeRef};

pub const EXPR_STMT: i32 = 1;
pub const LOCAL_DEF: i32 = 2;
pub const RETURN: i32 = 3;
pub const IF: i32 = 4;
pub const FOR: i32 = 5;
pub const FOREACH: i32 = 6;
pub const WHILE: i32 = 7;
pub const DO_WHILE: i32 = 8;
pub const BREAK: i32 = 9;
pub const CONTINUE: i32 = 10;
pub const ASSERT: i32 = 11;
pub const GOTO: i32 = 12;
pub const SWITCH: i32 = 13;

/// `Stmt.LocalDef` (also a `VarDef`).
#[derive(Debug, Clone)]
pub struct LocalDef {
    pub index: i32,
    pub ty: TypeRef,
    pub name: String,
    pub init: Option<ExprId>,
    /// flag used in ResolveExpr
    pub declared: bool,
}

/// `Stmt.Case`: an `AstNode` owned by its `Switch`.
#[derive(Debug, Clone)]
pub struct Case {
    pub loc: Location,
    pub label: ExprId,
    pub block: Option<BlockId>,
}

/// The subclass of a [`Stmt`] and its fields.
#[derive(Debug, Clone)]
pub enum StmtKind {
    /// `Stmt.ExprStmt`
    ExprStmt { expr: ExprId },
    /// `Stmt.LocalDef`
    LocalDef(LocalDef),
    /// `Stmt.Return`; `foreach_depth` is for stack balancing
    Return { expr: Option<ExprId>, foreach_depth: i32 },
    /// `Stmt.If`
    If { cond: ExprId, true_block: BlockId, false_block: Option<BlockId> },
    /// `Stmt.For`; `init` is a statement (often a `LocalDef`)
    For { init: Option<StmtId>, cond: Option<ExprId>, update: Option<ExprId>, block: BlockId },
    /// `Stmt.Foreach`; `local` is a `LocalDef` statement
    Foreach { local: StmtId, array: ExprId, length: Option<ExprId>, block: BlockId },
    /// `Stmt.While` (the original's walk tolerates a null cond)
    While { cond: Option<ExprId>, block: BlockId },
    /// `Stmt.DoWhile` (the original's walk tolerates a null cond)
    DoWhile { cond: Option<ExprId>, block: BlockId },
    /// `Stmt.Break`
    Break,
    /// `Stmt.Continue`
    Continue,
    /// `Stmt.Assert`
    Assert { cond: ExprId },
    /// `Stmt.Goto`; `op` is the index of the jump in `CodeAsm.code` once assembled
    Goto { dest_label: String, dest_stmt: Option<StmtId>, op: Option<usize> },
    /// `Stmt.Switch`
    Switch { cond: ExprId, cases: Vec<Case>, default_block: Option<BlockId> },
}

impl StmtKind {
    /// The `Stmt.id` constant of this kind.
    pub fn id(&self) -> i32 {
        match self {
            StmtKind::ExprStmt { .. } => EXPR_STMT,
            StmtKind::LocalDef(_) => LOCAL_DEF,
            StmtKind::Return { .. } => RETURN,
            StmtKind::If { .. } => IF,
            StmtKind::For { .. } => FOR,
            StmtKind::Foreach { .. } => FOREACH,
            StmtKind::While { .. } => WHILE,
            StmtKind::DoWhile { .. } => DO_WHILE,
            StmtKind::Break => BREAK,
            StmtKind::Continue => CONTINUE,
            StmtKind::Assert { .. } => ASSERT,
            StmtKind::Goto { .. } => GOTO,
            StmtKind::Switch { .. } => SWITCH,
        }
    }

    /// `getClass().getName()`
    pub fn class_name(&self) -> &'static str {
        match self {
            StmtKind::ExprStmt { .. } => "sedonac.ast.Stmt$ExprStmt",
            StmtKind::LocalDef(_) => "sedonac.ast.Stmt$LocalDef",
            StmtKind::Return { .. } => "sedonac.ast.Stmt$Return",
            StmtKind::If { .. } => "sedonac.ast.Stmt$If",
            StmtKind::For { .. } => "sedonac.ast.Stmt$For",
            StmtKind::Foreach { .. } => "sedonac.ast.Stmt$Foreach",
            StmtKind::While { .. } => "sedonac.ast.Stmt$While",
            StmtKind::DoWhile { .. } => "sedonac.ast.Stmt$DoWhile",
            StmtKind::Break => "sedonac.ast.Stmt$Break",
            StmtKind::Continue => "sedonac.ast.Stmt$Continue",
            StmtKind::Assert { .. } => "sedonac.ast.Stmt$Assert",
            StmtKind::Goto { .. } => "sedonac.ast.Stmt$Goto",
            StmtKind::Switch { .. } => "sedonac.ast.Stmt$Switch",
        }
    }
}

/// `sedonac.ast.Stmt`
#[derive(Debug, Clone)]
pub struct Stmt {
    pub loc: Location,
    /// `final int id`
    pub id: i32,
    /// if labeled as goto destination
    pub label: Option<String>,
    /// CodeAsm opcode index
    pub mark: i32,
    pub kind: StmtKind,
}

impl Stmt {
    pub fn new(loc: Location, kind: StmtKind) -> Stmt {
        Stmt { loc, id: kind.id(), label: None, mark: -1, kind }
    }

    /// `new Stmt.LocalDef(loc, type, name, init)`
    pub fn new_local_def(loc: Location, ty: TypeRef, name: impl Into<String>, init: Option<ExprId>) -> Stmt {
        Stmt::new(loc, StmtKind::LocalDef(LocalDef { index: 0, ty, name: name.into(), init, declared: false }))
    }

    /// `Stmt.LocalDef.isLocal(stmt, name)`: this statement if it is a local named `name`.
    pub fn is_local(&self, name: &str) -> bool {
        matches!(&self.kind, StmtKind::LocalDef(l) if l.name == name)
    }
}

impl Ast {
    /// The `LocalDef` fields of a statement (`ClassCastException` otherwise).
    pub fn local_def(&self, id: StmtId) -> &LocalDef {
        match &self.stmt(id).kind {
            StmtKind::LocalDef(l) => l,
            other => throw("java.lang.ClassCastException", format!("{} cannot be cast to sedonac.ast.Stmt$LocalDef", other.class_name())),
        }
    }

    pub fn local_def_mut(&mut self, id: StmtId) -> &mut LocalDef {
        match &mut self.stmt_mut(id).kind {
            StmtKind::LocalDef(l) => l,
            other => throw("java.lang.ClassCastException", format!("{} cannot be cast to sedonac.ast.Stmt$LocalDef", other.class_name())),
        }
    }

    /// `Stmt.LocalDef.isLocal(stmt, name)`
    pub fn is_local(&self, stmt: Option<StmtId>, name: &str) -> Option<StmtId> {
        let stmt = stmt?;
        if self.stmt(stmt).is_local(name) {
            Some(stmt)
        } else {
            None
        }
    }

    /// `stmt.isExit()`
    pub fn stmt_is_exit(&self, id: StmtId) -> bool {
        match &self.stmt(id).kind {
            StmtKind::Return { .. } | StmtKind::Goto { .. } => true,
            StmtKind::If { true_block, false_block, .. } => match false_block {
                None => false,
                Some(f) => self.block_is_exit(*true_block) && self.block_is_exit(*f),
            },
            StmtKind::Switch { cases, default_block, .. } => {
                let default_block = match default_block {
                    None => return false,
                    Some(d) => *d,
                };
                for c in cases {
                    if let Some(b) = c.block {
                        if !self.block_is_exit(b) {
                            return false;
                        }
                    }
                }
                self.block_is_exit(default_block)
            }
            _ => false,
        }
    }
}
