//
// Copyright (c) 2009 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//

//! Port of `sedonac.analysis.DeadCodeAnalysis`.

use super::control_flow_graph::{BlockIndex, ControlFlowGraph};
use crate::compiler::Compiler;
use crate::compiler_exception::CResult;
use crate::compiler_step::{CompilerStep, StepState};
use crate::location::Location;
use crate::namespace::throw;
use std::cmp::Ordering;
use std::collections::HashSet;

/// Search for unreachable (i.e. "dead") code.  Dead code is reported as a
/// warning.  If the method does not exit (due to detection of an infinite
/// loop), that is reported as an error.
pub struct DeadCodeAnalysis<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
    pub cfg: &'a ControlFlowGraph,
}

impl<'a> DeadCodeAnalysis<'a> {
    pub fn new(c: &'a mut Compiler, cfg: &'a ControlFlowGraph) -> DeadCodeAnalysis<'a> {
        DeadCodeAnalysis { c, step: StepState::default(), cfg }
    }
}

impl CompilerStep for DeadCodeAnalysis<'_> {
    fn run(&mut self) -> CResult<()> {
        // Begin by assuming all blocks are dead
        let mut dead_blocks: Vec<BlockIndex> = self.cfg.as_set();
        let mut live_blocks: Vec<BlockIndex> = Vec::new();
        let mut live_set: HashSet<BlockIndex> = HashSet::new();

        let mut iter = self.cfg.depth_first_iterator();
        while iter.has_next() {
            let o = iter.next(self.cfg);
            dead_blocks.retain(|&b| b != o);
            if live_set.insert(o) {
                live_blocks.push(o);
            }
        }

        if dead_blocks.is_empty() {
            return Ok(());
        }

        // The original sorts arrays made from identity-hashed HashSets (TimSort, stable);
        // only blocks whose first statements share a location could expose that order.
        let mut dead = dead_blocks;
        dead.sort_by(|a, b| self.compare(*a, *b));
        let mut alive = live_blocks;
        alive.sort_by(|a, b| self.compare(*a, *b));

        self.report_dead_ranges(&dead, &alive);
        Ok(())
    }
}

impl DeadCodeAnalysis<'_> {
    /// This method iterates the dead blocks and reports ranges of contiguous
    /// dead blocks instead of each one individually.  It works under the
    /// premise that a set of dead blocks is contiguous if there is no alive
    /// block in between them.
    fn report_dead_ranges(&mut self, dead: &[BlockIndex], alive: &[BlockIndex]) {
        let mut start = 0;
        loop {
            let mut end = start + 1;
            'outer: while end < dead.len() {
                for &a in alive {
                    if self.between(dead[start], a, dead[end]) {
                        break 'outer;
                    }
                }
                end += 1;
            }
            self.report_range(dead[start], dead[end - 1]);
            start = end;
            if start >= dead.len() {
                break;
            }
        }
    }

    fn report_range(&mut self, start: BlockIndex, end: BlockIndex) {
        // If method doesn't exit, we'll report this as an error
        if start == self.cfg.exit() {
            let m = self.c.ns.ast.slot(self.cfg.method);
            let msg = format!("Method '{}' never exits", m.qname);
            let loc = m.loc().clone();
            self.c.err_loc(&msg, Some(loc));
        } else {
            let start_loc = self.first_loc(start).clone();
            let end_loc = self.last_loc(end).clone();

            let mut sb = start_loc.to_string();
            if start_loc.compare_to(&end_loc) != Ordering::Equal {
                sb.push_str(&format!(" - {}:{}", end_loc.line, end_loc.col));
            }
            sb.push_str(": Dead Code");
            self.c.warn(&sb);
        }
    }

    fn first_loc(&self, b: BlockIndex) -> &Location {
        match self.cfg.block(b).first_stmt() {
            Some(s) => &self.c.ns.ast.stmt(s).loc,
            None => throw("java.lang.NullPointerException", "BasicBlock.getFirstStmt()"),
        }
    }

    fn last_loc(&self, b: BlockIndex) -> &Location {
        match self.cfg.block(b).last_stmt() {
            Some(s) => &self.c.ns.ast.stmt(s).loc,
            None => throw("java.lang.NullPointerException", "BasicBlock.getLastStmt()"),
        }
    }

    /// `(start < test < end)`.  The comparison is based on location.  If end is the exit
    /// block, we always return true so that it is handled as an individual block in range
    /// reporting.
    fn between(&self, start: BlockIndex, test: BlockIndex, end: BlockIndex) -> bool {
        // Force a method exit block to be handled separately.
        if end == self.cfg.exit() {
            return true;
        }

        self.compare(start, test) == Ordering::Less && self.compare(test, end) == Ordering::Less
    }

    /// `BlockComparator.compare`: by the location of the first statement, the exit block
    /// last.  (The original never compares a block with itself; `Equal` there keeps
    /// Rust's sort happy.)
    fn compare(&self, b1: BlockIndex, b2: BlockIndex) -> Ordering {
        if b1 == b2 {
            return Ordering::Equal;
        }
        let exit = self.cfg.exit();
        if b1 == exit {
            Ordering::Greater
        } else if b2 == exit {
            Ordering::Less
        } else {
            self.first_loc(b1).compare_to(self.first_loc(b2))
        }
    }
}
