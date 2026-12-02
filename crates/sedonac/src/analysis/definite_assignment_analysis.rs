//
// Copyright (c) 2009 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//

//! Port of `sedonac.analysis.DefiniteAssignmentAnalysis`.

use super::control_flow_graph::{BlockIndex, ControlFlowGraph};
use crate::ast::{expr, ExprId, ExprKind, StmtId, StmtKind};
use crate::compiler::Compiler;
use crate::compiler_exception::CResult;
use crate::compiler_step::{CompilerStep, StepState};
use crate::namespace::throw;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

/// A variable in the defined sets: the `Stmt.LocalDef` of a local (the only `VarDef`s
/// the analysis adds: `LocalDef` statements, `Foreach.local` and `Expr.Local.def`).
type Var = StmtId;

/// `DefinedSets`
#[derive(Debug, Clone, Default)]
struct DefinedSets {
    def_in: HashSet<Var>,
    def_at: HashSet<Var>,
    def_out: HashSet<Var>,
}

/// Checks for definite assignment of all local variables declared in
/// a method.
pub struct DefiniteAssignmentAnalysis<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
    pub cfg: &'a ControlFlowGraph,
    /// `map`: block -> sets (only looked up)
    map: HashMap<BlockIndex, DefinedSets>,
    /// `errs`: local def -> first `Expr.Local` reading it unassigned.  A Java `HashMap`
    /// whose values are sorted by location before they are reported; insertion order
    /// stands in for its iteration order (only equal locations could tell them apart).
    errs: Vec<(Var, ExprId)>,
    changed: bool,
    /// the block being analyzed (`curBlockSets` is `map[cur_block]`)
    cur: DefinedSets,
}

impl<'a> DefiniteAssignmentAnalysis<'a> {
    pub fn new(c: &'a mut Compiler, cfg: &'a ControlFlowGraph) -> DefiniteAssignmentAnalysis<'a> {
        DefiniteAssignmentAnalysis {
            c,
            step: StepState::default(),
            cfg,
            map: HashMap::new(),
            errs: Vec::new(),
            changed: false,
            cur: DefinedSets::default(),
        }
    }
}

impl CompilerStep for DefiniteAssignmentAnalysis<'_> {
    /// Iterates over the CFG in reverse-postorder to determine what variables
    /// are definitely assigned in, at, and after each block.  It is necessary
    /// to iterate the CFG multiple times because of goto statements. We stop
    /// when no more changes are detected.
    fn run(&mut self) -> CResult<()> {
        self.changed = true;
        while self.changed {
            self.changed = false;
            let mut iter = self.cfg.reverse_postorder_iterator();
            while iter.has_next() {
                let b = iter.next(self.cfg);
                // curBlockSets is the map's object: take it out while it is worked on
                self.cur = match self.map.remove(&b) {
                    Some(s) => s,
                    None => {
                        self.changed = true;
                        DefinedSets::default()
                    }
                };
                self.compute_defined_in(b);
                self.analyze_block(b);
                self.compute_defined_out();
                let cur = std::mem::take(&mut self.cur);
                self.map.insert(b, cur);
            }
        }
        self.report_errors();
        Ok(())
    }
}

impl DefiniteAssignmentAnalysis<'_> {
    /// Report errors sorted by location
    fn report_errors(&mut self) {
        if self.errs.is_empty() {
            return;
        }
        let mut e: Vec<ExprId> = self.errs.iter().map(|(_, l)| *l).collect();
        {
            let ast = &self.c.ns.ast;
            e.sort_by(|a, b| ast.expr(*a).loc.compare_to(&ast.expr(*b).loc));
        }
        for l in e {
            let x = self.c.ns.ast.expr(l);
            let name = x.kind.name_expr().map(|n| n.name.clone()).unwrap_or_default();
            let msg = format!("Local variable '{}' may not have been initalized", name);
            let loc = x.loc.clone();
            self.c.err_loc(&msg, Some(loc));
        }
    }

    /// The set of variables that are definitely assigned when `b` is
    /// entered is the intersection of all the `defOut` sets for all
    /// of `b`'s predecessors.
    fn compute_defined_in(&mut self, b: BlockIndex) {
        // no defIn for entry block
        if b == self.cfg.entry() {
            return;
        }

        let mut solution: Option<HashSet<Var>> = None;
        for &pred in &self.cfg.block(b).back_edges {
            // Skip if block jumps back to itself
            if pred == b {
                continue;
            }

            // Skip if we haven't seen this predecessor yet
            let pred_sets = match self.map.get(&pred) {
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

        // Now, determine if defIn changed.
        if solution.len() != self.cur.def_in.len() || self.cur.def_in.iter().any(|v| !solution.contains(v)) {
            self.changed = true;
            self.cur.def_in = solution;
        }
    }

    /// defOut = union(defIn, defAt)
    fn compute_defined_out(&mut self) {
        let mut out = self.cur.def_in.clone();
        out.extend(self.cur.def_at.iter().copied());
        self.cur.def_out = out;
    }

    ////////////////////////////////////////////////////////////////
    // Analyze Block
    ////////////////////////////////////////////////////////////////

    fn analyze_block(&mut self, b: BlockIndex) {
        let stmts = self.cfg.block(b).stmts.clone();
        for s in stmts {
            let kind = self.c.ns.ast.stmt(s).kind.clone();
            match kind {
                StmtKind::LocalDef(l) => {
                    if let Some(init) = l.init {
                        self.cur.def_at.insert(s);
                        self.do_expr(Some(init));
                    }
                }
                StmtKind::ExprStmt { expr } => self.do_expr(Some(expr)),
                StmtKind::Assert { cond } => self.do_expr(Some(cond)),
                StmtKind::If { cond, .. } => self.do_expr(Some(cond)),
                StmtKind::Switch { cond, .. } => self.do_expr(Some(cond)),
                StmtKind::DoWhile { cond, .. } => self.do_expr(cond),
                StmtKind::While { cond, .. } => self.do_expr(cond),
                StmtKind::Return { expr, .. } => self.do_expr(expr),
                // "for" statements are an unusual construct because they define 3
                // parts (init, cond, update) that happen at different times relative to
                // the loop body.  The CFG writes the init statement into a separate basic
                // block and the update into the block that ends the loop, so only the
                // cond is handled here.
                StmtKind::For { cond, .. } => self.do_expr(cond),
                StmtKind::Foreach { local, array, length, .. } => {
                    // By definition, the iterating variable is always defined
                    self.cur.def_at.insert(local);
                    self.do_expr(Some(array));
                    self.do_expr(length);
                }
                StmtKind::Goto { .. } | StmtKind::Break | StmtKind::Continue => {}
            }
        }
    }

    fn do_expr(&mut self, e: Option<ExprId>) {
        let e = match e {
            None => return,
            Some(e) => e,
        };
        let x = self.c.ns.ast.expr(e);
        let id = x.id;
        let kind = x.kind.clone();
        match id {
            expr::LOCAL => self.check_definitely_assigned(e),
            expr::PROP_SET | expr::CALL => match kind {
                ExprKind::Call { name, args, .. } => {
                    let args = self.c.ns.ast.expr_list(args).clone();
                    for a in args {
                        self.do_expr(Some(a));
                    }
                    self.do_expr(name.target);
                }
                other => cce(&other, "Call"),
            },
            expr::ASSIGN => match kind {
                ExprKind::Binary { lhs, rhs, .. } => self.assign_expr(e, lhs, rhs),
                other => cce(&other, "Binary"),
            },
            expr::INDEX => match kind {
                ExprKind::Index { target, index } => {
                    self.do_expr(Some(index));
                    self.do_expr(Some(target));
                }
                other => cce(&other, "Index"),
            },
            expr::INTERPOLATION => match kind {
                ExprKind::Interpolation { parts, .. } => {
                    for p in parts {
                        self.do_expr(Some(p));
                    }
                }
                other => cce(&other, "Interpolation"),
            },

            // Special boolean operators
            expr::COND_AND | expr::COND_OR => match kind {
                ExprKind::Cond { operands, .. } => {
                    for cur in operands {
                        self.do_expr(Some(cur));
                        let cur_id = self.c.ns.ast.expr(cur).id;
                        if id == expr::COND_AND && expr::TRUE_LITERAL != cur_id {
                            break;
                        }
                        if id == expr::COND_OR && expr::FALSE_LITERAL != cur_id {
                            break;
                        }
                    }
                }
                other => cce(&other, "Cond"),
            },
            expr::TERNARY => match kind {
                ExprKind::Ternary { cond, true_expr, false_expr } => self.ternary_expr(cond, true_expr, false_expr),
                other => cce(&other, "Ternary"),
            },

            // Unary
            expr::NEGATE
            | expr::COND_NOT
            | expr::BIT_NOT
            | expr::PRE_DECR
            | expr::PRE_INCR
            | expr::POST_DECR
            | expr::POST_INCR => match kind {
                ExprKind::Unary { operand, .. } => self.do_expr(Some(operand)),
                other => cce(&other, "Unary"),
            },
            expr::CAST => match kind {
                ExprKind::Cast { target } => self.do_expr(Some(target)),
                other => cce(&other, "Cast"),
            },

            // lhs of Elvis operator is the only expression guaranteed to evaluate
            expr::ELVIS => match kind {
                ExprKind::Binary { lhs, .. } => self.do_expr(Some(lhs)),
                other => cce(&other, "Binary"),
            },

            // Binary Operators not requiring special handling
            expr::ADD
            | expr::DIV
            | expr::MOD
            | expr::MUL
            | expr::SUB
            | expr::BIT_AND
            | expr::BIT_OR
            | expr::BIT_XOR
            | expr::LSHIFT
            | expr::RSHIFT
            | expr::EQ
            | expr::NOT_EQ
            | expr::LT
            | expr::LT_EQ
            | expr::GT
            | expr::GT_EQ
            | expr::ASSIGN_ADD
            | expr::ASSIGN_BIT_AND
            | expr::ASSIGN_BIT_OR
            | expr::ASSIGN_BIT_XOR
            | expr::ASSIGN_DIV
            | expr::ASSIGN_LSHIFT
            | expr::ASSIGN_MOD
            | expr::ASSIGN_MUL
            | expr::ASSIGN_RSHIFT
            | expr::ASSIGN_SUB
            | expr::PROP_ASSIGN => match kind {
                ExprKind::Binary { lhs, rhs, .. } => {
                    self.do_expr(Some(lhs));
                    self.do_expr(Some(rhs));
                }
                other => cce(&other, "Binary"),
            },

            // For completeness, even though only sys kit can use them
            expr::NEW => match kind {
                ExprKind::New { array_length, .. } => self.do_expr(array_length),
                other => cce(&other, "New"),
            },
            expr::DELETE => match kind {
                ExprKind::Delete { target } => self.do_expr(Some(target)),
                other => cce(&other, "Delete"),
            },

            // Ignore these
            expr::PARAM
            | expr::THIS
            | expr::SUPER
            | expr::FIELD
            | expr::INIT_ARRAY
            | expr::INIT_VIRT
            | expr::INIT_COMP
            | expr::STATIC_TYPE => {}

            _ => {
                if !matches!(kind, ExprKind::Literal { .. }) {
                    let ns = &self.c.ns;
                    out_println!(
                        "### Unhandled Expr: {} {} {}\n{}",
                        ns.ast.slot(self.cfg.method).name,
                        id,
                        ns.expr_to_string(e),
                        ns.ast.expr(e).loc
                    );
                }
            }
        }
    }

    fn check_definitely_assigned(&mut self, local: ExprId) {
        let def = match &self.c.ns.ast.expr(local).kind {
            ExprKind::Local { def, .. } => *def,
            other => cce(other, "Local"),
        };
        if !self.cur.def_in.contains(&def) && !self.cur.def_at.contains(&def) {
            let ast = &self.c.ns.ast;
            match self.errs.iter_mut().find(|(d, _)| *d == def) {
                None => self.errs.push((def, local)),
                Some(entry) => {
                    if ast.expr(local).loc.compare_to(&ast.expr(entry.1).loc) == Ordering::Less {
                        entry.1 = local;
                    }
                }
            }
        }
    }

    fn assign_expr(&mut self, e: ExprId, lhs: ExprId, rhs: ExprId) {
        let l = self.c.ns.ast.expr(lhs);
        match l.id {
            expr::LOCAL => {
                // var = <expr>
                let def = match &l.kind {
                    ExprKind::Local { def, .. } => *def,
                    other => cce(other, "Local"),
                };
                self.do_expr(Some(rhs));
                self.cur.def_at.insert(def);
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

    fn ternary_expr(&mut self, cond: ExprId, true_expr: ExprId, false_expr: ExprId) {
        self.do_expr(Some(cond));
        let cond_id = self.c.ns.ast.expr(cond).id;
        if expr::TRUE_LITERAL == cond_id {
            self.do_expr(Some(true_expr));
        } else if expr::FALSE_LITERAL == cond_id {
            self.do_expr(Some(false_expr));
        } else {
            // A variable can only be definitely assigned after a ternary condition
            // if it is definitely assigned when true and when false.
            let after_cond = self.cur.clone();
            self.do_expr(Some(true_expr));

            // save state when true, and restore defAt state back to what it
            // was after the condition.
            let after_true = self.cur.clone();
            intersect(&mut self.cur.def_at, &after_cond.def_at);

            // Now determine state when false
            self.do_expr(Some(false_expr));

            // curBlockSets.defAt now contains DA state when false.  We intersect
            // it with the state when true
            intersect(&mut self.cur.def_at, &after_true.def_at);
        }
    }
}

/// The `ClassCastException` of a cast to an `Expr` subclass.
fn cce(kind: &ExprKind, to: &str) -> ! {
    // Java 21's message; both classes are in the compiler's unnamed module
    let (from, to) = (kind.class_name(), format!("sedonac.ast.Expr${}", to));
    throw(
        "java.lang.ClassCastException",
        format!("class {from} cannot be cast to class {to} ({from} and {to} are in unnamed module of loader 'app')"),
    )
}

/// Intersects s1 and s2 and stores the result in s1; returns true if s1 changed.
pub(crate) fn intersect<T: Eq + std::hash::Hash>(s1: &mut HashSet<T>, s2: &HashSet<T>) -> bool {
    if s1.is_empty() {
        false
    } else if s2.is_empty() {
        s1.clear();
        true
    } else {
        let before = s1.len();
        s1.retain(|x| s2.contains(x));
        s1.len() != before
    }
}
