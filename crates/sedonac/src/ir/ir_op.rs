//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   14 Mar 07  Brian Frank  Creation
//

//! Port of `sedonac.ir.IrOp`.
//!
//! Ops are values inside `IrMethod.code`, but Java code that aliases op objects must be
//! reproduced on those values.  The known case is `OptimizeIr.join`: the new array `n`
//! shares op objects with the old array `o` (`n[i] = o[i]` below `at`, `n[i-1] = o[i]`
//! above `at+1`, and `n[at] = x` where `x` may be `b == o[at+1]`).  The label loop mutates
//! ops through `n` (index, jump arg, switch args) and, when it hits the revert case,
//! iterates `o`, adding 1 to every jump label `>= at` -- including ops it never
//! decremented -- and leaves rewritten switch args as they are.  The port must apply
//! every mutation to the one op value it lands on in Java: keep the ops in one `Vec`,
//! map `n`'s positions to `o`'s indices (plus `x` when it is a new op), mutate in place,
//! and only then build the new `Vec` (or keep the old one on revert).  Cloning ops into
//! a new `Vec` and falling back to the untouched old one gives different labels.

use crate::ast::ExprId;
use crate::location::Location;
use crate::namespace::{Namespace, SlotRef, TypeRef};
use crate::scode::scode as SCode;
use sedona::util::{java, text_util, Exception};
use sedona::Buf;
use std::fmt;

/// `IrOp.resolvedArg` (`Object`): a `Type` or a `Slot` (an `IrSlot` after `ResolveIR`),
/// or the define's `Expr.Literal` that `InlineConsts.loadDefine` stashes on a
/// `LoadArrayLiteral` op (read back by `ImageGen.opArg` for `arrayArg`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolvedArg {
    Type(TypeRef),
    Slot(SlotRef),
    /// an `Expr.Literal` (array literal of a define)
    Literal(ExprId),
}

/// used to indicate instructions associated with assigning
/// to a static field - in Sedona we have an implicit static
/// base address which Java doesn't have
pub const STATIC_FIELD: i32 = 0x01;

/// used to indicate instructions which should be
/// ignored by the Java assembler
pub const IGNORE_JAVA: i32 = 0x02;

/// `sedonac.ir.IrOp`: one instruction in IR form.
#[derive(Debug, Clone, Default)]
pub struct IrOp {
    /// logical index in IR list of opcodes
    pub index: i32,
    /// opcode id
    pub opcode: i32,
    /// argument in IR String format
    pub arg: Option<String>,
    /// if arg resolves to Type, IrSlot
    pub resolved_arg: Option<ResolvedArg>,
    /// position from beginning of bytecode/scode image
    pub pos: i32,
    /// available during assembly from AST
    pub loc: Option<Location>,
    /// type carried thru during assembly from AST
    pub ty: Option<TypeRef>,
    /// bitmask to indicate special cases
    pub flags: i32,
    /// Membership in `OptimizeIr.noPeephole` (a `HashSet` of ops by identity, cleared at
    /// the start of each method).  The mark travels with the op when `peephole` returns
    /// `b` itself and the op moves to another index.  Never written to IR.  `OptimizeIr`
    /// clears it on every op of a method before and after optimizing it.
    pub no_peephole: bool,
}

impl IrOp {
    /// `new IrOp(opcode)`
    pub fn new(opcode: i32) -> IrOp {
        IrOp { opcode, ..IrOp::default() }
    }

    /// `new IrOp(opcode, String arg)`
    pub fn with_arg(opcode: i32, arg: impl Into<String>) -> IrOp {
        IrOp { opcode, arg: Some(arg.into()), ..IrOp::default() }
    }

    /// `new IrOp(opcode, int arg)`
    pub fn with_int(opcode: i32, arg: i32) -> IrOp {
        IrOp::with_arg(opcode, arg.to_string())
    }

    /// `new IrOp(opcode, Type arg)`: the arg is the type's qname.
    pub fn with_type(ns: &Namespace, opcode: i32, arg: TypeRef) -> IrOp {
        IrOp { opcode, arg: Some(ns.t(arg).qname()), resolved_arg: Some(ResolvedArg::Type(arg)), ..IrOp::default() }
    }

    /// `new IrOp(opcode, Slot arg)`: the arg is the slot's qname.
    pub fn with_slot(ns: &Namespace, opcode: i32, arg: SlotRef) -> IrOp {
        IrOp { opcode, arg: Some(ns.s(arg).qname().to_string()), resolved_arg: Some(ResolvedArg::Slot(arg)), ..IrOp::default() }
    }

    pub fn arg_type(&self) -> i32 {
        SCode::arg_type(self.opcode)
    }

    pub fn is_jump(&self) -> bool {
        self.arg_type() == SCode::jmpArg || self.arg_type() == SCode::jmpfarArg
    }

    pub fn is_field_op(&self) -> bool {
        self.arg_type() == SCode::fieldArg
    }

    fn arg_str(&self) -> Result<&str, Exception> {
        self.arg.as_deref().ok_or_else(|| Exception::bare("java.lang.NullPointerException"))
    }

    /// `argToInt()`: `Integer.parseInt(arg)`.
    pub fn arg_to_int(&self) -> Result<i32, Exception> {
        java::parse_int(self.arg_str()?)
    }

    /// `argToLong()`: the arg must end with `L`.
    pub fn arg_to_long(&self) -> Result<i64, Exception> {
        let arg = self.arg_str()?;
        match arg.strip_suffix('L') {
            Some(s) => java::parse_long(s),
            None => Err(Exception::illegal_state(format!("{} doesn't end with L", self))),
        }
    }

    /// `argToFloat()`: `null` is NaN, else the arg must end with `F`.
    pub fn arg_to_float(&self) -> Result<f32, Exception> {
        let arg = self.arg_str()?;
        if arg == "null" {
            return Ok(f32::NAN);
        }
        match arg.strip_suffix('F') {
            Some(s) => java::parse_float(s),
            None => Err(Exception::illegal_state(format!("{} doesn't end with F", self))),
        }
    }

    /// `argToDouble()`: `null` is NaN, else the arg must end with `D`.
    pub fn arg_to_double(&self) -> Result<f64, Exception> {
        let arg = self.arg_str()?;
        if arg == "null" {
            return Ok(f64::NAN);
        }
        match arg.strip_suffix('D') {
            Some(s) => java::parse_double(s),
            None => Err(Exception::illegal_state(format!("{} doesn't end with D", self))),
        }
    }

    /// `argToStr()`: the unquoted, unescaped string literal.
    pub fn arg_to_str(&self) -> Result<String, Exception> {
        let arg = self.arg_str()?;
        if !arg.starts_with('"') {
            return Err(Exception::illegal_state(format!("{} isn't quoted", self)));
        }
        // arg.substring(1, arg.length()-1)
        let inner = if arg.len() >= 2 { &arg[1..arg.len() - 1] } else { "" };
        text_util::from_literal(inner)
    }

    /// `argToBuf()`
    pub fn arg_to_buf(&self) -> Result<Buf, Exception> {
        Buf::from_string(self.arg_str()?)
    }

    /// `argToType()` (null if unresolved)
    pub fn arg_to_type(&self) -> Option<TypeRef> {
        match self.resolved_arg {
            None => None,
            Some(ResolvedArg::Type(t)) => Some(t),
            Some(ResolvedArg::Slot(_)) => crate::namespace::throw("java.lang.ClassCastException", "Slot cannot be cast to Type"),
            Some(ResolvedArg::Literal(_)) => crate::namespace::throw("java.lang.ClassCastException", "sedonac.ast.Expr$Literal cannot be cast to sedonac.namespace.Type"),
        }
    }

    /// `argToSlot()` / `argToField()` / `argToMethod()` (null if unresolved)
    pub fn arg_to_slot(&self) -> Option<SlotRef> {
        match self.resolved_arg {
            None => None,
            Some(ResolvedArg::Slot(s)) => Some(s),
            Some(ResolvedArg::Type(_)) => crate::namespace::throw("java.lang.ClassCastException", "Type cannot be cast to Slot"),
            Some(ResolvedArg::Literal(_)) => crate::namespace::throw("java.lang.ClassCastException", "sedonac.ast.Expr$Literal cannot be cast to sedonac.namespace.Slot"),
        }
    }

    /// `(Expr.Literal)op.resolvedArg` (`ImageGen.opArg`, `arrayArg`)
    pub fn arg_to_literal(&self) -> Option<ExprId> {
        match self.resolved_arg {
            None => None,
            Some(ResolvedArg::Literal(e)) => Some(e),
            Some(_) => crate::namespace::throw("java.lang.ClassCastException", "cannot be cast to sedonac.ast.Expr$Literal"),
        }
    }

    pub fn opcode_name(&self) -> String {
        SCode::name(self.opcode)
    }
}

impl fmt::Display for IrOp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.opcode_name())?;
        if let Some(arg) = &self.arg {
            write!(f, " {}", arg)?;
        }
        Ok(())
    }
}
