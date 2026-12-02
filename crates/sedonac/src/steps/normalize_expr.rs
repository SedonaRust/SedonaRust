//
// Original Work:
//   Copyright (c) 2006, Brian Frank and Andy Frank
//
// Derivative Work:
//   Copyright (c) 2007 Tridium, Inc.
//   Licensed under the Academic Free License version 3.0
//
// History:
//   27 Jun 07  Brian Frank  Creation
//

//! Port of `sedonac.steps.NormalizeExpr`.

use crate::ast::ast_visitor::walk_ast;
use crate::ast::expr::rethrow;
use crate::ast::{expr, AstVisitor, ExprId, ExprKind, LiteralValue, SlotDefId, StmtId, StmtKind, TypeDefId, WALK_TO_EXPRS};
use crate::compiler::Compiler;
use crate::compiler_exception::CResult;
use crate::compiler_step::{CompilerStep, StepState};
use crate::location::Location;
use crate::namespace::{throw, Namespace, SlotRef, TypeRef};
use crate::parser::token::{self, Token};

/// NormalizeExpr is a second normalization step which occurs
/// after ResolveExpr and all the expressions have been resolved
/// and error checked.
pub struct NormalizeExpr<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
}

impl<'a> NormalizeExpr<'a> {
    pub fn new(c: &'a mut Compiler) -> NormalizeExpr<'a> {
        NormalizeExpr { c, step: StepState::default() }
    }
}

impl CompilerStep for NormalizeExpr<'_> {
    fn run(&mut self) -> CResult<()> {
        self.c.log.debug("  NormalizeExpr");
        let kit = self.c.ast.unwrap_or_else(|| throw("java.lang.NullPointerException", "compiler.ast"));
        walk_ast(self, kit, WALK_TO_EXPRS)?;
        self.c.quit_if_errors()
    }
}

fn npe(what: &str) -> ! {
    throw("java.lang.NullPointerException", what)
}

fn cce(kind: &ExprKind, to: &str) -> ! {
    // Java 21's message; both classes are in the compiler's unnamed module
    let (from, to) = (kind.class_name(), format!("sedonac.ast.Expr${}", to));
    throw(
        "java.lang.ClassCastException",
        format!("class {from} cannot be cast to class {to} ({from} and {to} are in unnamed module of loader 'app')"),
    )
}

impl AstVisitor for NormalizeExpr<'_> {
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
        Ok(())
    }

    fn exit_method(&mut self, _m: SlotDefId) -> CResult<()> {
        self.step.exit_method();
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // Statements
    ////////////////////////////////////////////////////////////////

    fn enter_stmt(&mut self, s: StmtId) -> CResult<()> {
        if self.c.ns.ast.stmt(s).id == crate::ast::stmt::SWITCH {
            self.normalize_switch(s);
        }
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // Expr
    ////////////////////////////////////////////////////////////////

    fn expr(&mut self, e: ExprId) -> CResult<ExprId> {
        // if inside an initializer, we just do a raw
        // field set, there is no need to go thru setter
        let cm = match self.step.cur_method {
            None => return Ok(e),
            Some(m) => m,
        };
        {
            let v = self.c.ns.s(SlotRef::Def(cm));
            if v.is_instance_init() || v.is_static_init() {
                return Ok(e);
            }
        }

        let x = self.c.ns.ast.expr(e);

        // if we have assignment to a property field
        if x.is_assign() {
            let lhs = match &x.kind {
                ExprKind::Binary { lhs, .. } => *lhs,
                other => cce(other, "Binary"),
            };
            if self.is_prop(lhs) {
                if x.id == expr::ASSIGN || x.id == expr::PROP_ASSIGN {
                    return self.assign(e);
                } else {
                    return self.compound_assign(e);
                }
            }
        }

        // if we are using ++/-- on property field
        if x.is_incr_decr() {
            let operand = match &x.kind {
                ExprKind::Unary { operand, .. } => *operand,
                other => cce(other, "Unary"),
            };
            if self.is_prop(operand) {
                return self.incr_decr(e);
            }
        }

        if x.id == expr::EQ || x.id == expr::NOT_EQ {
            return Ok(self.optimize_slot_literal_comparison(e));
        }

        // no changes needed
        Ok(e)
    }
}

impl NormalizeExpr<'_> {
    fn normalize_switch(&mut self, s: StmtId) {
        // normalize cases, by removing any cases
        // which fall-thru to default
        let ast = &mut self.c.ns.ast;
        if let StmtKind::Switch { cases, default_block, .. } = &mut ast.stmt_mut(s).kind {
            if default_block.is_some() {
                let mut trim = cases.len() as i32 - 1;
                while trim >= 0 {
                    if cases[trim as usize].block.is_some() {
                        break;
                    }
                    trim -= 1;
                }
                cases.truncate((trim + 1) as usize);
            }
        }
    }

    fn is_prop(&self, e: ExprId) -> bool {
        let x = self.c.ns.ast.expr(e);
        if x.id != expr::FIELD {
            return false;
        }
        match &x.kind {
            ExprKind::Field { field, .. } => self.c.ns.s(*field).is_property(),
            other => cce(other, "Field"),
        }
    }

    ////////////////////////////////////////////////////////////////
    // Slot Literal Optimization
    ////////////////////////////////////////////////////////////////

    /// optimizes conditional equality tests in the form
    ///    (slotRef == Type.slot)
    /// by changing to form
    ///    (slotRef.id == Type.slot.id)
    /// so that during scode image generation the RHS can be replaced with
    /// slot id integer constant.
    fn optimize_slot_literal_comparison(&mut self, e: ExprId) -> ExprId {
        let ns = &mut self.c.ns;
        let x = ns.ast.expr(e);
        if x.id != expr::EQ && x.id != expr::NOT_EQ {
            throw("java.lang.IllegalStateException", "must be '==' expr");
        }
        let (op, lhs, rhs) = match &x.kind {
            ExprKind::Binary { op, lhs, rhs } => (op.clone(), *lhs, *rhs),
            other => cce(other, "Binary"),
        };
        let loc = x.loc.clone();

        let (slot_literal, slot_expr) = if ns.ast.expr(lhs).id == expr::SLOT_LITERAL {
            (lhs, rhs)
        } else if ns.ast.expr(rhs).id == expr::SLOT_LITERAL {
            (rhs, lhs)
        } else {
            return e;
        };
        if !ns.ast.expr(slot_literal).is_literal() {
            cce(&ns.ast.expr(slot_literal).kind, "Literal");
        }

        let se = ns.ast.expr(slot_expr);
        let id_type = if let Some(def) = se.kind.def() {
            ns.ast.var_type(def)
        } else if let ExprKind::Field { .. } = se.kind {
            se.ty.unwrap_or_else(|| npe("Expr.type"))
        } else {
            throw("java.lang.IllegalStateException", format!("unexpected slot id expression type: {}", se.id))
        };
        let id_slot = ns.t(id_type).slot("id").unwrap_or_else(|| npe("Type.slot(\"id\")"));
        let id_qname = ns.s(id_slot).qname().to_string();

        let se_loc = se.loc.clone();
        let field = ns.resolve_field(&id_qname).unwrap_or_else(|e| rethrow(e)).unwrap_or_else(|| npe("Field"));
        let slot_id = ns.new_field_expr(se_loc, Some(slot_expr), field, false);
        let sl_loc = ns.ast.expr(slot_literal).loc.clone();
        let byte_type = ns.byte_type;
        let slot_id_literal = ns.new_literal_typed(sl_loc, expr::SLOT_ID_LITERAL, byte_type, LiteralValue::Expr(slot_literal));
        ns.new_binary(loc, op, slot_id, slot_id_literal)
    }

    ////////////////////////////////////////////////////////////////
    // Normalization
    ////////////////////////////////////////////////////////////////

    fn binary_parts(&self, e: ExprId) -> (Token, ExprId, ExprId) {
        match &self.c.ns.ast.expr(e).kind {
            ExprKind::Binary { op, lhs, rhs } => (op.clone(), *lhs, *rhs),
            other => cce(other, "Binary"),
        }
    }

    fn field_of(&self, e: ExprId) -> SlotRef {
        match &self.c.ns.ast.expr(e).kind {
            ExprKind::Field { field, .. } => *field,
            other => cce(other, "Field"),
        }
    }

    /// Handle straight assignment to a property: x = val
    fn assign(&mut self, e: ExprId) -> CResult<ExprId> {
        let (_, field_expr, val_expr) = self.binary_parts(e);
        self.set_prop(e, field_expr, val_expr)
    }

    /// Handle compound assignment to a property: x += val
    fn compound_assign(&mut self, e: ExprId) -> CResult<ExprId> {
        let (op, field_expr, rhs) = self.binary_parts(e);
        let field = self.field_of(field_expr);
        let rhs_loc = self.c.ns.ast.expr(rhs).loc.clone();

        let bin_op = Token::new(op.loc.clone(), op.assign_to_binary());
        let target = self.dup_target(field_expr, &op);
        let fexpr = self.c.ns.new_field_expr(rhs_loc.clone(), Some(target), field, false);
        let val_expr = self.c.ns.new_binary(rhs_loc, bin_op, fexpr, rhs);

        self.set_prop(e, field_expr, val_expr)
    }

    /// Handle ++/-- assignment to a property: x++
    fn incr_decr(&mut self, e: ExprId) -> CResult<ExprId> {
        let x = self.c.ns.ast.expr(e);
        let loc: Location = x.loc.clone();
        let (op, field_expr) = match &x.kind {
            ExprKind::Unary { op, operand } => (op.clone(), *operand),
            other => cce(other, "Unary"),
        };

        // can't prefix leaves right now - it would require allocating
        // a new local variable to store the old value (or reloading
        // the field and then doing the opposide incr)
        if x.leave && x.is_postfix() {
            let msg = format!("Cannot use postfix {} operator on property assignment with chaining", op);
            self.c.err_loc(&msg, Some(loc));
            return Ok(e);
        }
        let is_incr = x.is_incr();
        let t = x.ty.unwrap_or_else(|| npe("Expr.type"));
        let field = self.field_of(field_expr);

        // get 1 literal of correct type
        let ns = &mut self.c.ns;
        let one = if ns.t(t).is_integer() {
            ns.new_literal(loc.clone(), expr::INT_LITERAL, LiteralValue::Int(1))
        } else if ns.t(t).is_long() {
            ns.new_literal(loc.clone(), expr::LONG_LITERAL, LiteralValue::Long(1))
        } else if ns.t(t).is_float() {
            ns.new_literal(loc.clone(), expr::FLOAT_LITERAL, LiteralValue::Float(1.0))
        } else if ns.t(t).is_double() {
            ns.new_literal(loc.clone(), expr::DOUBLE_LITERAL, LiteralValue::Double(1.0))
        } else {
            let msg = format!("Cannot use {} operator on {}", op, ns.t(t));
            self.c.err_loc(&msg, Some(loc));
            return Ok(e);
        };

        let bin_op = Token::new(loc.clone(), if is_incr { token::PLUS } else { token::MINUS });
        let target = self.dup_target(field_expr, &op);
        let fexpr = self.c.ns.new_field_expr(loc.clone(), Some(target), field, false);
        let val_expr = self.c.ns.new_binary(loc, bin_op, fexpr, one);

        self.set_prop(e, field_expr, val_expr)
    }

    /// Given a target for a field set, return a copy of that
    /// target to use in a compound assignment or ++/--.
    fn dup_target(&mut self, field_expr: ExprId, op: &Token) -> ExprId {
        let fx = self.c.ns.ast.expr(field_expr);
        let (target, field) = match &fx.kind {
            ExprKind::Field { name, field } => (name.target.unwrap_or_else(|| npe("Field.target")), *field),
            other => cce(other, "Field"),
        };
        match self.c.ns.ast.expr(target).id {
            expr::PARAM | expr::LOCAL | expr::THIS => return target,
            _ => {}
        }

        // if we support anything without side effects,
        // we need to allocate a new local variable
        let msg = format!(
            "Cannot use {} operator to assign to property '{}' against chained base expr",
            op,
            self.c.ns.s(field).name()
        );
        let loc = fx.loc.clone();
        self.c.err_loc(&msg, Some(loc));
        target
    }

    ////////////////////////////////////////////////////////////////
    // Set Prop
    ////////////////////////////////////////////////////////////////

    /// Replace an expression which assigns to a
    /// property field with a call to setXXX.
    fn set_prop(&mut self, orig: ExprId, field_expr: ExprId, val_expr: ExprId) -> CResult<ExprId> {
        let (loc, leave) = {
            let o = self.c.ns.ast.expr(orig);
            (o.loc.clone(), o.leave)
        };
        let (field, target) = match &self.c.ns.ast.expr(field_expr).kind {
            ExprKind::Field { name, field } => (*field, name.target),
            other => cce(other, "Field"),
        };
        let slot = self.c.ns.new_literal(loc.clone(), expr::SLOT_LITERAL, LiteralValue::Slot(field));
        let args = vec![slot, val_expr];

        // map field type to set method
        let ns = &self.c.ns;
        let t: TypeRef = ns.s(field).type_();
        let tv = ns.t(t);
        let resolve = |q: &str| ns.resolve_method(q, false).unwrap_or_else(|e| rethrow(e));
        let mut m = None;
        if tv.is_bool() {
            m = resolve("sys::Component.setBool");
        }
        if tv.is_integer() {
            m = resolve("sys::Component.setInt");
        }
        if tv.is_long() {
            m = resolve("sys::Component.setLong");
        }
        if tv.is_float() {
            m = resolve("sys::Component.setFloat");
        }
        if tv.is_double() {
            m = resolve("sys::Component.setDouble");
        }
        let m = match m {
            Some(m) => m,
            None => {
                let msg = format!("Property doesn't map to setter: {}", tv.qname());
                return Err(self.c.err_loc(&msg, Some(loc)).into());
            }
        };

        // map field to call
        let call = self.c.ns.new_call_with_id(loc, expr::PROP_SET, target, m, args);

        // if we need to leave a value, then we need to use the
        // stack value of the second (args[1]), this is handled
        // specially in CodeAsm on PROP_SET
        let val_ty = self.c.ns.ast.expr(val_expr).ty;
        let c = self.c.ns.ast.expr_mut(call);
        c.ty = val_ty;
        c.leave = leave;

        Ok(call)
    }
}
