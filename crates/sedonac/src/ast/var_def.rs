//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   16 Aug 06  Brian Frank  Creation
//

//! Ports of the interfaces `sedonac.ast.VarDef` (implemented by `ParamDef` and
//! `Stmt.LocalDef`) and `sedonac.ast.LocalScope` (implemented by `Block`, `Stmt.For` and
//! `Stmt.Foreach`).

use super::{Ast, BlockId, ParamDefId, StmtId, StmtKind};
use crate::namespace::TypeRef;

/// A `VarDef`: a parameter or a local variable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VarRef {
    Param(ParamDefId),
    /// a `Stmt.LocalDef`
    Local(StmtId),
}

/// A `LocalScope`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScopeRef {
    Block(BlockId),
    /// a `Stmt.For`
    For(StmtId),
    /// a `Stmt.Foreach`
    Foreach(StmtId),
}

impl Ast {
    /// `VarDef.index()`
    pub fn var_index(&self, v: VarRef) -> i32 {
        match v {
            VarRef::Param(p) => self.param(p).index,
            VarRef::Local(l) => self.local_def(l).index,
        }
    }

    /// `VarDef.type()`
    pub fn var_type(&self, v: VarRef) -> TypeRef {
        match v {
            VarRef::Param(p) => self.param(p).ty,
            VarRef::Local(l) => self.local_def(l).ty,
        }
    }

    /// `VarDef.name()`
    pub fn var_name(&self, v: VarRef) -> &str {
        match v {
            VarRef::Param(p) => &self.param(p).name,
            VarRef::Local(l) => &self.local_def(l).name,
        }
    }

    /// The `LocalScope` of a statement, if it is one (`stmt instanceof LocalScope`).
    pub fn stmt_scope(&self, s: StmtId) -> Option<ScopeRef> {
        match self.stmt(s).kind {
            StmtKind::For { .. } => Some(ScopeRef::For(s)),
            StmtKind::Foreach { .. } => Some(ScopeRef::Foreach(s)),
            _ => None,
        }
    }

    /// `LocalScope.getLocals()`
    pub fn scope_get_locals(&self, scope: ScopeRef) -> Vec<StmtId> {
        match scope {
            ScopeRef::Block(b) => self.block_get_locals(b),
            ScopeRef::For(s) => match &self.stmt(s).kind {
                StmtKind::For { init: Some(init), .. } if matches!(self.stmt(*init).kind, StmtKind::LocalDef(_)) => vec![*init],
                _ => Vec::new(),
            },
            ScopeRef::Foreach(s) => match &self.stmt(s).kind {
                StmtKind::Foreach { local, .. } => vec![*local],
                _ => Vec::new(),
            },
        }
    }

    /// `LocalScope.resolveLocal(name)`
    pub fn scope_resolve_local(&self, scope: ScopeRef, name: &str) -> Option<StmtId> {
        match scope {
            ScopeRef::Block(b) => self.block_resolve_local(b, name),
            ScopeRef::For(s) => match &self.stmt(s).kind {
                StmtKind::For { init, .. } => self.is_local(*init, name),
                _ => None,
            },
            ScopeRef::Foreach(s) => match &self.stmt(s).kind {
                StmtKind::Foreach { local, .. } => self.is_local(Some(*local), name),
                _ => None,
            },
        }
    }
}
