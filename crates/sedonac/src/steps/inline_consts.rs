//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   21 Mar 07  Brian Frank  Creation
//

//! Port of `sedonac.steps.InlineConsts`.

use crate::compiler::Compiler;
use crate::compiler_exception::CResult;
use crate::compiler_step::{CompilerStep, StepState};
use crate::asm::code_asm::{load_int_op, load_literal};
use crate::ast::{expr, LiteralValue};
use crate::ir::{IrOp, IrSlotId, ResolvedArg};
use crate::location::Location;
use crate::namespace::{throw, SlotRef};
use crate::scode::scode as SCode;

/// InlineConsts walks all the IrOp operations and replaces operations
/// which reference constants with their literal representation.  This
/// step is also used to predefine standard sys kit definitions such as
/// Sys.kitsLen.
pub struct InlineConsts<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
}

impl<'a> InlineConsts<'a> {
    pub fn new(c: &'a mut Compiler) -> InlineConsts<'a> {
        InlineConsts { c, step: StepState::default() }
    }
}

impl CompilerStep for InlineConsts<'_> {
    fn run(&mut self) -> CResult<()> {
        self.c.log.debug("  InlineConsts");

        self.predefines()?;

        let methods = self.c.flat.as_ref().map(|f| f.methods.clone()).unwrap_or_default();
        for m in methods {
            self.inline_method(m)?;
        }

        self.c.quit_if_errors()
    }
}

impl InlineConsts<'_> {
    ////////////////////////////////////////////////////////////////
    // Predefines
    ////////////////////////////////////////////////////////////////

    fn predefines(&mut self) -> CResult<()> {
        let ref_size = self.c.image.as_ref().map(|i| i.ref_size).unwrap_or_else(|| throw("java.lang.NullPointerException", "compiler.image"));
        let (kits_len, logs_len) = match self.c.flat.as_ref() {
            Some(f) => (f.kits.len() as i32, f.log_defines.len() as i32),
            None => throw("java.lang.NullPointerException", "flat"),
        };
        self.predefine("sys::Sys.sizeofRef", ref_size)?;
        self.predefine("sys::Sys.kitsLen", kits_len)?;
        self.predefine("sys::Sys.logsLen", logs_len)?;
        Ok(())
    }

    fn predefine(&mut self, qname: &str, value: i32) -> CResult<()> {
        let ns = &mut self.c.ns;
        let f = match ns.resolve_slot(qname, false).map_err(crate::compiler_exception::CompilerError::Java)? {
            Some(SlotRef::Ir(f)) => f,
            Some(SlotRef::Def(_)) => throw("java.lang.ClassCastException", "sedonac.ast.FieldDef cannot be cast to sedonac.ir.IrField"),
            None => throw("java.lang.NullPointerException", qname),
        };
        let lit = ns.new_literal(Location::from_string("synthetic"), expr::INT_LITERAL, LiteralValue::Int(value));
        ns.ir.field_mut(f).define = Some(lit);
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // Inlines
    ////////////////////////////////////////////////////////////////

    fn inline_method(&mut self, m: IrSlotId) -> CResult<()> {
        let Some(mut ops) = self.c.ns.ir.method_mut(m).code.take() else { return Ok(()) };
        let mut result = Ok(());
        for i in 0..ops.len() {
            let op = std::mem::take(&mut ops[i]);
            match self.inline_op(op) {
                Ok(op) => ops[i] = op,
                Err(e) => {
                    result = Err(e);
                    break;
                }
            }
        }
        self.c.ns.ir.method_mut(m).code = Some(ops);
        result
    }

    fn inline_op(&mut self, op: IrOp) -> CResult<IrOp> {
        match op.opcode {
            SCode::SizeOf => Ok(self.size_of(op)),
            SCode::LoadDefine => self.load_define(op),
            _ => Ok(op),
        }
    }

    fn size_of(&mut self, op: IrOp) -> IrOp {
        let ty = op.arg_to_type().unwrap_or_else(|| throw("java.lang.NullPointerException", "argToType"));
        let size = self.c.ns.t(ty).sizeof();
        load_int_op(size)
    }

    fn load_define(&mut self, mut op: IrOp) -> CResult<IrOp> {
        let field = match op.arg_to_slot() {
            Some(SlotRef::Ir(f)) => f,
            Some(SlotRef::Def(_)) => throw("java.lang.ClassCastException", "sedonac.ast.FieldDef cannot be cast to sedonac.ir.IrField"),
            None => throw("java.lang.NullPointerException", "argToField"),
        };
        let ns = &self.c.ns;
        let ty = ns.t(ns.ir.field(field).ty);

        // in the end a Log definition becomes a
        // normal static field
        if ty.is_log() {
            op.opcode = SCode::LoadConstStatic;
            return Ok(op);
        }

        // array literals use an internal bytecode which actually
        // gets written as LoadBuf (to maintain compatibility with
        // older SVMs); we stash the literal instance on the op itself
        if ty.is_array() {
            op.opcode = SCode::LoadArrayLiteral;
            let define = ns.s(SlotRef::Ir(field)).define().unwrap_or_else(|| throw("java.lang.NullPointerException", "define"));
            op.resolved_arg = Some(ResolvedArg::Literal(define));
            return Ok(op);
        }

        let define = ns.ir.field(field).define.unwrap_or_else(|| throw("java.lang.NullPointerException", "define"));
        load_literal(ns, define)
    }
}
