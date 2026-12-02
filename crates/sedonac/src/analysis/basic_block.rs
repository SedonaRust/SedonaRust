//
// Copyright (c) 2009 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//

//! Port of `sedonac.analysis.BasicBlock`.

use super::control_flow_graph::BlockIndex;
use crate::ast::StmtId;
use std::sync::atomic::{AtomicI32, Ordering};

/// `private static int gid`: ids are unique across the whole process, as in the original.
static GID: AtomicI32 = AtomicI32::new(0);

/// A basic block: an ordered list of statements with its edges.  Blocks live in
/// [`super::ControlFlowGraph::arena`]; edges are arena indices.  `stmts` may hold
/// statements the graph builder allocated (see [`super::ControlFlowGraph::make`]).
#[derive(Debug, Clone)]
pub struct BasicBlock {
    pub id: i32,
    /// Ordered list of statements in this basic block.
    pub stmts: Vec<StmtId>,
    pub back_edges: Vec<BlockIndex>,
    pub jump_edges: Vec<BlockIndex>,
}

impl BasicBlock {
    /// `new BasicBlock()`: takes the next global id.
    pub fn new() -> BasicBlock {
        let id = GID.fetch_add(1, Ordering::SeqCst);
        BasicBlock { id, stmts: Vec::new(), back_edges: Vec::new(), jump_edges: Vec::new() }
    }
}

impl BasicBlock {
    /// `hasStmts()`
    pub fn has_stmts(&self) -> bool {
        !self.stmts.is_empty()
    }

    /// `getFirstStmt()`
    pub fn first_stmt(&self) -> Option<StmtId> {
        self.stmts.first().copied()
    }

    /// `getLastStmt()`
    pub fn last_stmt(&self) -> Option<StmtId> {
        self.stmts.last().copied()
    }
}

impl Default for BasicBlock {
    fn default() -> Self {
        BasicBlock::new()
    }
}
