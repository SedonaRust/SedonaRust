//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   16 Aug 06  Brian Frank  Creation
//

//! Port of `sedonac.ast.AstVisitor` together with the `walk` methods of the AST nodes
//! (`TypeDef.walk`, `FieldDef.walk`, `MethodDef.walk`, `ParamDef.walk`, `FacetDef.walk`,
//! `FacetsNode.walkFacets`, `Block.walk`, `Stmt.walk`, `Stmt.Case.walk`, `Expr.walk`).
//!
//! The walkers follow the Java code exactly, including its quirks:
//!
//! * `expr = expr.walk(visitor)`: the walker writes the id returned by
//!   [`AstVisitor::expr`] back into the parent field it read the child from;
//! * loops over `ArrayList`s re-read the length on every iteration (a visitor may add slots
//!   or statements while they are walked, and the new ones are visited too);
//! * a `Cast`, `StaticType` and `New` visit their type twice / in `doWalk`, as in Java;
//! * a statement is not replaceable (`Stmt.walk` returns nothing);
//! * `Expr[]` arrays (`Call.args`, `FieldDef.ctorArgs`) are lists in
//!   [`super::Ast::expr_lists`]: the walker reads the list id, walks the element and writes
//!   the replacement into that list, so two holders of one array see each other's
//!   replacements, as in Java.
//!
//! Constraint on visitors: apart from `Expr[]` lists, the walkers read a node's fields
//! once, before walking any child (they clone the `StmtKind` / `ExprKind`), while Java
//! re-reads each sibling field after the previous child's walk (`For` reads `cond` after
//! `init.walk`, `If` reads `trueBlock` after `cond.walk`, `Cond` / `Interpolation` read
//! their `ArrayList` per element).  No step changes a node's *other* children from inside
//! a callback of one of its children (`NormalizeExpr` replaces `Switch.cases` in
//! `enter_stmt`, before the walker reads them), so the results agree.  A visitor callback
//! must not change sibling fields of the node being walked; if a port needs that, change
//! the walker to re-read the field, do not work around it in the step.
//!
//! Super calls: see [`crate::compiler_step::StepState`]; mirror each Java override's
//! `super.xxx(..)` call exactly, including where it is missing.

use super::{BlockId, ExprId, ExprKind, FacetsNodeRef, KitDefId, SlotDefId, SlotDefKind, StmtId, StmtKind, TypeDefId};
use crate::compiler_exception::CResult;
use crate::namespace::{Namespace, SlotRef, TypeRef};

pub const WALK_TO_TYPES: i32 = 1;
pub const WALK_TO_SLOTS: i32 = 2;
pub const WALK_TO_EXPRS: i32 = 3;

/// `sedonac.ast.AstVisitor`.  Every callback may throw (`CResult`).
///
/// Implementors give the walker access to the namespace that owns the AST arena.  For a
/// `CompilerStep`, see [`crate::compiler_step::StepState`]: the callbacks that
/// `CompilerStep` overrides must keep its bookkeeping exactly as the Java step does.
pub trait AstVisitor {
    /// The namespace holding the AST being walked.
    fn ns(&mut self) -> &mut Namespace;

    fn enter_type(&mut self, _t: TypeDefId) -> CResult<()> {
        Ok(())
    }
    fn exit_type(&mut self, _t: TypeDefId) -> CResult<()> {
        Ok(())
    }
    fn enter_method(&mut self, _m: SlotDefId) -> CResult<()> {
        Ok(())
    }
    fn exit_method(&mut self, _m: SlotDefId) -> CResult<()> {
        Ok(())
    }
    fn enter_field(&mut self, _f: SlotDefId) -> CResult<()> {
        Ok(())
    }
    fn exit_field(&mut self, _f: SlotDefId) -> CResult<()> {
        Ok(())
    }
    fn enter_block(&mut self, _b: BlockId) -> CResult<()> {
        Ok(())
    }
    fn exit_block(&mut self, _b: BlockId) -> CResult<()> {
        Ok(())
    }
    fn enter_stmt(&mut self, _s: StmtId) -> CResult<()> {
        Ok(())
    }
    fn exit_stmt(&mut self, _s: StmtId) -> CResult<()> {
        Ok(())
    }
    /// Called after the children are walked; returns the replacement (or `e`).
    fn expr(&mut self, e: ExprId) -> CResult<ExprId> {
        Ok(e)
    }
    /// Map a type reference (`AstVisitor.type`); returns the replacement (or `t`).
    fn type_(&mut self, t: TypeRef) -> CResult<TypeRef> {
        Ok(t)
    }
}

/// `CompilerStep.walkAst(depth)`: walk every type of the kit (the `types` array as it is
/// when the walk starts).
pub fn walk_ast<V: AstVisitor + ?Sized>(v: &mut V, kit: KitDefId, depth: i32) -> CResult<()> {
    let types = v.ns().ast.kit(kit).types.clone();
    for t in types {
        walk_type_def(v, t, depth)?;
    }
    Ok(())
}

/// `TypeDef.walk(visitor, depth)`
pub fn walk_type_def<V: AstVisitor + ?Sized>(v: &mut V, t: TypeDefId, depth: i32) -> CResult<()> {
    v.enter_type(t)?;

    // types
    if let Some(base) = v.ns().ast.type_def(t).base {
        let base = v.type_(base)?;
        v.ns().ast.type_def_mut(t).base = Some(base);
    }

    // facets
    walk_facets(v, FacetsNodeRef::Type(t), depth)?;

    // slots
    if depth >= WALK_TO_SLOTS {
        let mut i = 0;
        while i < v.ns().ast.type_def(t).slots.len() {
            let slot = v.ns().ast.type_def(t).slots[i];
            if let SlotRef::Def(s) = slot {
                if v.ns().ast.slot(s).parent == t {
                    walk_slot_def(v, s, depth)?;
                }
            }
            i += 1;
        }
    }

    v.exit_type(t)
}

/// `SlotDef.walk(visitor, depth)`: dispatch to the field or method walk.
pub fn walk_slot_def<V: AstVisitor + ?Sized>(v: &mut V, s: SlotDefId, depth: i32) -> CResult<()> {
    let is_method = matches!(v.ns().ast.slot(s).kind, SlotDefKind::Method(_));
    if is_method {
        walk_method_def(v, s, depth)
    } else {
        walk_field_def(v, s, depth)
    }
}

/// `FacetsNode.walkFacets(visitor, depth)` (each `FacetDef.walk`).
pub fn walk_facets<V: AstVisitor + ?Sized>(v: &mut V, node: FacetsNodeRef, depth: i32) -> CResult<()> {
    let n = v.ns().ast.facets_node(node).facet_defs.len();
    for i in 0..n {
        if depth >= WALK_TO_EXPRS {
            let val = v.ns().ast.facets_node(node).facet_defs[i].val;
            let val = walk_expr(v, val)?;
            v.ns().ast.facets_node_mut(node).facet_defs[i].val = val;
        }
    }
    Ok(())
}

/// `FieldDef.walk(visitor, depth)`
pub fn walk_field_def<V: AstVisitor + ?Sized>(v: &mut V, f: SlotDefId, depth: i32) -> CResult<()> {
    v.enter_field(f)?;
    walk_facets(v, FacetsNodeRef::Slot(f), depth)?;
    let ty = v.ns().ast.field(f).ty;
    let ty = v.type_(ty)?;
    v.ns().ast.field_mut(f).ty = ty;
    if depth >= WALK_TO_EXPRS {
        if let Some(init) = v.ns().ast.field(f).init {
            let init = walk_expr(v, init)?;
            v.ns().ast.field_mut(f).init = Some(init);
        }
        // if (ctorArgs != null) for (i < ctorArgs.length) ctorArgs[i] = ctorArgs[i].walk(v):
        // the array is read before the walk and written after it
        if v.ns().ast.field(f).ctor_args.is_some() {
            let mut i = 0;
            loop {
                let list = v.ns().ast.field(f).ctor_args.unwrap_or_else(|| npe("FieldDef.ctorArgs"));
                if i >= v.ns().ast.expr_list(list).len() {
                    break;
                }
                let arg = v.ns().ast.expr_list(list)[i];
                let arg = walk_expr(v, arg)?;
                v.ns().ast.expr_list_mut(list)[i] = arg;
                i += 1;
            }
        }
    }
    v.exit_field(f)
}

/// `MethodDef.walk(visitor, depth)`
pub fn walk_method_def<V: AstVisitor + ?Sized>(v: &mut V, m: SlotDefId, depth: i32) -> CResult<()> {
    v.enter_method(m)?;

    // facets
    walk_facets(v, FacetsNodeRef::Slot(m), depth)?;

    // types
    let ret = v.ns().ast.method(m).ret;
    let ret = v.type_(ret)?;
    v.ns().ast.method_mut(m).ret = ret;
    let params = v.ns().ast.method(m).params.clone();
    for p in params {
        // ParamDef.walk
        let ty = v.ns().ast.param(p).ty;
        let ty = v.type_(ty)?;
        v.ns().ast.param_mut(p).ty = ty;
    }

    // code
    if depth >= WALK_TO_EXPRS {
        if let Some(code) = v.ns().ast.method(m).code {
            walk_block(v, code)?;
        }
    }

    v.exit_method(m)
}

/// `Block.walk(visitor)`
pub fn walk_block<V: AstVisitor + ?Sized>(v: &mut V, b: BlockId) -> CResult<()> {
    v.enter_block(b)?;
    let mut i = 0;
    while i < v.ns().ast.block(b).stmts.len() {
        let s = v.ns().ast.block(b).stmts[i];
        walk_stmt(v, s)?;
        i += 1;
    }
    v.exit_block(b)
}

/// Walk an optional child expression and store the replacement through `set`.
fn walk_opt<V: AstVisitor + ?Sized>(v: &mut V, e: Option<ExprId>) -> CResult<Option<ExprId>> {
    match e {
        None => Ok(None),
        Some(e) => Ok(Some(walk_expr(v, e)?)),
    }
}

/// `Stmt.walk(visitor)`: `enterStmt`, `doWalk`, `exitStmt`.
pub fn walk_stmt<V: AstVisitor + ?Sized>(v: &mut V, s: StmtId) -> CResult<()> {
    v.enter_stmt(s)?;
    let kind = v.ns().ast.stmt(s).kind.clone();
    match kind {
        StmtKind::ExprStmt { expr } => {
            let n = walk_expr(v, expr)?;
            if let StmtKind::ExprStmt { expr } = &mut v.ns().ast.stmt_mut(s).kind {
                *expr = n;
            }
        }
        StmtKind::LocalDef(l) => {
            let n = walk_opt(v, l.init)?;
            if let StmtKind::LocalDef(l) = &mut v.ns().ast.stmt_mut(s).kind {
                l.init = n;
            }
            let ty = v.ns().ast.local_def(s).ty;
            let ty = v.type_(ty)?;
            v.ns().ast.local_def_mut(s).ty = ty;
        }
        StmtKind::Return { expr, .. } => {
            let n = walk_opt(v, expr)?;
            if let StmtKind::Return { expr, .. } = &mut v.ns().ast.stmt_mut(s).kind {
                *expr = n;
            }
        }
        StmtKind::If { cond, true_block, false_block } => {
            let n = walk_expr(v, cond)?;
            if let StmtKind::If { cond, .. } = &mut v.ns().ast.stmt_mut(s).kind {
                *cond = n;
            }
            walk_block(v, true_block)?;
            if let Some(f) = false_block {
                walk_block(v, f)?;
            }
        }
        StmtKind::For { init, cond, update, block } => {
            if let Some(init) = init {
                walk_stmt(v, init)?;
            }
            let c = walk_opt(v, cond)?;
            if let StmtKind::For { cond, .. } = &mut v.ns().ast.stmt_mut(s).kind {
                *cond = c;
            }
            let u = walk_opt(v, update)?;
            if let StmtKind::For { update, .. } = &mut v.ns().ast.stmt_mut(s).kind {
                *update = u;
            }
            walk_block(v, block)?;
        }
        StmtKind::Foreach { local, array, length, block } => {
            walk_stmt(v, local)?;
            let a = walk_expr(v, array)?;
            if let StmtKind::Foreach { array, .. } = &mut v.ns().ast.stmt_mut(s).kind {
                *array = a;
            }
            let l = walk_opt(v, length)?;
            if let StmtKind::Foreach { length, .. } = &mut v.ns().ast.stmt_mut(s).kind {
                *length = l;
            }
            walk_block(v, block)?;
        }
        StmtKind::While { cond, block } => {
            let c = walk_opt(v, cond)?;
            if let StmtKind::While { cond, .. } = &mut v.ns().ast.stmt_mut(s).kind {
                *cond = c;
            }
            walk_block(v, block)?;
        }
        StmtKind::DoWhile { cond, block } => {
            let c = walk_opt(v, cond)?;
            if let StmtKind::DoWhile { cond, .. } = &mut v.ns().ast.stmt_mut(s).kind {
                *cond = c;
            }
            walk_block(v, block)?;
        }
        StmtKind::Assert { cond } => {
            let c = walk_expr(v, cond)?;
            if let StmtKind::Assert { cond } = &mut v.ns().ast.stmt_mut(s).kind {
                *cond = c;
            }
        }
        StmtKind::Switch { cond, cases, default_block } => {
            let c = walk_expr(v, cond)?;
            if let StmtKind::Switch { cond, .. } = &mut v.ns().ast.stmt_mut(s).kind {
                *cond = c;
            }
            for (i, case) in cases.iter().enumerate() {
                // Case.walk
                let label = walk_expr(v, case.label)?;
                if let StmtKind::Switch { cases, .. } = &mut v.ns().ast.stmt_mut(s).kind {
                    cases[i].label = label;
                }
                if let Some(b) = case.block {
                    walk_block(v, b)?;
                }
            }
            if let Some(d) = default_block {
                walk_block(v, d)?;
            }
        }
        StmtKind::Break | StmtKind::Continue | StmtKind::Goto { .. } => {}
    }
    v.exit_stmt(s)
}

/// `Expr.walk(visitor)`: visit the type, then the children (`doWalk`), then the node
/// itself; returns the replacement.
pub fn walk_expr<V: AstVisitor + ?Sized>(v: &mut V, e: ExprId) -> CResult<ExprId> {
    let _level = crate::java_stack::enter(&crate::java_stack::WALK_EXPR);
    if let Some(t) = v.ns().ast.expr(e).ty {
        let t = v.type_(t)?;
        v.ns().ast.expr_mut(e).ty = Some(t);
    }
    do_walk_expr(v, e)?;
    v.expr(e)
}

/// The subclasses' `doWalk(visitor)`.
fn do_walk_expr<V: AstVisitor + ?Sized>(v: &mut V, e: ExprId) -> CResult<()> {
    let kind = v.ns().ast.expr(e).kind.clone();
    match kind {
        ExprKind::Literal { .. }
        | ExprKind::This
        | ExprKind::Super
        | ExprKind::InitArray { .. }
        | ExprKind::InitVirt
        | ExprKind::InitComp => {}
        ExprKind::Unary { operand, .. } => {
            let n = walk_expr(v, operand)?;
            if let ExprKind::Unary { operand, .. } = &mut v.ns().ast.expr_mut(e).kind {
                *operand = n;
            }
        }
        ExprKind::Binary { lhs, rhs, .. } => {
            let l = walk_expr(v, lhs)?;
            if let ExprKind::Binary { lhs, .. } = &mut v.ns().ast.expr_mut(e).kind {
                *lhs = l;
            }
            let r = walk_expr(v, rhs)?;
            if let ExprKind::Binary { rhs, .. } = &mut v.ns().ast.expr_mut(e).kind {
                *rhs = r;
            }
        }
        ExprKind::Cond { operands, .. } => {
            let mut new_operands = Vec::with_capacity(operands.len());
            for o in operands {
                new_operands.push(walk_expr(v, o)?);
            }
            if let ExprKind::Cond { operands, .. } = &mut v.ns().ast.expr_mut(e).kind {
                *operands = new_operands;
            }
        }
        ExprKind::Ternary { cond, true_expr, false_expr } => {
            let c = walk_expr(v, cond)?;
            if let ExprKind::Ternary { cond, .. } = &mut v.ns().ast.expr_mut(e).kind {
                *cond = c;
            }
            let t = walk_expr(v, true_expr)?;
            if let ExprKind::Ternary { true_expr, .. } = &mut v.ns().ast.expr_mut(e).kind {
                *true_expr = t;
            }
            let f = walk_expr(v, false_expr)?;
            if let ExprKind::Ternary { false_expr, .. } = &mut v.ns().ast.expr_mut(e).kind {
                *false_expr = f;
            }
        }
        ExprKind::Name(n) | ExprKind::Param { name: n, .. } | ExprKind::Local { name: n, .. } | ExprKind::Field { name: n, .. } => {
            walk_name_target(v, e, n.target)?;
        }
        ExprKind::Call { name, .. } => {
            walk_name_target(v, e, name.target)?;
            // for (i < args.length) args[i] = args[i].walk(v): `args` may be a field's
            // `ctorArgs` array (Normalize), so the replacement is written into the shared list
            let mut i = 0;
            loop {
                let list = match &v.ns().ast.expr(e).kind {
                    ExprKind::Call { args, .. } => *args,
                    other => crate::namespace::throw("java.lang.ClassCastException", other.class_name()),
                };
                if i >= v.ns().ast.expr_list(list).len() {
                    break;
                }
                let a = v.ns().ast.expr_list(list)[i];
                let n = walk_expr(v, a)?;
                v.ns().ast.expr_list_mut(list)[i] = n;
                i += 1;
            }
        }
        ExprKind::Index { target, index } => {
            let t = walk_expr(v, target)?;
            if let ExprKind::Index { target, .. } = &mut v.ns().ast.expr_mut(e).kind {
                *target = t;
            }
            let i = walk_expr(v, index)?;
            if let ExprKind::Index { index, .. } = &mut v.ns().ast.expr_mut(e).kind {
                *index = i;
            }
        }
        ExprKind::Cast { target } => {
            // type = visitor.type(type)  (a second time: Expr.walk already did it)
            if let Some(t) = v.ns().ast.expr(e).ty {
                let t = v.type_(t)?;
                v.ns().ast.expr_mut(e).ty = Some(t);
            }
            let t = walk_expr(v, target)?;
            if let ExprKind::Cast { target } = &mut v.ns().ast.expr_mut(e).kind {
                *target = t;
            }
        }
        ExprKind::StaticType => {
            if let Some(t) = v.ns().ast.expr(e).ty {
                let t = v.type_(t)?;
                v.ns().ast.expr_mut(e).ty = Some(t);
            }
        }
        ExprKind::Interpolation { parts, .. } => {
            let mut new_parts = Vec::with_capacity(parts.len());
            for p in parts {
                new_parts.push(walk_expr(v, p)?);
            }
            if let ExprKind::Interpolation { parts, .. } = &mut v.ns().ast.expr_mut(e).kind {
                *parts = new_parts;
            }
        }
        ExprKind::New { of, array_length } => {
            let o = v.type_(of)?;
            if let ExprKind::New { of, .. } = &mut v.ns().ast.expr_mut(e).kind {
                *of = o;
            }
            let l = walk_opt(v, array_length)?;
            if let ExprKind::New { array_length, .. } = &mut v.ns().ast.expr_mut(e).kind {
                *array_length = l;
            }
        }
        ExprKind::Delete { target } => {
            let t = walk_expr(v, target)?;
            if let ExprKind::Delete { target } = &mut v.ns().ast.expr_mut(e).kind {
                *target = t;
            }
        }
    }
    Ok(())
}

#[track_caller]
fn npe(what: &str) -> ! {
    crate::namespace::throw("java.lang.NullPointerException", what)
}

/// `Name.doWalk`: `if (target != null) target = target.walk(visitor)`.
fn walk_name_target<V: AstVisitor + ?Sized>(v: &mut V, e: ExprId, target: Option<ExprId>) -> CResult<()> {
    if let Some(t) = target {
        let n = walk_expr(v, t)?;
        if let Some(name) = v.ns().ast.expr_mut(e).kind.name_expr_mut() {
            name.target = Some(n);
        }
    }
    Ok(())
}
