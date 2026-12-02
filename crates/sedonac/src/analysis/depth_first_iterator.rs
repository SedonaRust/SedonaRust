//
// Copyright (c) 2009 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//

//! Port of `sedonac.analysis.DepthFirstIterator`.

use super::control_flow_graph::{BlockIndex, ControlFlowGraph};
use std::collections::HashSet;

/// Iterates the basic blocks of a CFG in depth-first order.
///
/// As in the original, a block can be pushed more than once before it is visited (the
/// `visited` check happens when its predecessor is popped), so it may be returned more
/// than once.
#[derive(Debug, Clone)]
pub struct DepthFirstIterator {
    pub visited: HashSet<BlockIndex>,
    pub stack: Vec<BlockIndex>,
}

impl DepthFirstIterator {
    /// `new DepthFirstIterator(cfg)`: start at the entry block.
    pub fn new(cfg: &ControlFlowGraph) -> DepthFirstIterator {
        DepthFirstIterator::from_block(cfg.entry())
    }

    /// `new DepthFirstIterator(block)`
    pub fn from_block(block: BlockIndex) -> DepthFirstIterator {
        DepthFirstIterator { visited: HashSet::new(), stack: vec![block] }
    }

    /// `hasNext()`
    pub fn has_next(&self) -> bool {
        !self.stack.is_empty()
    }

    /// `next()` (`EmptyStackException` when exhausted).
    pub fn next(&mut self, cfg: &ControlFlowGraph) -> BlockIndex {
        let result = match self.stack.pop() {
            Some(b) => b,
            None => panic!("java.util.EmptyStackException"),
        };
        self.visited.insert(result);
        for &o in &cfg.block(result).jump_edges {
            if !self.visited.contains(&o) {
                self.stack.push(o);
            }
        }
        result
    }

    /// `hasNext() ? next() : null`
    pub fn next_block(&mut self, cfg: &ControlFlowGraph) -> Option<BlockIndex> {
        if self.has_next() {
            Some(self.next(cfg))
        } else {
            None
        }
    }
}
