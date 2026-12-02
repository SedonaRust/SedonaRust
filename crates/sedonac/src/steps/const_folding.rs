//
// Copyright (c) 2008 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   18 May 08  Brian Frank  Creation
//

//! Port of `sedonac.steps.ConstFolding`.
//!
//! `expr` catches every exception in the original and returns the expression unchanged;
//! here every failure (a Java exception or a recorded `CompilerException`) is an `Err`
//! that is dropped the same way (see `DESIGN.md` §2, "Fallible helpers").

use crate::ast::ast_visitor::walk_ast;
use crate::ast::expr::{npe, JavaNumber};
use crate::ast::{expr, AstVisitor, Expr, ExprId, ExprKind, LiteralValue, SlotDefId, TypeDefId, WALK_TO_EXPRS};
use crate::compiler::Compiler;
use crate::compiler_exception::{CResult, CompilerError};
use crate::compiler_step::{CompilerStep, StepState};
use crate::namespace::{throw, Namespace};
use sedona::util::Exception;

/// ConstFolding is used to fold constant expressions such as "1+2" into "3".
pub struct ConstFolding<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
}

impl<'a> ConstFolding<'a> {
    pub fn new(c: &'a mut Compiler) -> ConstFolding<'a> {
        ConstFolding { c, step: StepState::default() }
    }
}

impl CompilerStep for ConstFolding<'_> {
    fn run(&mut self) -> CResult<()> {
        self.c.log.debug("  ConstFolding");
        let kit = self.c.ast.unwrap_or_else(|| throw("java.lang.NullPointerException", "compiler.ast"));
        walk_ast(self, kit, WALK_TO_EXPRS)?;
        self.c.quit_if_errors()
    }
}

impl AstVisitor for ConstFolding<'_> {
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

    fn expr(&mut self, e: ExprId) -> CResult<ExprId> {
        // ignore any errors which should be caught in CheckErrors
        Ok(self.try_fold(e).unwrap_or(e))
    }
}

/// Anything the original's `catch (Exception e)` catches.
type Fold<T> = Result<T, CompilerError>;

fn rte() -> CompilerError {
    CompilerError::Java(Exception::bare("java.lang.RuntimeException"))
}

impl ConstFolding<'_> {
    fn try_fold(&mut self, e: ExprId) -> Fold<ExprId> {
        match self.c.ns.ast.expr(e).kind {
            // always fold unary for negatives
            ExprKind::Unary { .. } => return self.fold_unary(e),
            // maybe fold interpolation...
            ExprKind::Interpolation { .. } => return self.fold_interpolation(e),
            // maybe fold cast...
            ExprKind::Cast { .. } => return self.fold_cast(e),
            _ => {}
        }

        // if optimize is turned off then bail
        if !self.c.optimize {
            return Ok(e);
        }

        if let ExprKind::Binary { .. } = self.c.ns.ast.expr(e).kind {
            return self.fold_binary(e);
        }
        Ok(e)
    }

    ////////////////////////////////////////////////////////////////
    // Unary
    ////////////////////////////////////////////////////////////////

    fn fold_unary(&mut self, e: ExprId) -> Fold<ExprId> {
        let ns = &mut self.c.ns;
        let x = ns.ast.expr(e);
        let operand = match x.kind {
            ExprKind::Unary { operand, .. } => operand,
            _ => unreachable!(),
        };
        if !ns.ast.expr(operand).is_literal() {
            return Ok(e);
        }

        if x.id == expr::NEGATE {
            return Ok(ns.try_literal_negate(operand)?);
        }

        Ok(e)
    }

    ////////////////////////////////////////////////////////////////
    // Interpolation
    ////////////////////////////////////////////////////////////////

    /// Only fold interpolations if optimizing or if in a non-printing context. We
    /// know we are in a non-printing context if `Expr.Interpolation#callOk`
    /// is false, since it only gets set when the interpolation is an argument
    /// to a method that returns a Sys::OutStream.
    fn fold_interpolation(&mut self, e: ExprId) -> Fold<ExprId> {
        let optimize = self.c.optimize;
        let ns = &mut self.c.ns;
        let (parts, call_ok) = match &ns.ast.expr(e).kind {
            ExprKind::Interpolation { parts, call_ok, .. } => (parts.clone(), *call_ok),
            _ => unreachable!(),
        };
        if !optimize && call_ok {
            return Ok(e);
        }

        let mut folded = vec![ns.try_interpolation_first(e)?];
        for cur in parts.iter().skip(1).copied() {
            let top_index = folded.len() - 1;
            let top = folded[top_index];
            if ns.ast.expr(top).id == expr::STR_LITERAL && ns.ast.expr(cur).id == expr::STR_LITERAL {
                // String concatenation: a null string is "null"
                let a = lit_string(ns, top)?;
                let b = lit_string(ns, cur)?;
                let concat = format!("{}{}", a, b);
                let loc = ns.ast.expr(top).loc.clone();
                folded[top_index] = ns.new_literal(loc, expr::STR_LITERAL, LiteralValue::Str(concat));
                continue;
            }
            folded.push(cur);
        }
        let single = if folded.len() == 1 { Some(folded[0]) } else { None };
        if let ExprKind::Interpolation { parts, .. } = &mut ns.ast.expr_mut(e).kind {
            *parts = folded;
        }
        // size can only be 1 if folded to a single STR_LITERAL
        Ok(single.unwrap_or(e))
    }

    ////////////////////////////////////////////////////////////////
    // Cast
    ////////////////////////////////////////////////////////////////

    fn fold_cast(&mut self, e: ExprId) -> Fold<ExprId> {
        let optimize = self.c.optimize;
        let ns = &mut self.c.ns;
        let x = ns.ast.expr(e);
        let target = match x.kind {
            ExprKind::Cast { target } => target,
            _ => unreachable!(),
        };
        if !ns.ast.expr(target).is_literal() {
            return Ok(e);
        }
        let loc = x.loc.clone();
        let ty = x.ty.ok_or_else(npe)?;
        let t = ns.t(ty);

        if t.is_integer() {
            // (byte) and (short) casts are really casts to (int) since the svm
            // will always expand byte/short fields to 32-bit int when loading them.
            // This behavior is sort of weird, so we're only going to do it when
            // optimization is on.
            if !optimize && (t.is_byte() || t.is_short()) {
                return Ok(e);
            }

            let i = number(ns, target)?.int_value();
            return Ok(ns.new_literal(loc, expr::INT_LITERAL, LiteralValue::Int(i)));
        }

        if t.is_long() {
            let l = number(ns, target)?.long_value();
            return Ok(ns.new_literal(loc, expr::LONG_LITERAL, LiteralValue::Long(l)));
        }

        if t.is_float() {
            let f = number(ns, target)?.float_value();
            return Ok(ns.new_literal(loc, expr::FLOAT_LITERAL, LiteralValue::Float(f)));
        }

        if t.is_double() {
            let d = number(ns, target)?.double_value();
            return Ok(ns.new_literal(loc, expr::DOUBLE_LITERAL, LiteralValue::Double(d)));
        }

        Ok(e)
    }

    ////////////////////////////////////////////////////////////////
    // Binary
    ////////////////////////////////////////////////////////////////

    fn fold_binary(&mut self, e: ExprId) -> Fold<ExprId> {
        let ns = &self.c.ns;
        let (op, lhs, rhs) = match &ns.ast.expr(e).kind {
            ExprKind::Binary { op, lhs, rhs } => (op, *lhs, *rhs),
            _ => unreachable!(),
        };

        // don't try fold unless lhs and rhs have same
        // type (most likely an error to catch in CheckErrors)
        if ns.ast.expr(lhs).ty != ns.ast.expr(rhs).ty && !op.is_shift() {
            return Ok(e);
        }

        // if both lhs and rhs are literals
        let (l, r) = (ns.ast.expr(lhs), ns.ast.expr(rhs));
        if l.is_literal() && r.is_literal() {
            return self.fold_literals(e);
        }

        // if lhs is a literal and rhs is zero
        if r.is_literal() && r.try_is_zero()? {
            return self.fold_zero(e);
        }

        // we're out of ideas
        Ok(e)
    }

    ////////////////////////////////////////////////////////////////
    // Binary - Two Literals
    ////////////////////////////////////////////////////////////////

    fn fold_literals(&mut self, e: ExprId) -> Fold<ExprId> {
        let ns = &mut self.c.ns;
        let x = ns.ast.expr(e);
        let (lhs, rhs) = match x.kind {
            ExprKind::Binary { lhs, rhs, .. } => (lhs, rhs),
            _ => unreachable!(),
        };
        let (l, r) = (ns.ast.expr(lhs), ns.ast.expr(rhs));
        if !l.is_literal() || !r.is_literal() {
            throw("java.lang.IllegalStateException", "");
        }

        let loc = x.loc.clone();
        let id = l.id;
        let ty = l.ty;
        let b = r.try_as_number()?;
        let a = l.try_as_number()?;

        // binary typed by lhs
        let v = match x.id {
            expr::ADD => add(a, b)?,
            expr::MUL => mul(a, b)?,
            expr::DIV => div(a, b)?,
            expr::MOD => modulo(a, b)?,
            expr::SUB => sub(a, b)?,
            expr::BIT_OR => bit_or(a, b)?,
            expr::BIT_XOR => bit_xor(a, b)?,
            expr::BIT_AND => bit_and(a, b)?,
            expr::LSHIFT => lshift(a, b)?,
            expr::RSHIFT => rshift(a, b)?,
            _ => return Ok(e),
        };

        // new Expr.Literal(loc, id, type, value): the type as is (even null)
        let mut lit = Expr::new(loc, id, ExprKind::Literal { value: v });
        lit.ty = ty;
        Ok(ns.ast.add_expr(lit))
    }

    ////////////////////////////////////////////////////////////////
    // Fold Zero RHS
    ////////////////////////////////////////////////////////////////

    fn fold_zero(&mut self, e: ExprId) -> Fold<ExprId> {
        let x = self.c.ns.ast.expr(e);
        let (lhs, rhs) = match x.kind {
            ExprKind::Binary { lhs, rhs, .. } => (lhs, rhs),
            _ => unreachable!(),
        };

        match x.id {
            // identity
            expr::ADD | expr::SUB | expr::BIT_OR | expr::BIT_XOR | expr::LSHIFT | expr::RSHIFT => Ok(lhs),
            // always zero
            expr::MUL | expr::BIT_AND => Ok(rhs),
            // bad
            expr::DIV => {
                let loc = x.loc.clone();
                Err(self.c.err_loc("Divide by zero", Some(loc)).into())
            }
            _ => Ok(e),
        }
    }
}

/// `top.toLiteral().asString()` in a string concatenation (`null` prints as "null").
fn lit_string(ns: &Namespace, e: ExprId) -> Result<String, Exception> {
    let lit = ns.try_expr_to_literal(e)?.ok_or_else(npe)?;
    Ok(ns.ast.expr(lit).try_as_string()?.unwrap_or("null").to_string())
}

/// `(Number)expr.toLiteral().value`
fn number(ns: &Namespace, e: ExprId) -> Result<JavaNumber, Exception> {
    let lit = ns.try_expr_to_literal(e)?.ok_or_else(npe)?;
    ns.ast.expr(lit).try_as_number()
}

fn arith() -> CompilerError {
    CompilerError::Java(Exception::new("java.lang.ArithmeticException", "/ by zero"))
}

fn add(a: JavaNumber, b: JavaNumber) -> Fold<LiteralValue> {
    Ok(match a {
        JavaNumber::Int(_) => LiteralValue::Int(a.int_value().wrapping_add(b.int_value())),
        JavaNumber::Long(_) => LiteralValue::Long(a.long_value().wrapping_add(b.long_value())),
        JavaNumber::Float(_) => LiteralValue::Float(a.float_value() + b.float_value()),
        JavaNumber::Double(_) => LiteralValue::Double(a.double_value() + b.double_value()),
    })
}

fn mul(a: JavaNumber, b: JavaNumber) -> Fold<LiteralValue> {
    Ok(match a {
        JavaNumber::Int(_) => LiteralValue::Int(a.int_value().wrapping_mul(b.int_value())),
        JavaNumber::Long(_) => LiteralValue::Long(a.long_value().wrapping_mul(b.long_value())),
        JavaNumber::Float(_) => LiteralValue::Float(a.float_value() * b.float_value()),
        JavaNumber::Double(_) => LiteralValue::Double(a.double_value() * b.double_value()),
    })
}

fn div(a: JavaNumber, b: JavaNumber) -> Fold<LiteralValue> {
    Ok(match a {
        JavaNumber::Int(_) => {
            let d = b.int_value();
            if d == 0 {
                return Err(arith());
            }
            LiteralValue::Int(a.int_value().wrapping_div(d))
        }
        JavaNumber::Long(_) => {
            let d = b.long_value();
            if d == 0 {
                return Err(arith());
            }
            LiteralValue::Long(a.long_value().wrapping_div(d))
        }
        JavaNumber::Float(_) => LiteralValue::Float(a.float_value() / b.float_value()),
        JavaNumber::Double(_) => LiteralValue::Double(a.double_value() / b.double_value()),
    })
}

fn modulo(a: JavaNumber, b: JavaNumber) -> Fold<LiteralValue> {
    Ok(match a {
        JavaNumber::Int(_) => {
            let d = b.int_value();
            if d == 0 {
                return Err(arith());
            }
            LiteralValue::Int(a.int_value().wrapping_rem(d))
        }
        JavaNumber::Long(_) => {
            let d = b.long_value();
            if d == 0 {
                return Err(arith());
            }
            LiteralValue::Long(a.long_value().wrapping_rem(d))
        }
        JavaNumber::Float(_) => LiteralValue::Float(a.float_value() % b.float_value()),
        JavaNumber::Double(_) => LiteralValue::Double(a.double_value() % b.double_value()),
    })
}

fn sub(a: JavaNumber, b: JavaNumber) -> Fold<LiteralValue> {
    Ok(match a {
        JavaNumber::Int(_) => LiteralValue::Int(a.int_value().wrapping_sub(b.int_value())),
        JavaNumber::Long(_) => LiteralValue::Long(a.long_value().wrapping_sub(b.long_value())),
        JavaNumber::Float(_) => LiteralValue::Float(a.float_value() - b.float_value()),
        JavaNumber::Double(_) => LiteralValue::Double(a.double_value() - b.double_value()),
    })
}

fn bit_or(a: JavaNumber, b: JavaNumber) -> Fold<LiteralValue> {
    match a {
        JavaNumber::Int(_) => Ok(LiteralValue::Int(a.int_value() | b.int_value())),
        JavaNumber::Long(_) => Ok(LiteralValue::Long(a.long_value() | b.long_value())),
        _ => Err(rte()),
    }
}

fn bit_and(a: JavaNumber, b: JavaNumber) -> Fold<LiteralValue> {
    match a {
        JavaNumber::Int(_) => Ok(LiteralValue::Int(a.int_value() & b.int_value())),
        JavaNumber::Long(_) => Ok(LiteralValue::Long(a.long_value() & b.long_value())),
        _ => Err(rte()),
    }
}

fn bit_xor(a: JavaNumber, b: JavaNumber) -> Fold<LiteralValue> {
    match a {
        JavaNumber::Int(_) => Ok(LiteralValue::Int(a.int_value() ^ b.int_value())),
        JavaNumber::Long(_) => Ok(LiteralValue::Long(a.long_value() ^ b.long_value())),
        _ => Err(rte()),
    }
}

/// Java shifts mask the count (`& 31` for int, `& 63` for long): `wrapping_shl/shr`.
fn lshift(a: JavaNumber, b: JavaNumber) -> Fold<LiteralValue> {
    match a {
        JavaNumber::Int(_) => Ok(LiteralValue::Int(a.int_value().wrapping_shl(b.int_value() as u32))),
        JavaNumber::Long(_) => Ok(LiteralValue::Long(a.long_value().wrapping_shl(b.int_value() as u32))),
        _ => Err(rte()),
    }
}

fn rshift(a: JavaNumber, b: JavaNumber) -> Fold<LiteralValue> {
    match a {
        JavaNumber::Int(_) => Ok(LiteralValue::Int(a.int_value().wrapping_shr(b.int_value() as u32))),
        JavaNumber::Long(_) => Ok(LiteralValue::Long(a.long_value().wrapping_shr(b.int_value() as u32))),
        _ => Err(rte()),
    }
}
