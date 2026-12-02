//
// Copyright (c) 2012 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//

//! Port of `sedonac.analysis.AssignmentAnalysis` (declared abstract in Java, with no
//! subclass; nothing in the compiler runs it).

use super::cfg_step::{CfgStep, DefinedSets};
use super::control_flow_graph::{BlockIndex, ControlFlowGraph};
use super::definite_assignment_analysis::intersect;
use crate::ast::{expr, ExprId, ExprKind, StmtId, StmtKind};
use crate::compiler::Compiler;
use crate::compiler_exception::CResult;
use crate::compiler_step::{CompilerStep, StepState};
use crate::namespace::{throw, Namespace};
use std::collections::{HashMap, HashSet};

/// `AssignmentAnalysis`: computes the assigned-in / at / out sets of every block.
pub struct AssignmentAnalysis<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
    pub cfg: &'a ControlFlowGraph,
    changed: bool,
    /// `blockMap` (only looked up)
    block_map: HashMap<BlockIndex, DefinedSets>,
    /// `curBlockSets` (taken out of `block_map` while its block is analyzed)
    pub cur_block_sets: DefinedSets,
}

impl<'a> AssignmentAnalysis<'a> {
    pub fn new(c: &'a mut Compiler, cfg: &'a ControlFlowGraph) -> AssignmentAnalysis<'a> {
        AssignmentAnalysis { c, step: StepState::default(), cfg, changed: false, block_map: HashMap::new(), cur_block_sets: DefinedSets::default() }
    }

    /// `getBlockSets(b)`
    pub fn get_block_sets(&self, b: BlockIndex) -> Option<&DefinedSets> {
        self.block_map.get(&b)
    }

    /// `preAnalyze()`
    fn pre_analyze(&mut self) {}

    /// `postAnalyze()`
    fn post_analyze(&mut self) {}

    /// `analyzeAssignments()`
    fn analyze_assignments(&mut self) {
        self.changed = true;
        while self.changed {
            self.changed = false;
            let mut iter = self.cfg.reverse_postorder_iterator();
            while iter.has_next() {
                let b = iter.next(self.cfg);
                self.cur_block_sets = match self.block_map.remove(&b) {
                    Some(s) => s,
                    None => {
                        self.changed = true;
                        DefinedSets::default()
                    }
                };
                self.compute_assigned_in(b);
                self.analyze_block(b);
                self.compute_assigned_out();
                let cur = std::mem::take(&mut self.cur_block_sets);
                self.block_map.insert(b, cur);
            }
        }
    }

    /// The set of variables that are assigned when `b` is entered is the intersection of
    /// all the `defOut` sets for all of `b`'s predecessors.
    fn compute_assigned_in(&mut self, b: BlockIndex) {
        // no defIn for entry block
        if b == self.cfg.entry() {
            return;
        }

        let mut solution: Option<HashSet<StmtId>> = None;
        for &pred in &self.cfg.block(b).back_edges {
            // Skip if block jumps back to itself
            if pred == b {
                continue;
            }
            // Skip if we haven't seen this predecessor yet
            let pred_sets = match self.block_map.get(&pred) {
                None => continue,
                Some(s) => s,
            };
            match &mut solution {
                None => solution = Some(pred_sets.def_out.clone()),
                Some(s) => {
                    intersect(s, &pred_sets.def_out);
                }
            }
            // short-circuit if intersection becomes empty set
            if solution.as_ref().is_some_and(|s| s.is_empty()) {
                break;
            }
        }

        let solution = solution.unwrap_or_else(|| throw("java.lang.NullPointerException", "solution"));
        let cur = &mut self.cur_block_sets;
        if solution.len() != cur.def_in.len() || cur.def_in.iter().any(|v| !solution.contains(v)) {
            self.changed = true;
            cur.def_in = solution;
        }
    }

    /// defOut = union(defIn, defAt)
    fn compute_assigned_out(&mut self) {
        let cur = &mut self.cur_block_sets;
        let mut out = cur.def_in.clone();
        out.extend(cur.def_at.iter().copied());
        cur.def_out = out;
    }
}

impl CompilerStep for AssignmentAnalysis<'_> {
    fn run(&mut self) -> CResult<()> {
        self.pre_analyze();
        self.analyze_assignments();
        self.post_analyze();
        Ok(())
    }
}

impl CfgStep for AssignmentAnalysis<'_> {
    fn cfg_ns(&self) -> &Namespace {
        &self.c.ns
    }

    fn cfg(&self) -> &ControlFlowGraph {
        self.cfg
    }

    fn local_def_stmt(&mut self, local_def: StmtId) {
        let init = self.c.ns.ast.local_def(local_def).init;
        if init.is_some() {
            self.cur_block_sets.def_at.insert(local_def);
        }
        // super.localDefStmt(localDef)
        self.do_expr(init);
    }

    fn for_each_stmt(&mut self, for_each: StmtId) {
        if let StmtKind::Foreach { local, array, length, .. } = self.c.ns.ast.stmt(for_each).kind {
            // By definition, the iterating variable is always defined
            self.cur_block_sets.def_at.insert(local);
            self.do_expr(Some(array));
            self.do_expr(length);
        }
    }

    fn assign_expr(&mut self, e: ExprId) {
        let (lhs, rhs) = match self.c.ns.ast.expr(e).kind {
            ExprKind::Binary { lhs, rhs, .. } => (lhs, rhs),
            ref other => throw("java.lang.ClassCastException", other.class_name()),
        };
        let l = self.c.ns.ast.expr(lhs);
        match l.id {
            expr::LOCAL => {
                // var = <expr>
                let def = match l.kind {
                    ExprKind::Local { def, .. } => def,
                    ref other => throw("java.lang.ClassCastException", other.class_name()),
                };
                self.do_expr(Some(rhs));
                self.cur_block_sets.def_at.insert(def);
            }
            expr::INDEX => {
                // array[<expr>] = <expr>
                self.do_expr(Some(lhs));
                self.do_expr(Some(rhs));
            }
            expr::FIELD | expr::PARAM => self.do_expr(Some(rhs)),
            other => {
                let ns = &self.c.ns;
                throw(
                    "java.lang.IllegalStateException",
                    format!("Unhandled assignment: {} {}\n{}", other, ns.expr_to_string(e), ns.ast.expr(e).loc),
                )
            }
        }
    }
}
