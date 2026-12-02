//
// Copyright (c) 2009 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//

//! Port of `sedonac.analysis.ReversePostorderIterator`.

use super::control_flow_graph::{BlockIndex, ControlFlowGraph};
use std::collections::{HashSet, VecDeque};

/// Iterates a CFG by visiting nodes in reverse-postorder (as the original implements it:
/// a breadth-first queue that skips visited and already queued blocks).
#[derive(Debug, Clone)]
pub struct ReversePostorderIterator {
    pub visited: HashSet<BlockIndex>,
    pub queue: VecDeque<BlockIndex>,
}

impl ReversePostorderIterator {
    /// `new ReversePostorderIterator(cfg)`: start at the entry block.
    pub fn new(cfg: &ControlFlowGraph) -> ReversePostorderIterator {
        ReversePostorderIterator::from_block(cfg.entry())
    }

    /// `new ReversePostorderIterator(block)`
    pub fn from_block(block: BlockIndex) -> ReversePostorderIterator {
        let mut queue = VecDeque::new();
        queue.push_back(block);
        ReversePostorderIterator { visited: HashSet::new(), queue }
    }

    /// `hasNext()`
    pub fn has_next(&self) -> bool {
        !self.queue.is_empty()
    }

    /// `next()` (`NoSuchElementException` when exhausted).
    pub fn next(&mut self, cfg: &ControlFlowGraph) -> BlockIndex {
        let result = match self.queue.pop_front() {
            Some(b) => b,
            None => panic!("java.util.NoSuchElementException"),
        };
        self.visited.insert(result);

        for &o in &cfg.block(result).jump_edges {
            if !self.visited.contains(&o) && !self.queue.contains(&o) {
                self.queue.push_back(o);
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
