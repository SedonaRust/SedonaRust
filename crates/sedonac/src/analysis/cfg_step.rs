//
// Copyright (c) 2012 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//

//! Port of `sedonac.analysis.CfgStep`.
//!
//! `CfgStep` is an abstract `CompilerStep` holding a graph, with overridable callbacks for
//! every statement and expression kind.  Here it is a trait: an implementor supplies the
//! namespace and graph accessors and `assign_expr` (abstract in Java) and may override any
//! other callback; the provided methods are the base-class bodies.  (The original has no
//! concrete subclass besides [`super::assignment_analysis::AssignmentAnalysis`], which
//! nothing runs; `DefiniteAssignmentAnalysis` predates it and does not use it.)

use super::control_flow_graph::{BlockIndex, ControlFlowGraph};
use crate::ast::{expr, ExprId, ExprKind, StmtId, StmtKind};
use crate::namespace::{throw, Namespace};
use std::collections::HashSet;

/// `CfgStep.DefinedSets`: the variables (`Stmt.LocalDef`s) assigned on entry, in and
/// after a block.
#[derive(Debug, Clone, Default)]
pub struct DefinedSets {
    pub def_in: HashSet<StmtId>,
    pub def_at: HashSet<StmtId>,
    pub def_out: HashSet<StmtId>,
}

/// `CfgStep`: an analysis over one method's control flow graph.
pub trait CfgStep {
    /// The namespace holding the AST.
    fn cfg_ns(&self) -> &Namespace;

    /// `cfg`
    fn cfg(&self) -> &ControlFlowGraph;

    ////////////////////////////////////////////////////////////////
    // Block
    ////////////////////////////////////////////////////////////////

    /// `analyzeBlock(block)`
    fn analyze_block(&mut self, block: BlockIndex) {
        let stmts = self.cfg().block(block).stmts.clone();
        for s in stmts {
            self.analyze_statement(s);
        }
    }

    ////////////////////////////////////////////////////////////////
    // Statements
    ////////////////////////////////////////////////////////////////

    /// `analyzeStatement(s)`
    fn analyze_statement(&mut self, s: StmtId) {
        let kind = self.cfg_ns().ast.stmt(s).kind.clone();
        match kind {
            StmtKind::LocalDef(_) => self.local_def_stmt(s),
            StmtKind::ExprStmt { expr } => self.do_expr(Some(expr)),
            StmtKind::Assert { cond } => self.do_expr(Some(cond)),
            StmtKind::If { cond, .. } => self.do_expr(Some(cond)),
            StmtKind::Switch { cond, .. } => self.do_expr(Some(cond)),
            StmtKind::DoWhile { cond, .. } => self.do_expr(cond),
            StmtKind::While { cond, .. } => self.do_expr(cond),
            StmtKind::Return { expr, .. } => self.do_expr(expr),
            StmtKind::For { .. } => self.for_stmt(s),
            StmtKind::Foreach { .. } => self.for_each_stmt(s),
            StmtKind::Goto { .. } | StmtKind::Break | StmtKind::Continue => {}
        }
    }

    /// `localDefStmt(localDef)`
    fn local_def_stmt(&mut self, local_def: StmtId) {
        let init = self.cfg_ns().ast.local_def(local_def).init;
        self.do_expr(init);
    }

    /// `forEachStmt(forEach)`
    fn for_each_stmt(&mut self, for_each: StmtId) {
        if let StmtKind::Foreach { array, length, .. } = self.cfg_ns().ast.stmt(for_each).kind {
            self.do_expr(Some(array));
            self.do_expr(length);
        }
    }

    /// `forStmt(forStmt)`: "for" statements are an unusual construct because they define
    /// 3 parts (init, cond, update) that happen at different times relative to the loop
    /// body.  The CFG writes any init statement into a separate basic block and the update
    /// into the block that ends the loop, so only the cond is handled here.
    fn for_stmt(&mut self, for_stmt: StmtId) {
        if let StmtKind::For { cond, .. } = self.cfg_ns().ast.stmt(for_stmt).kind {
            self.do_expr(cond);
        }
    }

    ////////////////////////////////////////////////////////////////
    // Expressions
    ////////////////////////////////////////////////////////////////

    /// `doExpr(expr)`
    fn do_expr(&mut self, e: Option<ExprId>) {
        let e = match e {
            None => return,
            Some(e) => e,
        };
        let x = self.cfg_ns().ast.expr(e);
        if x.is_literal() {
            return;
        }

        match x.id {
            expr::LOCAL => self.local_expr(e),

            expr::PROP_SET | expr::CALL => self.call_expr(e),

            expr::ASSIGN => self.assign_expr(e),

            expr::INDEX => self.index_expr(e),
            expr::INTERPOLATION => self.interpolation_expr(e),

            // Special boolean operators
            expr::COND_AND | expr::COND_OR => self.cond_expr(e),
            expr::TERNARY => self.ternary_expr(e),

            // Unary
            expr::NEGATE
            | expr::COND_NOT
            | expr::BIT_NOT
            | expr::PRE_DECR
            | expr::PRE_INCR
            | expr::POST_DECR
            | expr::POST_INCR => self.unary_expr(e),
            expr::CAST => self.cast_expr(e),

            // Binary
            expr::ELVIS
            | expr::ADD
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
            | expr::PROP_ASSIGN => self.binary_expr(e),

            // for completeness, even though only sys kit can use them
            expr::NEW => {
                if let ExprKind::New { array_length, .. } = x.kind {
                    self.do_expr(array_length);
                }
            }
            expr::DELETE => {
                if let ExprKind::Delete { target } = x.kind {
                    self.do_expr(Some(target));
                }
            }

            // Ignore these
            expr::PARAM
            | expr::THIS
            | expr::SUPER
            | expr::FIELD
            | expr::INIT_ARRAY
            | expr::INIT_VIRT
            | expr::INIT_COMP
            | expr::STATIC_TYPE => {}

            id => {
                let ns = self.cfg_ns();
                let name = &ns.ast.slot(self.cfg().method).name;
                throw(
                    "java.lang.IllegalStateException",
                    format!("Unhandled expression: {} {} {}\n{}", name, id, ns.expr_to_string(e), x.loc),
                )
            }
        }
    }

    /// `localExpr(expr)`
    fn local_expr(&mut self, _e: ExprId) {}

    /// `callExpr(call)`
    fn call_expr(&mut self, e: ExprId) {
        if let ExprKind::Call { name, args, .. } = &self.cfg_ns().ast.expr(e).kind {
            let target = name.target;
            let args = self.cfg_ns().ast.expr_list(*args).clone();
            for a in args {
                self.do_expr(Some(a));
            }
            self.do_expr(target);
        }
    }

    /// Unique callback for assignment (abstract).  May require special handling for the
    /// following kinds of `lhs`: `Expr.LOCAL`, `Expr.INDEX`, `Expr.FIELD`, `Expr.PARAM`.
    fn assign_expr(&mut self, assign: ExprId);

    /// `indexExpr(index)`
    fn index_expr(&mut self, e: ExprId) {
        if let ExprKind::Index { target, index } = self.cfg_ns().ast.expr(e).kind {
            self.do_expr(Some(index));
            self.do_expr(Some(target));
        }
    }

    /// `interpolationExpr(interpolation)`
    fn interpolation_expr(&mut self, e: ExprId) {
        if let ExprKind::Interpolation { parts, .. } = &self.cfg_ns().ast.expr(e).kind {
            for p in parts.clone() {
                self.do_expr(Some(p));
            }
        }
    }

    /// Does not attempt to do any short-circuit evaluation. Every operand
    /// will be visited for the condition.
    fn cond_expr(&mut self, e: ExprId) {
        if let ExprKind::Cond { operands, .. } = &self.cfg_ns().ast.expr(e).kind {
            for o in operands.clone() {
                self.do_expr(Some(o));
            }
        }
    }

    /// Always visits both the true and false expressions.
    fn ternary_expr(&mut self, e: ExprId) {
        if let ExprKind::Ternary { cond, true_expr, false_expr } = self.cfg_ns().ast.expr(e).kind {
            self.do_expr(Some(cond));
            self.do_expr(Some(true_expr));
            self.do_expr(Some(false_expr));
        }
    }

    /// `unaryExpr(unary)`
    fn unary_expr(&mut self, e: ExprId) {
        if let ExprKind::Unary { operand, .. } = self.cfg_ns().ast.expr(e).kind {
            self.do_expr(Some(operand));
        }
    }

    /// `castExpr(cast)`
    fn cast_expr(&mut self, e: ExprId) {
        if let ExprKind::Cast { target } = self.cfg_ns().ast.expr(e).kind {
            self.do_expr(Some(target));
        }
    }

    /// `binaryExpr(binary)`
    fn binary_expr(&mut self, e: ExprId) {
        if let ExprKind::Binary { lhs, rhs, .. } = self.cfg_ns().ast.expr(e).kind {
            self.do_expr(Some(lhs));
            self.do_expr(Some(rhs));
        }
    }
}
