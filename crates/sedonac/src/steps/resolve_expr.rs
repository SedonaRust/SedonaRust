//
// Original Work:
//   Copyright (c) 2006, Brian Frank and Andy Frank
//
// Derivative Work:
//   Copyright (c) 2007 Tridium, Inc.
//   Licensed under the Academic Free License version 3.0
//
// History:
//   13 Feb 07  Brian Frank  Creation
//

//! Port of `sedonac.steps.ResolveExpr`.
//!
//! Note that `exitMethod` does not call `super.exitMethod` in the original, so `curMethod`
//! stays set after a method (see `DESIGN.md` §3).

use crate::ast::ast_visitor::walk_ast;
use crate::ast::{expr, stmt, AstVisitor, BlockId, ExprId, ExprKind, LiteralValue, ScopeRef, SlotDefId, StmtId, StmtKind, TypeDefId, VarRef, WALK_TO_EXPRS};
use crate::compiler::Compiler;
use crate::compiler_exception::CResult;
use crate::compiler_step::{CompilerStep, StepState};
use crate::namespace::{throw, ArrayLen, Namespace, TypeRef};
use std::collections::HashMap;

/// ResolveExpr computes the type of every expr in the AST.
/// We also use this step to setup the local variable scope
/// and resolve goto labels.  We also do constant folding
/// in this step.
pub struct ResolveExpr<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
    num_locals_in_scope: i32,
    max_locals: i32,
    /// `Stack scopeStack` of `ScopeStackItem(scope, numLocals)`
    scope_stack: Vec<(ScopeRef, i32)>,
    foreach_depth: i32,
    /// String -> Stmt (only looked up)
    labels: Option<HashMap<String, StmtId>>,
    /// Stmt.Goto
    gotos: Option<Vec<StmtId>>,
}

impl<'a> ResolveExpr<'a> {
    pub fn new(c: &'a mut Compiler) -> ResolveExpr<'a> {
        ResolveExpr {
            c,
            step: StepState::default(),
            num_locals_in_scope: 0,
            max_locals: 0,
            scope_stack: Vec::new(),
            foreach_depth: 0,
            labels: None,
            gotos: None,
        }
    }
}

impl CompilerStep for ResolveExpr<'_> {
    fn run(&mut self) -> CResult<()> {
        self.c.log.debug("  ResolveExpr");
        let kit = self.c.ast.unwrap_or_else(|| throw("java.lang.NullPointerException", "compiler.ast"));
        walk_ast(self, kit, WALK_TO_EXPRS)?;
        self.c.quit_if_errors()
    }
}

fn npe(what: &str) -> ! {
    throw("java.lang.NullPointerException", what)
}

impl AstVisitor for ResolveExpr<'_> {
    fn ns(&mut self) -> &mut Namespace {
        &mut self.c.ns
    }

    fn enter_type(&mut self, t: TypeDefId) -> CResult<()> {
        self.step.enter_type(t);
        Ok(())
    }

    fn exit_type(&mut self, _t: TypeDefId) -> CResult<()> {
        self.step.exit_type();
        Ok(())
    }

    fn enter_field(&mut self, f: SlotDefId) -> CResult<()> {
        self.step.enter_field(&self.c.ns, f);
        Ok(())
    }

    fn enter_method(&mut self, m: SlotDefId) -> CResult<()> {
        self.step.enter_method(&self.c.ns, m);
        self.num_locals_in_scope = 0;
        self.max_locals = 0;
        self.labels = None;
        self.gotos = None;
        Ok(())
    }

    fn enter_block(&mut self, b: BlockId) -> CResult<()> {
        self.enter_scope(ScopeRef::Block(b));
        Ok(())
    }

    fn exit_block(&mut self, b: BlockId) -> CResult<()> {
        self.exit_scope(ScopeRef::Block(b));
        Ok(())
    }

    /// No `super.exitMethod(m)` in the original: `curMethod` stays set.
    fn exit_method(&mut self, m: SlotDefId) -> CResult<()> {
        self.c.ns.ast.method_mut(m).max_locals = self.max_locals;
        self.resolve_gotos();
        Ok(())
    }

    fn enter_stmt(&mut self, s: StmtId) -> CResult<()> {
        if let Some(scope) = self.c.ns.ast.stmt_scope(s) {
            self.enter_scope(scope);
        }
        let id = self.c.ns.ast.stmt(s).id;
        if id == stmt::FOREACH {
            self.foreach_depth += 1;
        }

        self.map_label(s);

        let fd = self.foreach_depth;
        let ns = &mut self.c.ns;
        match id {
            stmt::EXPR_STMT => {
                if let StmtKind::ExprStmt { expr } = ns.ast.stmt(s).kind {
                    ns.ast.expr_mut(expr).leave = false;
                }
            }
            stmt::LOCAL_DEF => ns.ast.local_def_mut(s).declared = true,
            stmt::RETURN => {
                if let StmtKind::Return { foreach_depth, .. } = &mut ns.ast.stmt_mut(s).kind {
                    *foreach_depth = fd;
                }
            }
            stmt::FOR => {
                if let StmtKind::For { update: Some(u), .. } = ns.ast.stmt(s).kind {
                    ns.ast.expr_mut(u).leave = false;
                }
            }
            stmt::GOTO => self.gotos.get_or_insert_with(Vec::new).push(s),
            _ => {}
        }
        Ok(())
    }

    fn exit_stmt(&mut self, s: StmtId) -> CResult<()> {
        if let Some(scope) = self.c.ns.ast.stmt_scope(s) {
            self.exit_scope(scope);
        }
        if self.c.ns.ast.stmt(s).id == stmt::FOREACH {
            self.foreach_depth -= 1;
        }
        Ok(())
    }

    //////////////////////////////////////////////////////////////////////////
    // Expr
    //////////////////////////////////////////////////////////////////////////

    fn expr(&mut self, e: ExprId) -> CResult<ExprId> {
        let ns = &mut self.c.ns;
        let x = ns.ast.expr(e);
        let mut e = e;
        let ty_of = |ns: &Namespace, id: ExprId| ns.ast.expr(id).ty;
        let new_ty: Option<Option<TypeRef>> = match x.id {
            // unary
            expr::NEGATE | expr::BIT_NOT | expr::PRE_INCR | expr::PRE_DECR | expr::POST_INCR | expr::POST_DECR => match &x.kind {
                ExprKind::Unary { operand, .. } => Some(ty_of(ns, *operand)),
                other => throw("java.lang.ClassCastException", other.class_name()),
            },

            // cond
            expr::COND_NOT | expr::COND_OR | expr::COND_AND => Some(Some(ns.bool_type)),

            // binary compares
            expr::EQ | expr::NOT_EQ | expr::GT | expr::GT_EQ | expr::LT | expr::LT_EQ => Some(Some(ns.bool_type)),

            // binary typed by lhs
            // Java returns here, skipping the "Expr not typed" check below
            expr::ADD => return Ok(self.resolve_add(e)),
            expr::MUL
            | expr::DIV
            | expr::MOD
            | expr::SUB
            | expr::BIT_OR
            | expr::BIT_XOR
            | expr::BIT_AND
            | expr::LSHIFT
            | expr::RSHIFT
            | expr::ASSIGN
            | expr::ASSIGN_ADD
            | expr::ASSIGN_SUB
            | expr::ASSIGN_MUL
            | expr::ASSIGN_DIV
            | expr::ASSIGN_MOD
            | expr::ASSIGN_BIT_AND
            | expr::ASSIGN_BIT_OR
            | expr::ASSIGN_BIT_XOR
            | expr::ASSIGN_LSHIFT
            | expr::ASSIGN_RSHIFT
            | expr::PROP_ASSIGN
            | expr::ELVIS => match &x.kind {
                ExprKind::Binary { lhs, .. } => Some(ty_of(ns, *lhs)),
                other => throw("java.lang.ClassCastException", other.class_name()),
            },

            // misc
            expr::TERNARY => match &x.kind {
                ExprKind::Ternary { true_expr, .. } => Some(ty_of(ns, *true_expr)),
                other => throw("java.lang.ClassCastException", other.class_name()),
            },
            expr::NAME => {
                e = self.resolve_name(e);
                None
            }
            expr::THIS => Some(self.step.cur_type.map(TypeRef::Def)),
            expr::SUPER => {
                let t = self.step.cur_type.unwrap_or_else(|| npe("curType"));
                Some(ns.ast.type_def(t).base)
            }
            expr::INDEX => {
                e = self.resolve_index(e);
                None
            }
            expr::CALL => {
                e = self.resolve_call(e);
                None
            }
            expr::INIT_ARRAY => Some(Some(ns.void_type)),
            expr::NEW => {
                self.resolve_new(e);
                None
            }
            expr::DELETE => Some(Some(ns.void_type)),
            _ => None,
        };
        if let Some(t) = new_ty {
            self.c.ns.ast.expr_mut(e).ty = t;
        }

        if self.c.ns.ast.expr(e).ty.is_none() {
            let msg = format!("Expr not typed: {}", self.c.ns.expr_to_string(e));
            let loc = self.c.ns.ast.expr(e).loc.clone();
            return Err(self.c.err_loc(&msg, Some(loc)).into());
        }

        Ok(e)
    }
}

impl ResolveExpr<'_> {
    ////////////////////////////////////////////////////////////////
    // Labels/Gotos
    ////////////////////////////////////////////////////////////////

    fn map_label(&mut self, s: StmtId) {
        let label = match &self.c.ns.ast.stmt(s).label {
            None => return,
            Some(l) => l.clone(),
        };

        let labels = self.labels.get_or_insert_with(HashMap::new);
        if labels.contains_key(&label) {
            let loc = self.c.ns.ast.stmt(s).loc.clone();
            self.c.err_loc(&format!("Duplicate label '{}'", label), Some(loc));
        } else {
            labels.insert(label, s);
        }
    }

    fn resolve_gotos(&mut self) {
        let gotos = match &self.gotos {
            None => return,
            Some(g) => g.clone(),
        };
        let labels = self.labels.get_or_insert_with(HashMap::new).clone();
        for g in gotos {
            let dest = match &self.c.ns.ast.stmt(g).kind {
                StmtKind::Goto { dest_label, .. } => labels.get(dest_label).copied(),
                other => throw("java.lang.ClassCastException", other.class_name()),
            };
            let label = match &mut self.c.ns.ast.stmt_mut(g).kind {
                StmtKind::Goto { dest_stmt, dest_label, .. } => {
                    *dest_stmt = dest;
                    dest_label.clone()
                }
                _ => unreachable!(),
            };
            if dest.is_none() {
                let loc = self.c.ns.ast.stmt(g).loc.clone();
                self.c.err_loc(&format!("Unknown label '{}'", label), Some(loc));
            }
        }
    }

    //////////////////////////////////////////////////////////////////////////
    // Add Resolution
    //////////////////////////////////////////////////////////////////////////

    fn resolve_add(&mut self, e: ExprId) -> ExprId {
        let ns = &mut self.c.ns;
        let (lhs, rhs) = match &ns.ast.expr(e).kind {
            ExprKind::Binary { lhs, rhs, .. } => (*lhs, *rhs),
            other => throw("java.lang.ClassCastException", other.class_name()),
        };
        ns.ast.expr_mut(e).ty = ns.ast.expr(lhs).ty;

        // check for string interpolation
        let lhs_id = ns.ast.expr(lhs).id;
        if lhs_id == expr::STR_LITERAL || lhs_id == expr::INTERPOLATION {
            let loc = ns.ast.expr(lhs).loc.clone();
            let mut parts = Vec::new();
            if lhs_id == expr::STR_LITERAL {
                parts.push(lhs);
            } else {
                parts.extend(interpolation_parts(ns, lhs));
            }
            if ns.ast.expr(rhs).id == expr::INTERPOLATION {
                parts.extend(interpolation_parts(ns, rhs));
            } else {
                parts.push(rhs);
            }
            let si = ns.new_interpolation(loc);
            ns.ast.expr_mut(si).ty = Some(ns.str_type);
            if let ExprKind::Interpolation { parts: p, .. } = &mut ns.ast.expr_mut(si).kind {
                *p = parts;
            }
            return si;
        }

        e
    }

    //////////////////////////////////////////////////////////////////////////
    // Index Resolution
    //////////////////////////////////////////////////////////////////////////

    fn resolve_index(&mut self, e: ExprId) -> ExprId {
        let ns = &mut self.c.ns;
        let target = match &ns.ast.expr(e).kind {
            ExprKind::Index { target, .. } => *target,
            other => throw("java.lang.ClassCastException", other.class_name()),
        };
        let target_type = ns.ast.expr(target).ty.unwrap_or_else(|| npe("Index.target.type"));
        if !ns.t(target_type).is_array() {
            if target_type != ns.error {
                let msg = format!("Cannot use [] operator on '{}'", ns.t(target_type));
                let loc = ns.ast.expr(e).loc.clone();
                self.c.err_loc(&msg, Some(loc));
            }
            let ns = &mut self.c.ns;
            ns.ast.expr_mut(e).ty = Some(ns.error);
            return e;
        }

        let of = ns.t(target_type).array_of();
        ns.ast.expr_mut(e).ty = Some(of);
        e
    }

    //////////////////////////////////////////////////////////////////////////
    // New
    //////////////////////////////////////////////////////////////////////////

    fn resolve_new(&mut self, e: ExprId) {
        let ns = &mut self.c.ns;
        let (of, array_length) = match &ns.ast.expr(e).kind {
            ExprKind::New { of, array_length } => (*of, *array_length),
            other => throw("java.lang.ClassCastException", other.class_name()),
        };
        let ty = match array_length {
            None => of,
            Some(l) => {
                let s = ns.expr_to_string(l);
                let len = ns.new_array_len(ArrayLen::Unresolved(s));
                let loc = ns.ast.expr(e).loc.clone();
                ns.new_array_type(Some(loc), of, Some(len), false)
            }
        };
        ns.ast.expr_mut(e).ty = Some(ty);
    }

    //////////////////////////////////////////////////////////////////////////
    // Name Resolution
    //////////////////////////////////////////////////////////////////////////

    fn enter_scope(&mut self, scope: ScopeRef) {
        // check for dup names and assign scope indices
        let locals = self.c.ns.ast.scope_get_locals(scope);
        let mut dups_in_this_scope: HashMap<String, StmtId> = HashMap::new();
        let mut scope_size = 0;
        for local in locals {
            // check for duplicate names in scope
            let name = self.c.ns.ast.local_def(local).name.clone();
            if self.resolve_var(&name).is_some() || dups_in_this_scope.contains_key(&name) {
                let loc = self.c.ns.ast.stmt(local).loc.clone();
                self.c.err_loc(&format!("Variable '{}' already defined in scope", name), Some(loc));
            }

            // assign index
            let ns = &mut self.c.ns;
            let wide = ns.t(ns.ast.local_def(local).ty).is_wide();
            scope_size += 1;
            let index = self.num_locals_in_scope;
            self.num_locals_in_scope += 1;
            if wide {
                self.num_locals_in_scope += 1;
                scope_size += 1;
            }
            let l = ns.ast.local_def_mut(local);
            l.index = index;
            l.declared = false;

            // check if we've defined the new max local
            let mut this_max = index + 1;
            if wide {
                this_max += 1;
            }
            if this_max > self.max_locals {
                self.max_locals = this_max;
            }

            dups_in_this_scope.insert(name, local);
        }

        // push onto stack
        self.scope_stack.push((scope, scope_size));
    }

    fn exit_scope(&mut self, scope: ScopeRef) {
        let item = self.scope_stack.pop().unwrap_or_else(|| throw("java.util.EmptyStackException", ""));
        if item.0 != scope {
            throw("java.lang.IllegalStateException", "");
        }
        self.num_locals_in_scope -= item.1;
    }

    fn resolve_name(&mut self, e: ExprId) -> ExprId {
        let ns = &mut self.c.ns;
        let x = ns.ast.expr(e);
        let loc = x.loc.clone();
        let n = match &x.kind {
            ExprKind::Name(n) => n.clone(),
            other => throw("java.lang.ClassCastException", other.class_name()),
        };
        let name = n.name;

        // if target, this must be a field on the target type
        if let Some(target) = n.target {
            let t = ns.ast.expr(target);
            let (target_id, target_loc) = (t.id, t.loc.clone());
            let base = t.ty.unwrap_or_else(|| npe("Name.target.type"));
            let slot = ns.t(base).slot(&name);

            // check for special type literals
            if target_id == expr::STATIC_TYPE {
                // TypeName.type is the syntax for type literal
                if name == "type" {
                    return ns.new_literal(target_loc, expr::TYPE_LITERAL, LiteralValue::Type(base));
                }

                // TypeName.sizeof is the syntax for sizeof literal
                if name == "sizeof" {
                    return ns.new_literal(target_loc, expr::SIZE_OF, LiteralValue::Type(base));
                }

                // check for TypeName.slot which is the syntax for slot literal
                if let Some(s) = slot {
                    if ns.s(s).is_reflective() {
                        return ns.new_literal(target_loc, expr::SLOT_LITERAL, LiteralValue::Slot(s));
                    }
                }
            }

            // maps to a field access
            if let Some(f) = slot.filter(|s| ns.s(*s).is_field()) {
                // Catch a slot ID literal... will treat it specially later
                if target_id == expr::SLOT_LITERAL && ns.s(f).qname() == "sys::Slot.id" {
                    let ty = ns.s(f).type_();
                    return ns.new_literal_typed(loc, expr::SLOT_ID_LITERAL, ty, LiteralValue::Expr(target));
                }

                return ns.new_field_expr(loc, Some(target), f, n.safe_nav);
            }

            if base != ns.error {
                let msg = format!("Unknown field: {}.{}", ns.t(base).signature(), name);
                self.c.err_loc(&msg, Some(loc));
            }
            let ns = &mut self.c.ns;
            ns.ast.expr_mut(e).ty = Some(ns.error);
            return e;
        }

        // check for a param or local binding
        if let Some(var) = self.resolve_var(&name) {
            let ns = &mut self.c.ns;
            return match var {
                VarRef::Param(p) => ns.new_param_expr(loc, name, p),
                VarRef::Local(l) => ns.new_local_expr(loc, l),
            };
        }

        // check for a field on my current type
        let ns = &mut self.c.ns;
        let cur_type = self.step.cur_type.unwrap_or_else(|| npe("curType"));
        if let Some(slot) = ns.t(TypeRef::Def(cur_type)).slot(&name) {
            if ns.s(slot).is_field() {
                // add implicit this if needed
                let target = if ns.s(slot).is_static() { None } else { Some(ns.new_this(loc.clone())) };
                return ns.new_field_expr(loc, target, slot, n.safe_nav);
            }
        }

        // unknown variable name
        self.c.err_loc(&format!("Unknown var: {}", name), Some(loc));
        let ns = &mut self.c.ns;
        ns.ast.expr_mut(e).ty = Some(ns.error);
        e
    }

    fn resolve_var(&self, name: &str) -> Option<VarRef> {
        // first try to find in params
        let m = self.step.cur_method?;
        let ast = &self.c.ns.ast;
        for p in &ast.method(m).params {
            if ast.param(*p).name == name {
                return Some(VarRef::Param(*p));
            }
        }

        // check block stack for locals in scope
        for (scope, _) in self.scope_stack.iter().rev() {
            if let Some(local) = ast.scope_resolve_local(*scope, name) {
                if ast.local_def(local).declared {
                    return Some(VarRef::Local(local));
                }
            }
        }

        None
    }

    //////////////////////////////////////////////////////////////////////////
    // Call Resolution
    //////////////////////////////////////////////////////////////////////////

    fn resolve_call(&mut self, call: ExprId) -> ExprId {
        let ns = &mut self.c.ns;
        let (call_target, name, args) = match &ns.ast.expr(call).kind {
            ExprKind::Call { name, args, .. } => (name.target, name.name.clone(), *args),
            other => throw("java.lang.ClassCastException", other.class_name()),
        };
        let loc = ns.ast.expr(call).loc.clone();

        // get target type
        let target = match call_target {
            None => TypeRef::Def(self.step.cur_type.unwrap_or_else(|| npe("curType"))),
            Some(t) => ns.ast.expr(t).ty.unwrap_or_else(|| npe("Call.target.type")),
        };

        // lookup slot
        let slot = match ns.t(target).slot(&name) {
            Some(s) => s,
            None => {
                if target != ns.error {
                    let msg = format!("Unknown method '{}.{}'", ns.t(target), name);
                    self.c.err_loc(&msg, Some(loc));
                }
                let ns = &mut self.c.ns;
                ns.ast.expr_mut(call).ty = Some(ns.error);
                return call;
            }
        };

        // check not field
        if ns.s(slot).is_field() {
            let msg = format!("Cannot call field '{}.{}' as method", ns.t(target), name);
            self.c.err_loc(&msg, Some(loc));
            let ns = &mut self.c.ns;
            ns.ast.expr_mut(call).ty = Some(ns.error);
            return call;
        }

        // resolved (we do error checking in later step)
        let ret = ns.s(slot).return_type();
        ns.ast.expr_mut(call).ty = Some(ret);
        if let ExprKind::Call { method, .. } = &mut ns.ast.expr_mut(call).kind {
            *method = Some(slot);
        }

        // if the argument is an interpolated string, then
        // check that this method returns an OutStream
        let arg_list = ns.ast.expr_list(args).clone();
        if arg_list.len() == 1 && ns.ast.expr(arg_list[0]).id == expr::INTERPOLATION {
            let os = ns.resolve_type("sys::OutStream").unwrap_or_else(|e| expr::rethrow(e));
            let os = os.unwrap_or_else(|| npe("sys::OutStream"));
            if ns.t(ret).is(os) {
                if let ExprKind::Interpolation { call_ok, .. } = &mut ns.ast.expr_mut(arg_list[0]).kind {
                    *call_ok = true;
                } else {
                    throw("java.lang.ClassCastException", "cannot be cast to sedonac.ast.Expr$Interpolation");
                }
            } else {
                let msg = format!("String interpolation requires that '{}' return OutStream", ns.s(slot).qname());
                self.c.err_loc(&msg, Some(loc.clone()));
            }
        }

        // add implicit this if needed
        let ns = &mut self.c.ns;
        if call_target.is_none() && !ns.s(slot).is_static() {
            let this = ns.new_this(loc);
            if let Some(n) = ns.ast.expr_mut(call).kind.name_expr_mut() {
                n.target = Some(this);
            }
        }

        call
    }
}

/// `((Expr.Interpolation)e).parts`
fn interpolation_parts(ns: &Namespace, e: ExprId) -> Vec<ExprId> {
    match &ns.ast.expr(e).kind {
        ExprKind::Interpolation { parts, .. } => parts.clone(),
        other => throw("java.lang.ClassCastException", other.class_name()),
    }
}
