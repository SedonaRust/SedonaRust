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

//! Port of `sedonac.asm.CodeAsm`.
//!
//! The ops being assembled are a `Vec<IrOp>`; the Java code keeps references to jump ops
//! to backpatch them, which here are indices into that vector (`Cond`, `Loop`,
//! `Stmt.Goto.op`).
//!
//! Traps for the port:
//! * CodeAsm mutates the AST while assembling: it rewrites `Unary` `POST_INCR` /
//!   `POST_DECR` to `PRE_*` when the value is not left on the stack, clears `call.leave`
//!   on a `PROP_SET` call, and `logStmt` sets `call.leave = true`.  `TypeAsm` computes
//!   `maxStack` after that, and a node with two parents sees the change in both.  Mutate
//!   through `ns.ast.expr_mut(id)`; never assemble from a cloned `Expr`.
//! * `loadFloat` uses `Math.round(float)`: Java's is `floor(x + 0.5)` with saturation to
//!   `int` and NaN -> 0, while Rust's `f32::round` rounds halves away from zero.  Only
//!   integral values pass the `(float)ival == val` check that follows, so the difference
//!   is latent; port `Math.round` exactly anyway (`(x + 0.5).floor() as i32` is not exact
//!   for `0.49999997f`: use the JDK's bit-level algorithm).

use crate::ast::expr as E;
use crate::ast::stmt as S;
use crate::ast::{BlockId, ExprId, ExprKind, ParamDefId, StmtId, StmtKind};
use crate::compiler::Compiler;
use crate::compiler_exception::{CResult, CompilerError};
use crate::ir::ir_op::{IGNORE_JAVA, STATIC_FIELD};
use crate::ir::IrOp;
use crate::location::Location;
use crate::namespace::{illegal_state, throw, ArrayLen, ArrayTypeId, Namespace, SlotRef, TypeRef};
use crate::scode::scode as SCode;
use sedona::util::{text_util, Exception};

/// `CodeAsm.Cond`: jumps to backpatch.
#[derive(Debug, Clone, Default)]
pub struct Cond {
    pub true_jumps: Vec<usize>,
    pub false_jumps: Vec<usize>,
}

/// `CodeAsm.Loop`: the loop statement and its jumps to patch.
#[derive(Debug, Clone)]
pub struct Loop {
    /// `Stmt.While` or `Stmt.For` (or `Foreach`, `DoWhile`, `Switch`)
    pub stmt: StmtId,
    pub breaks: Vec<usize>,
    pub continues: Vec<usize>,
}

impl Loop {
    fn new(stmt: StmtId) -> Loop {
        Loop { stmt, breaks: Vec::new(), continues: Vec::new() }
    }
}

/// CodeAsm assembles a method body into IR ops.
pub struct CodeAsm<'a> {
    pub c: &'a mut Compiler,
    /// the type being assembled (`parent.ast`)
    pub self_: TypeRef,
    pub loc: Option<Location>,
    pub code: Vec<IrOp>,
    pub loop_stack: Vec<Loop>,
    pub gotos: Vec<StmtId>,
}

/// `NullPointerException` from dereferencing a null field.
#[track_caller]
fn npe(what: &str) -> ! {
    throw("java.lang.NullPointerException", what)
}

impl<'a> CodeAsm<'a> {
    pub fn new(c: &'a mut Compiler, self_: TypeRef) -> CodeAsm<'a> {
        CodeAsm { c, self_, loc: None, code: Vec::new(), loop_stack: Vec::new(), gotos: Vec::new() }
    }

    fn ns(&self) -> &Namespace {
        &self.c.ns
    }

    /// `throw err(msg, loc)`
    fn throw_err(&mut self, msg: &str, loc: &Location) -> CompilerError {
        self.c.err_loc(msg, Some(loc.clone())).into()
    }

    fn expr_ty(&self, e: ExprId) -> TypeRef {
        self.ns().ast.expr(e).ty.unwrap_or_else(|| npe("expr.type"))
    }

    fn expr_loc(&self, e: ExprId) -> Location {
        self.ns().ast.expr(e).loc.clone()
    }

    fn expr_id(&self, e: ExprId) -> i32 {
        self.ns().ast.expr(e).id
    }

    ////////////////////////////////////////////////////////////////
    // Assemble
    ////////////////////////////////////////////////////////////////

    /// `assemble(block)`
    pub fn assemble(&mut self, block: BlockId) -> CResult<Vec<IrOp>> {
        self.block(block)?;
        self.finish();
        Ok(std::mem::take(&mut self.code))
    }

    ////////////////////////////////////////////////////////////////
    // Statements
    ////////////////////////////////////////////////////////////////

    fn block(&mut self, block: BlockId) -> CResult<()> {
        self.loc = Some(self.ns().ast.block(block).loc.clone());
        let mut i = 0;
        while i < self.ns().ast.block(block).stmts.len() {
            let s = self.ns().ast.block(block).stmts[i];
            self.stmt(s)?;
            i += 1;
        }
        Ok(())
    }

    fn stmt(&mut self, stmt: StmtId) -> CResult<()> {
        let st = self.ns().ast.stmt(stmt);
        let (loc, id) = (st.loc.clone(), st.id);
        self.loc = Some(loc);
        let mark = self.mark() as i32;
        self.c.ns.ast.stmt_mut(stmt).mark = mark;
        match id {
            S::EXPR_STMT => self.expr_stmt(stmt),
            S::LOCAL_DEF => self.local_def_stmt(stmt),
            S::IF => self.if_stmt(stmt),
            S::RETURN => self.return_stmt(stmt),
            S::FOR => self.for_stmt(stmt),
            S::FOREACH => self.foreach_stmt(stmt),
            S::WHILE => self.while_stmt(stmt),
            S::DO_WHILE => self.do_while_stmt(stmt),
            S::BREAK => self.break_stmt(stmt),
            S::CONTINUE => self.continue_stmt(stmt),
            S::ASSERT => self.assert_stmt(stmt),
            S::GOTO => {
                self.goto_stmt(stmt);
                Ok(())
            }
            S::SWITCH => self.switch_stmt(stmt),
            _ => {
                let st = self.ns().ast.stmt(stmt);
                let msg = format!("CodeAsm not done: {}", st.kind.class_name());
                let loc = st.loc.clone();
                Err(self.throw_err(&msg, &loc))
            }
        }
    }

    fn expr_stmt(&mut self, stmt: StmtId) -> CResult<()> {
        let expr = match &self.ns().ast.stmt(stmt).kind {
            StmtKind::ExprStmt { expr } => *expr,
            _ => illegal_state(),
        };

        // check if this is a logging call
        if self.expr_id(expr) == E::CALL {
            let m = self.call_method(expr);
            let q = self.ns().s(m).qname();
            if q == "sys::Log.error" || q == "sys::Log.warning" || q == "sys::Log.message" || q == "sys::Log.trace" {
                return self.log_stmt(expr);
            }
        }

        self.expr(expr)?;
        Ok(())
    }

    fn local_def_stmt(&mut self, stmt: StmtId) -> CResult<()> {
        if let Some(init) = self.ns().ast.local_def(stmt).init {
            self.expr(init)?;
            self.store_local(stmt);
        }
        Ok(())
    }

    fn return_stmt(&mut self, stmt: StmtId) -> CResult<()> {
        let (expr, depth) = match &self.ns().ast.stmt(stmt).kind {
            StmtKind::Return { expr, foreach_depth } => (*expr, *foreach_depth),
            _ => illegal_state(),
        };

        // if we are jumping directly out of one or more foreach
        // loops, then we have to pop the working variables from
        // the stack to keep the stack balanced
        for _ in 0..depth {
            self.op0(SCode::Pop3);
        }

        match expr {
            None => {
                self.op0(SCode::ReturnVoid);
            }
            Some(e) => {
                self.expr(e)?;
                if self.ns().t(self.expr_ty(e)).is_wide() {
                    self.op0(SCode::ReturnPopWide);
                } else {
                    self.op0(SCode::ReturnPop);
                }
            }
        }
        Ok(())
    }

    fn if_stmt(&mut self, stmt: StmtId) -> CResult<()> {
        let (cond, true_block, false_block) = match &self.ns().ast.stmt(stmt).kind {
            StmtKind::If { cond, true_block, false_block } => (*cond, *true_block, *false_block),
            _ => illegal_state(),
        };
        let mut end_jump = None;
        let mut c = Cond::default();

        // NOTE: we cannot optimize the cases:
        // 1) if (true)
        // 2) if (false)
        // because there might be goto labels inside the seemingly "dead" block

        // check condition - if the condition is itself a Expr.Cond
        // then we just have it branch directly to the true/false
        // block rather than wasting instructions to push true/false
        // onto the stack
        if matches!(self.ns().ast.expr(cond).kind, ExprKind::Cond { .. }) {
            self.cond(cond, &mut c)?;
        } else {
            self.expr(cond)?;
            c.false_jumps.push(self.jump(SCode::JumpZero));
        }

        // true block
        for j in c.true_jumps.clone() {
            self.backpatch(j);
        }
        self.block(true_block)?;
        if false_block.is_some() && !self.ns().ast.block_is_exit(true_block) {
            end_jump = Some(self.jump(SCode::Jump));
        }

        // false block
        for j in c.false_jumps.clone() {
            self.backpatch(j);
        }
        if let Some(f) = false_block {
            self.block(f)?;
        }

        // end
        if let Some(j) = end_jump {
            self.backpatch(j);
        }
        Ok(())
    }

    fn while_stmt(&mut self, stmt: StmtId) -> CResult<()> {
        let (cond, block) = match &self.ns().ast.stmt(stmt).kind {
            StmtKind::While { cond, block } => (*cond, *block),
            _ => illegal_state(),
        };

        // push myself onto the loop stack so that breaks
        // and continues can register for backpatching
        let loop_idx = self.loop_stack.len();
        self.loop_stack.push(Loop::new(stmt));

        // assemble the while loop code
        let continue_mark = self.mark();
        self.expr(cond.unwrap_or_else(|| npe("stmt.cond")))?;
        let false_jump = self.jump(SCode::JumpZero);
        self.block(block)?;
        self.jump_to(SCode::Jump, continue_mark);
        let break_mark = self.mark();
        self.backpatch_to(false_jump, break_mark);

        let lp = self.loop_stack[loop_idx].clone();
        // backpatch continues
        for j in lp.continues {
            self.backpatch_to(j, continue_mark);
        }
        // backpatch breaks
        for j in lp.breaks {
            self.backpatch_to(j, break_mark);
        }

        // pop loop stack
        self.loop_stack.pop();
        Ok(())
    }

    fn do_while_stmt(&mut self, stmt: StmtId) -> CResult<()> {
        let (cond, block) = match &self.ns().ast.stmt(stmt).kind {
            StmtKind::DoWhile { cond, block } => (*cond, *block),
            _ => illegal_state(),
        };

        // push myself onto the loop stack so that breaks
        // and continues can register for backpatching
        let loop_idx = self.loop_stack.len();
        self.loop_stack.push(Loop::new(stmt));

        // assemble the do/while loop code
        let start_while = self.mark();
        self.block(block)?;
        let continue_mark = self.mark();
        self.expr(cond.unwrap_or_else(|| npe("stmt.cond")))?;
        self.jump_to(SCode::JumpNonZero, start_while);
        let break_mark = self.mark();

        let lp = self.loop_stack[loop_idx].clone();
        // backpatch continues
        for j in lp.continues {
            self.backpatch_to(j, continue_mark);
        }
        // backpatch breaks
        for j in lp.breaks {
            self.backpatch_to(j, break_mark);
        }

        // pop loop stack
        self.loop_stack.pop();
        Ok(())
    }

    fn for_stmt(&mut self, stmt: StmtId) -> CResult<()> {
        let (init, cond, update, block) = match &self.ns().ast.stmt(stmt).kind {
            StmtKind::For { init, cond, update, block } => (*init, *cond, *update, *block),
            _ => illegal_state(),
        };

        // push myself onto the loop stack so that breaks
        // and continues can register for backpatching
        let loop_idx = self.loop_stack.len();
        self.loop_stack.push(Loop::new(stmt));

        // assemble init if available
        if let Some(init) = init {
            self.stmt(init)?;
        }

        // assemble the for loop code
        let mut false_cond = None;
        let cond_mark = self.mark();
        if let Some(cond) = cond {
            self.expr(cond)?;
            false_cond = Some(self.jump(SCode::JumpZero));
        }
        self.block(block)?;
        let update_mark = self.mark();
        if let Some(update) = update {
            self.expr(update)?;
        }
        self.jump_to(SCode::Jump, cond_mark);
        let end_mark = self.mark();
        if let Some(j) = false_cond {
            self.backpatch_to(j, end_mark);
        }

        let lp = self.loop_stack[loop_idx].clone();
        // backpatch continues
        for j in lp.continues {
            self.backpatch_to(j, update_mark);
        }
        // backpatch breaks
        for j in lp.breaks {
            self.backpatch_to(j, end_mark);
        }

        // pop loop stack
        self.loop_stack.pop();
        Ok(())
    }

    fn foreach_stmt(&mut self, stmt: StmtId) -> CResult<()> {
        let (local, array, length, block) = match &self.ns().ast.stmt(stmt).kind {
            StmtKind::Foreach { local, array, length, block } => (*local, *array, *length, *block),
            _ => illegal_state(),
        };

        // push myself onto the loop stack so that breaks
        // and continues can register for backpatching
        let loop_idx = self.loop_stack.len();
        self.loop_stack.push(Loop::new(stmt));

        // push array to iterate, length, counter
        let array_type = self.as_array_type(self.expr_ty(array));
        self.expr(array)?;
        match length {
            None => {
                let len = self.ns().array(array_type).len.unwrap_or_else(|| npe("arrayType.len"));
                match self.ns().array_len(len).clone() {
                    ArrayLen::Literal(val) => self.load_int(val),
                    ArrayLen::Define(field) => {
                        let field = field.unwrap_or_else(|| npe("len.field"));
                        self.op_slot(SCode::LoadDefine, field);
                    }
                    ArrayLen::Unresolved(_) => throw(
                        "java.lang.ClassCastException",
                        "sedonac.namespace.ArrayType$UnresolvedLen cannot be cast to sedonac.namespace.ArrayType$DefineLen",
                    ),
                }
            }
            Some(length) => {
                self.expr(length)?;
            }
        }
        self.load_int(-1);

        // assemble the for loop code
        let loop_mark = self.mark();
        let to_end = self.jump(SCode::Foreach);
        self.load_array(array_type);
        self.store_local(local);
        self.block(block)?;
        self.jump_to(SCode::Jump, loop_mark);
        self.backpatch(to_end);
        let end_mark = self.mark();
        self.op0(SCode::Pop3);

        let lp = self.loop_stack[loop_idx].clone();
        // backpatch continues
        for j in lp.continues {
            self.backpatch_to(j, loop_mark);
        }
        // backpatch breaks
        for j in lp.breaks {
            self.backpatch_to(j, end_mark);
        }

        // pop loop stack
        self.loop_stack.pop();
        Ok(())
    }

    fn break_stmt(&mut self, stmt: StmtId) -> CResult<()> {
        if self.loop_stack.is_empty() {
            let loc = self.ns().ast.stmt(stmt).loc.clone();
            return Err(self.throw_err("Break outside of loop", &loc));
        }

        // right now we don't have labeled loops,
        // so we must be matched to the current loop;
        // jump and register with Loop for backpatch
        let jump = self.jump(SCode::Jump);
        if let Some(lp) = self.loop_stack.last_mut() {
            lp.breaks.push(jump);
        }
        Ok(())
    }

    fn continue_stmt(&mut self, stmt: StmtId) -> CResult<()> {
        let loc = self.ns().ast.stmt(stmt).loc.clone();
        let lp_stmt = match self.loop_stack.last() {
            None => return Err(self.throw_err("Continue outside of loop", &loc)),
            Some(lp) => lp.stmt,
        };

        // right now we don't have labeled loops,
        // so we must be matched to the current loop
        if self.ns().ast.stmt(lp_stmt).id == S::SWITCH {
            return Err(self.throw_err("continue outside of loop", &loc));
        }

        // jump and register with Loop for backpatch
        let jump = self.jump(SCode::Jump);
        if let Some(lp) = self.loop_stack.last_mut() {
            lp.continues.push(jump);
        }
        Ok(())
    }

    fn assert_stmt(&mut self, stmt: StmtId) -> CResult<()> {
        let st = self.ns().ast.stmt(stmt);
        let line = st.loc.line;
        let cond = match &st.kind {
            StmtKind::Assert { cond } => *cond,
            _ => illegal_state(),
        };
        self.expr(cond)?;
        self.op_int(SCode::Assert, line);
        Ok(())
    }

    fn goto_stmt(&mut self, stmt: StmtId) {
        // insert jump instruction
        let op = self.op0(SCode::Jump);
        if let StmtKind::Goto { op: o, .. } = &mut self.c.ns.ast.stmt_mut(stmt).kind {
            *o = Some(op);
        }

        // we'll backpatch later in finish()
        self.gotos.push(stmt);
    }

    fn switch_stmt(&mut self, stmt: StmtId) -> CResult<()> {
        let (cond, cases, default_block, loc) = match &self.ns().ast.stmt(stmt) {
            crate::ast::Stmt { kind: StmtKind::Switch { cond, cases, default_block }, loc, .. } => (*cond, cases.clone(), *default_block, loc.clone()),
            _ => illegal_state(),
        };

        // push myself onto the loop stack so that breaks
        // and continues can register for backpatching
        let loop_idx = self.loop_stack.len();
        self.loop_stack.push(Loop::new(stmt));

        // calcualte the switch range
        let (min, max) = self.calculate_range(&cases);
        let num = cases.len() as i32;
        let delta = max.wrapping_sub(min).wrapping_add(1);

        // check if range is contiguous enough
        if delta > 30 && num.wrapping_mul(3) < delta {
            let msg = format!("Switch cases too sparse: only {} cases from {} to {}; use if/else", num, min, max);
            self.c.err_loc(&msg, Some(loc));
            // the original returns without popping the loop stack
            return Ok(());
        }

        // push cond and if min not zero then normalize to zero
        self.expr(cond)?;
        if min != 0 {
            self.op(load_int_op(min));
            self.op0(SCode::IntSub);
        }

        // now write the switch opcode
        let switch_op = self.op0(SCode::Switch);
        if delta < 0 {
            throw("java.lang.NegativeArraySizeException", delta);
        }
        let mut jumps = vec![0usize; delta as usize];

        // default block goes first - it's the switch fall
        // thru, save offset to back patch jump
        let def_start = self.mark();
        let mut def_end = None;
        match default_block {
            Some(d) => {
                self.block(d)?;
                if !self.ns().ast.block_is_exit(d) {
                    def_end = Some(self.jump(SCode::Jump));
                }
            }
            None => {
                def_end = Some(self.jump(SCode::Jump));
            }
        }

        // now write each case block
        for (i, c) in cases.iter().enumerate() {
            let label = self.ns().expr_to_int_literal(c.label).unwrap_or_else(|| npe("toIntLiteral()"));
            let idx = label.wrapping_sub(min);
            let mark = self.mark();
            match usize::try_from(idx).ok().filter(|i| *i < jumps.len()) {
                Some(idx) => jumps[idx] = mark,
                None => throw("java.lang.ArrayIndexOutOfBoundsException", idx),
            }
            if let Some(b) = c.block {
                self.block(b)?;
            }
            if i == cases.len() - 1 {
                // TODO: add static code analysis to determine if fall-through to
                // default block is necessary. The current check is not very smart.
                // However, in the worst case, we are adding a single unreachable
                // opcode. This seems like a reasonable trade-off for now.

                // Last case statement will fall-through to default block.
                let b = c.block.unwrap_or_else(|| npe("c.block"));
                let last = match self.ns().ast.block(b).stmts.last() {
                    Some(s) => *s,
                    None => throw("java.lang.ArrayIndexOutOfBoundsException", "-1"),
                };
                if self.ns().ast.stmt(last).id != S::BREAK {
                    self.jump_to(SCode::Jump, def_start);
                }
            }
        }

        // fill in any no cased jumps to default
        for j in jumps.iter_mut() {
            if *j == 0 {
                *j = def_start;
            }
        }

        // backpatch breaks and default block
        let end = self.mark();
        if let Some(d) = def_end {
            self.backpatch_to(d, end);
        }
        let lp = self.loop_stack[loop_idx].clone();
        for j in lp.breaks {
            self.backpatch_to(j, end);
        }

        // translate jump table into string argument
        let s = jumps.iter().map(|j| j.to_string()).collect::<Vec<_>>().join(",");
        self.code[switch_op].arg = Some(s);

        // pop loop stack
        self.loop_stack.pop();
        Ok(())
    }

    fn calculate_range(&self, cases: &[crate::ast::Case]) -> (i32, i32) {
        if cases.is_empty() {
            return (0, 0);
        }

        let mut min = i32::MAX;
        let mut max = i32::MIN;
        for c in cases {
            let label = self.ns().expr_to_int_literal(c.label).unwrap_or_else(|| npe("toIntLiteral()"));
            if label < min {
                min = label;
            }
            if label > max {
                max = label;
            }
        }
        (min, max)
    }

    ////////////////////////////////////////////////////////////////
    // Expressions
    ////////////////////////////////////////////////////////////////

    /// `expr(expr)`
    pub fn expr(&mut self, expr: ExprId) -> CResult<ExprId> {
        let _level = crate::java_stack::enter(&crate::java_stack::CODE_ASM_EXPR);
        let x = self.ns().ast.expr(expr);
        let (loc, id) = (x.loc.clone(), x.id);
        self.loc = Some(loc);
        match id {
            E::TRUE_LITERAL | E::FALSE_LITERAL | E::INT_LITERAL | E::STR_LITERAL | E::BUF_LITERAL | E::NULL_LITERAL | E::TYPE_LITERAL
            | E::SLOT_LITERAL | E::SLOT_ID_LITERAL | E::SIZE_OF => {
                let op = load_literal(self.ns(), expr)?;
                self.op(op);
            }
            E::LONG_LITERAL | E::TIME_LITERAL => {
                let v = self.ns().ast.expr(expr).as_long();
                self.load_long(v);
            }
            E::FLOAT_LITERAL => {
                let v = self.ns().ast.expr(expr).as_float();
                self.load_float(v);
            }
            E::DOUBLE_LITERAL => {
                let v = self.ns().ast.expr(expr).as_double();
                self.load_double(v);
            }
            E::NEGATE => self.unary(expr, SCode::IntNeg, SCode::LongNeg, SCode::FloatNeg, SCode::DoubleNeg)?,
            E::BIT_NOT => self.unary(expr, SCode::IntNot, SCode::LongNot, -1, -1)?,
            E::COND_NOT => self.unary(expr, SCode::EqZero, -1, -1, -1)?,
            E::PRE_INCR | E::PRE_DECR | E::POST_INCR | E::POST_DECR => self.increment(expr)?,
            E::COND_OR => self.or(expr, None)?,
            E::COND_AND => self.and(expr, None)?,
            E::EQ => self.binary(expr, SCode::IntEq, SCode::LongEq, SCode::FloatEq, SCode::DoubleEq, SCode::ObjEq)?,
            E::NOT_EQ => self.binary(expr, SCode::IntNotEq, SCode::LongNotEq, SCode::FloatNotEq, SCode::DoubleNotEq, SCode::ObjNotEq)?,
            E::GT => self.binary(expr, SCode::IntGt, SCode::LongGt, SCode::FloatGt, SCode::DoubleGt, -1)?,
            E::GT_EQ => self.binary(expr, SCode::IntGtEq, SCode::LongGtEq, SCode::FloatGtEq, SCode::DoubleGtEq, -1)?,
            E::LT => self.binary(expr, SCode::IntLt, SCode::LongLt, SCode::FloatLt, SCode::DoubleLt, -1)?,
            E::LT_EQ => self.binary(expr, SCode::IntLtEq, SCode::LongLtEq, SCode::FloatLtEq, SCode::DoubleLtEq, -1)?,
            E::BIT_OR => self.binary(expr, SCode::IntOr, SCode::LongOr, -1, -1, -1)?,
            E::BIT_XOR => self.binary(expr, SCode::IntXor, SCode::LongXor, -1, -1, -1)?,
            E::BIT_AND => self.binary(expr, SCode::IntAnd, SCode::LongAnd, -1, -1, -1)?,
            E::LSHIFT => self.binary(expr, SCode::IntShiftL, SCode::LongShiftL, -1, -1, -1)?,
            E::RSHIFT => self.binary(expr, SCode::IntShiftR, SCode::LongShiftR, -1, -1, -1)?,
            E::MUL => self.binary(expr, SCode::IntMul, SCode::LongMul, SCode::FloatMul, SCode::DoubleMul, -1)?,
            E::DIV => self.binary(expr, SCode::IntDiv, SCode::LongDiv, SCode::FloatDiv, SCode::DoubleDiv, -1)?,
            E::MOD => self.binary(expr, SCode::IntMod, SCode::LongMod, -1, -1, -1)?,
            E::ADD => self.binary(expr, SCode::IntAdd, SCode::LongAdd, SCode::FloatAdd, SCode::DoubleAdd, -1)?,
            E::SUB => self.binary(expr, SCode::IntSub, SCode::LongSub, SCode::FloatSub, SCode::DoubleSub, -1)?,
            E::ASSIGN => self.assign(expr)?,
            E::ASSIGN_BIT_OR => self.assign_op(expr, SCode::IntOr, SCode::LongOr, -1, -1)?,
            E::ASSIGN_BIT_XOR => self.assign_op(expr, SCode::IntXor, SCode::LongXor, -1, -1)?,
            E::ASSIGN_BIT_AND => self.assign_op(expr, SCode::IntAnd, SCode::LongAnd, -1, -1)?,
            E::ASSIGN_LSHIFT => self.assign_op(expr, SCode::IntShiftL, SCode::LongShiftL, -1, -1)?,
            E::ASSIGN_RSHIFT => self.assign_op(expr, SCode::IntShiftR, SCode::LongShiftR, -1, -1)?,
            E::ASSIGN_MUL => self.assign_op(expr, SCode::IntMul, SCode::LongMul, SCode::FloatMul, SCode::DoubleMul)?,
            E::ASSIGN_DIV => self.assign_op(expr, SCode::IntDiv, SCode::LongDiv, SCode::FloatDiv, SCode::DoubleDiv)?,
            E::ASSIGN_MOD => self.assign_op(expr, SCode::IntMod, SCode::LongMod, -1, -1)?,
            E::ASSIGN_ADD => self.assign_op(expr, SCode::IntAdd, SCode::LongAdd, SCode::FloatAdd, SCode::DoubleAdd)?,
            E::ASSIGN_SUB => self.assign_op(expr, SCode::IntSub, SCode::LongSub, SCode::FloatSub, SCode::DoubleSub)?,
            E::ELVIS => self.elvis(expr)?,
            E::PROP_ASSIGN => self.assign(expr)?,
            E::TERNARY => self.ternary(expr)?,
            E::PARAM => {
                let def = self.param_def(expr);
                self.load_param(def);
            }
            E::LOCAL => {
                let def = self.local_def(expr);
                self.load_local(def);
            }
            E::THIS => {
                let i = self.op0(SCode::LoadParam0);
                self.code[i].ty = Some(self.self_);
            }
            E::SUPER => {
                let i = self.op0(SCode::LoadParam0);
                self.code[i].ty = self.ns().t(self.self_).base();
            }
            E::FIELD => self.load_field(expr, false)?,
            E::INDEX => self.load_index(expr, false)?,
            E::CALL => self.call(expr)?,
            E::CAST => self.cast(expr)?,
            E::INIT_ARRAY => self.init_array(expr)?,
            E::INIT_VIRT => self.init_virt(expr),
            E::INIT_COMP => self.init_comp(expr),
            E::STATIC_TYPE => {}
            E::PROP_SET => self.call(expr)?,
            E::NEW => self.new_expr(expr)?,
            E::DELETE => self.delete_expr(expr)?,
            _ => {
                let msg = format!("CodeAsm not done: {} {}", id, self.ns().expr_to_string(expr));
                let loc = self.expr_loc(expr);
                return Err(self.throw_err(&msg, &loc));
            }
        }
        Ok(expr)
    }

    fn param_def(&self, e: ExprId) -> ParamDefId {
        match &self.ns().ast.expr(e).kind {
            ExprKind::Param { def, .. } => *def,
            other => throw("java.lang.ClassCastException", format!("{} cannot be cast to sedonac.ast.Expr$Param", other.class_name())),
        }
    }

    fn local_def(&self, e: ExprId) -> StmtId {
        match &self.ns().ast.expr(e).kind {
            ExprKind::Local { def, .. } => *def,
            other => throw("java.lang.ClassCastException", format!("{} cannot be cast to sedonac.ast.Expr$Local", other.class_name())),
        }
    }

    fn field_of(&self, e: ExprId) -> SlotRef {
        match &self.ns().ast.expr(e).kind {
            ExprKind::Field { field, .. } => *field,
            other => throw("java.lang.ClassCastException", format!("{} cannot be cast to sedonac.ast.Expr$Field", other.class_name())),
        }
    }

    fn call_method(&self, e: ExprId) -> SlotRef {
        match &self.ns().ast.expr(e).kind {
            ExprKind::Call { method, .. } => method.unwrap_or_else(|| npe("call.method")),
            other => throw("java.lang.ClassCastException", format!("{} cannot be cast to sedonac.ast.Expr$Call", other.class_name())),
        }
    }

    fn binary_parts(&self, e: ExprId) -> (ExprId, ExprId) {
        match &self.ns().ast.expr(e).kind {
            ExprKind::Binary { lhs, rhs, .. } => (*lhs, *rhs),
            other => throw("java.lang.ClassCastException", format!("{} cannot be cast to sedonac.ast.Expr$Binary", other.class_name())),
        }
    }

    fn index_parts(&self, e: ExprId) -> (ExprId, ExprId) {
        match &self.ns().ast.expr(e).kind {
            ExprKind::Index { target, index } => (*target, *index),
            other => throw("java.lang.ClassCastException", format!("{} cannot be cast to sedonac.ast.Expr$Index", other.class_name())),
        }
    }

    fn as_array_type(&self, t: TypeRef) -> ArrayTypeId {
        match t {
            TypeRef::Array(a) => a,
            _ => throw("java.lang.ClassCastException", format!("{} cannot be cast to sedonac.namespace.ArrayType", self.ns().t(t))),
        }
    }

    ////////////////////////////////////////////////////////////////
    // Literals
    ////////////////////////////////////////////////////////////////

    fn load_int(&mut self, val: i32) {
        self.op(load_int_op(val));
    }

    fn load_long(&mut self, val: i64) {
        if val == 0 {
            self.op0(SCode::LoadL0);
            return;
        }
        if val == 1 {
            self.op0(SCode::LoadL1);
            return;
        }
        if (-1..=0xffff).contains(&val) {
            self.load_int(val as i32);
            self.op0(SCode::IntToLong);
        } else {
            self.op(load_long_op(val));
        }
    }

    fn load_float(&mut self, val: f32) {
        if val == 0.0 {
            self.op0(SCode::LoadF0);
            return;
        }
        if val == 1.0 {
            self.op0(SCode::LoadF1);
            return;
        }
        let ival = java_round_f32(val);
        if ival as f32 == val && (-1..=0xffff).contains(&ival) {
            self.load_int(ival);
            self.op0(SCode::IntToFloat);
        } else {
            self.op(load_float_op(val));
        }
    }

    fn load_double(&mut self, val: f64) {
        if val == 0.0 {
            self.op0(SCode::LoadD0);
            return;
        }
        if val == 1.0 {
            self.op0(SCode::LoadD1);
            return;
        }
        let ival = java_round_f64(val);
        if ival as f64 == val && (-1..=0xffff).contains(&ival) {
            self.load_int(ival as i32);
            self.op0(SCode::IntToDouble);
        } else {
            self.op(load_double_op(val));
        }
    }

    ////////////////////////////////////////////////////////////////
    // UnaryExpr
    ////////////////////////////////////////////////////////////////

    fn unary(&mut self, expr: ExprId, int_op: i32, long_op: i32, float_op: i32, double_op: i32) -> CResult<()> {
        let operand = match &self.ns().ast.expr(expr).kind {
            ExprKind::Unary { operand, .. } => *operand,
            other => throw("java.lang.ClassCastException", format!("{} cannot be cast to sedonac.ast.Expr$Unary", other.class_name())),
        };
        let ty = self.expr_ty(operand);
        self.expr(operand)?;
        let t = self.ns().t(ty);
        if t.is_integer() || t.is_bool() {
            self.op0(int_op);
            return Ok(());
        } else if t.is_long() {
            if long_op > 0 {
                self.op0(long_op);
                return Ok(());
            }
        } else if t.is_float() {
            if float_op > 0 {
                self.op0(float_op);
                return Ok(());
            }
        } else if t.is_double() && double_op > 0 {
            self.op0(double_op);
            return Ok(());
        }
        let msg = format!("Invalid unary type: {}", self.ns().t(ty));
        let loc = self.expr_loc(expr);
        Err(self.throw_err(&msg, &loc))
    }

    ////////////////////////////////////////////////////////////////
    // BinaryExpr
    ////////////////////////////////////////////////////////////////

    fn binary(&mut self, expr: ExprId, int_op: i32, long_op: i32, float_op: i32, double_op: i32, obj_op: i32) -> CResult<()> {
        let (lhs, rhs) = self.binary_parts(expr);
        let ty = self.expr_ty(lhs);

        // assemble lhs and rhs onto stack
        self.expr(lhs)?;
        self.expr(rhs)?;

        // check for pointer arthmetic
        if self.ns().t(ty).is_array() && self.pointer_arithmetic(expr) {
            return Ok(());
        }

        // check type against opcodes supplied
        let t = self.ns().t(ty);
        if t.is_integer() || t.is_bool() {
            self.op0(int_op);
            return Ok(());
        } else if t.is_long() {
            if long_op > 0 {
                self.op0(long_op);
                return Ok(());
            }
        } else if t.is_float() {
            if float_op > 0 {
                self.op0(float_op);
                return Ok(());
            }
        } else if t.is_double() {
            if double_op > 0 {
                self.op0(double_op);
                return Ok(());
            }
        } else if t.is_ref() && obj_op > 0 {
            self.op0(obj_op);
            return Ok(());
        }

        // something slipped thru the cracks
        let msg = format!("Invalid operation {}", self.ns().expr_to_string(expr));
        let loc = self.expr_loc(expr);
        Err(self.throw_err(&msg, &loc))
    }

    fn pointer_arithmetic(&mut self, expr: ExprId) -> bool {
        // check only add or sub
        // if sub negate offset
        match self.expr_id(expr) {
            E::ADD => {}
            E::SUB => {
                self.op0(SCode::IntNeg);
            }
            _ => return false,
        }

        // add array opcode
        let of = self.ns().t(self.expr_ty(expr)).array_of();
        let t = self.ns().t(of);
        if t.is_ref() {
            if t.is_const() {
                throw("java.lang.IllegalStateException", "Const array ptr arithmetic not supported");
            }
            self.op0(SCode::AddRefArray);
        } else {
            match t.sizeof() {
                1 => self.op0(SCode::Add8BitArray),
                2 => self.op0(SCode::Add16BitArray),
                4 => self.op0(SCode::Add32BitArray),
                8 => self.op0(SCode::Add64BitArray),
                _ => illegal_state(),
            };
        }
        true
    }

    ////////////////////////////////////////////////////////////////
    // CondExpr
    ////////////////////////////////////////////////////////////////

    fn cond(&mut self, expr: ExprId, cond: &mut Cond) -> CResult<()> {
        match self.expr_id(expr) {
            E::COND_OR => self.or(expr, Some(cond)),
            E::COND_AND => self.and(expr, Some(cond)),
            _ => throw("java.lang.IllegalStateException", self.ns().expr_to_string(expr)),
        }
    }

    fn cond_operands(&self, expr: ExprId) -> Vec<ExprId> {
        match &self.ns().ast.expr(expr).kind {
            ExprKind::Cond { operands, .. } => operands.clone(),
            other => throw("java.lang.ClassCastException", format!("{} cannot be cast to sedonac.ast.Expr$Cond", other.class_name())),
        }
    }

    fn or(&mut self, expr: ExprId, cond: Option<&mut Cond>) -> CResult<()> {
        // if cond is null this is a top level expr which means
        // the result is to push true or false onto the stack;
        // otherwise our only job is to do the various jumps if
        // true or fall-thru if true (used with if statement)
        // NOTE: this code could be further optimized because
        //   it doesn't optimize "a && b || c && c"
        let mut local = Cond::default();
        let top_level = cond.is_none();
        let cond = match cond {
            Some(c) => c,
            None => &mut local,
        };

        // perform short circuit logical-or
        let operands = self.cond_operands(expr);
        for (i, operand) in operands.iter().enumerate() {
            self.expr(*operand)?;
            if i < operands.len() - 1 {
                cond.true_jumps.push(self.jump(SCode::JumpNonZero));
            } else {
                cond.false_jumps.push(self.jump(SCode::JumpZero));
            }
        }

        // if top level push true/false onto stack
        if top_level {
            self.cond_end(cond);
        }
        Ok(())
    }

    fn and(&mut self, expr: ExprId, cond: Option<&mut Cond>) -> CResult<()> {
        // if cond is null this is a top level expr which means
        // the result is to push true or false onto the stack;
        // otherwise our only job is to do the various jumps if
        // true or fall-thru if true (used with if statement)
        let mut local = Cond::default();
        let top_level = cond.is_none();
        let cond = match cond {
            Some(c) => c,
            None => &mut local,
        };

        // perform short circuit logical-and
        let operands = self.cond_operands(expr);
        for operand in operands {
            self.expr(operand)?;
            cond.false_jumps.push(self.jump(SCode::JumpZero));
        }

        // if top level push true/false onto stack
        if top_level {
            self.cond_end(cond);
        }
        Ok(())
    }

    fn cond_end(&mut self, cond: &Cond) {
        // true if always fall-thru
        for j in &cond.true_jumps {
            self.backpatch(*j);
        }
        self.op0(SCode::LoadI1);
        let end = self.jump(SCode::Jump);

        // false
        for j in &cond.false_jumps {
            self.backpatch(*j);
        }
        self.op0(SCode::LoadI0);

        self.backpatch(end);
    }

    ////////////////////////////////////////////////////////////////
    // Assign
    ////////////////////////////////////////////////////////////////

    fn assign(&mut self, expr: ExprId) -> CResult<()> {
        let (lhs, _) = self.binary_parts(expr);
        match self.expr_id(lhs) {
            E::PARAM => self.assign_param(expr),
            E::LOCAL => self.assign_local(expr),
            E::FIELD => self.assign_field(expr),
            E::INDEX => self.assign_index(expr),
            _ => {
                let msg = format!(
                    "CodeAsm IllegalState: class {}; {}",
                    self.ns().ast.expr(lhs).kind.class_name(),
                    self.ns().expr_to_string(expr)
                );
                let loc = self.expr_loc(expr);
                Err(self.throw_err(&msg, &loc))
            }
        }
    }

    fn illegal_state_err(&mut self, expr: ExprId) -> CompilerError {
        let msg = format!("CodeAsm IllegalState: {}", self.ns().expr_to_string(expr));
        let loc = self.expr_loc(expr);
        self.throw_err(&msg, &loc)
    }

    /// load the current value of an assignable target; for fields/index `true` dups the
    /// target items on the stack for the store back later
    fn load_target(&mut self, target: ExprId, expr: ExprId) -> CResult<()> {
        match self.expr_id(target) {
            E::PARAM => {
                let d = self.param_def(target);
                self.load_param(d);
            }
            E::LOCAL => {
                let d = self.local_def(target);
                self.load_local(d);
            }
            E::FIELD => self.load_field(target, true)?,
            E::INDEX => self.load_index(target, true)?,
            _ => return Err(self.illegal_state_err(expr)),
        }
        Ok(())
    }

    /// dup the value (wide aware) under the target items, with `dupDownFlags`
    fn dup_value(&mut self, target: ExprId, wide: bool, expr: ExprId) -> CResult<()> {
        let opcode = match self.expr_id(target) {
            E::PARAM | E::LOCAL => {
                if wide {
                    SCode::Dup2
                } else {
                    SCode::Dup
                }
            }
            E::FIELD => {
                if wide {
                    SCode::Dup2Down2
                } else {
                    SCode::DupDown2
                }
            }
            E::INDEX => {
                if wide {
                    SCode::Dup2Down3
                } else {
                    SCode::DupDown3
                }
            }
            _ => return Err(self.illegal_state_err(expr)),
        };
        let i = self.op0(opcode);
        self.code[i].flags = self.dup_down_flags(target);
        Ok(())
    }

    fn store_target(&mut self, target: ExprId, expr: ExprId) -> CResult<()> {
        match self.expr_id(target) {
            E::PARAM => {
                let d = self.param_def(target);
                self.store_param(d);
            }
            E::LOCAL => {
                let d = self.local_def(target);
                self.store_local(d);
            }
            E::FIELD => self.store_field(target)?,
            E::INDEX => {
                let (t, _) = self.index_parts(target);
                let at = self.as_array_type(self.expr_ty(t));
                self.store_index(at);
            }
            _ => return Err(self.illegal_state_err(expr)),
        }
        Ok(())
    }

    fn assign_op(&mut self, expr: ExprId, int_op: i32, long_op: i32, float_op: i32, double_op: i32) -> CResult<()> {
        let (lhs, rhs) = self.binary_parts(expr);
        let ty = self.expr_ty(lhs);
        let wide = self.ns().t(ty).is_wide();
        let leave = self.ns().ast.expr(expr).leave;

        // load current value, note for fields/index we pass true to dup
        // the target items on the stack for the store back later
        self.load_target(lhs, expr)?;

        // push rhs onto stack
        self.expr(rhs)?;

        // perform the operation
        // check for pointer arthmetic
        if self.ns().t(ty).is_array() {
            let loc = self.expr_loc(expr);
            return Err(self.throw_err("Pointer arthimetic not supported yet", &loc));
        }

        // check type against opcodes supplied
        let t = self.ns().t(ty);
        if t.is_integer() || t.is_bool() {
            self.op0(int_op);
        } else if t.is_long() && long_op > 0 {
            self.op0(long_op);
        } else if t.is_float() && float_op > 0 {
            self.op0(float_op);
        } else if t.is_double() && double_op > 0 {
            self.op0(double_op);
        } else {
            return Err(self.illegal_state_err(expr));
        }

        // if leave, then dup value so that we have a
        // copy of the result on the stack
        if leave {
            self.dup_value(lhs, wide, expr)?;
        }

        // store current value
        self.store_target(lhs, expr)
    }

    fn increment(&mut self, expr: ExprId) -> CResult<()> {
        let operand = match &self.ns().ast.expr(expr).kind {
            ExprKind::Unary { operand, .. } => *operand,
            other => throw("java.lang.ClassCastException", format!("{} cannot be cast to sedonac.ast.Expr$Unary", other.class_name())),
        };
        let ty = self.expr_ty(expr);
        let wide = self.ns().t(ty).is_wide();

        // if we are not leaving on the stack,
        // then use prefix because it is faster
        let leave = self.ns().ast.expr(expr).leave;
        if !leave {
            let x = self.c.ns.ast.expr_mut(expr);
            if x.id == E::POST_INCR {
                x.id = E::PRE_INCR;
            }
            if x.id == E::POST_DECR {
                x.id = E::PRE_DECR;
            }
        }

        // is this a postfix leave
        let id = self.expr_id(expr);
        let post = id == E::POST_INCR || id == E::POST_DECR;

        // load current value, note for fields/index we pass true to dup
        // the target items on the stack for the store back later
        self.load_target(operand, expr)?;

        // if we have a postfix leave, then dup current
        // value so that the we have a copy of the old value
        if post {
            self.dup_value(operand, wide, expr)?;
        }

        // increment or decrement
        let t = self.ns().t(ty);
        if id == E::PRE_INCR || id == E::POST_INCR {
            if t.is_integer() {
                self.op0(SCode::IntInc);
            } else if t.is_long() {
                self.op0(SCode::LoadL1);
                self.op0(SCode::LongAdd);
            } else if t.is_float() {
                self.op0(SCode::LoadF1);
                self.op0(SCode::FloatAdd);
            } else if t.is_double() {
                self.op0(SCode::LoadD1);
                self.op0(SCode::DoubleAdd);
            } else {
                let msg = format!("Invalid increment type: {}", t);
                let loc = self.expr_loc(expr);
                return Err(self.throw_err(&msg, &loc));
            }
        } else if t.is_integer() {
            self.op0(SCode::IntDec);
        } else if t.is_long() {
            self.op0(SCode::LoadL1);
            self.op0(SCode::LongSub);
        } else if t.is_float() {
            self.op0(SCode::LoadF1);
            self.op0(SCode::FloatSub);
        } else if t.is_double() {
            self.op0(SCode::LoadD1);
            self.op0(SCode::DoubleSub);
        } else {
            let msg = format!("Invalid decrement type: {}", t);
            let loc = self.expr_loc(expr);
            return Err(self.throw_err(&msg, &loc));
        }

        // if prefix leave, then duplicate this value
        if leave && !post {
            self.dup_value(operand, wide, expr)?;
        }

        // store current value
        self.store_target(operand, expr)
    }

    fn dup_down_flags(&self, expr: ExprId) -> i32 {
        // in Sedona we actually put the static base address
        // on the stack when getting/setting static fields, but
        // on Java we don't, we need to use different instructions
        // for leaving the value on the stack on dupdown
        if self.expr_id(expr) == E::FIELD && self.ns().s(self.field_of(expr)).is_static() {
            return STATIC_FIELD;
        }
        0
    }

    ////////////////////////////////////////////////////////////////
    // Params
    ////////////////////////////////////////////////////////////////

    fn load_param(&mut self, param: ParamDefId) {
        let p = self.ns().ast.param(param);
        let (ty, index) = (p.ty, p.index);
        let i = if self.ns().t(ty).is_wide() {
            self.op_int(SCode::LoadParamWide, index)
        } else {
            match index {
                0 => self.op0(SCode::LoadParam0),
                1 => self.op0(SCode::LoadParam1),
                2 => self.op0(SCode::LoadParam2),
                3 => self.op0(SCode::LoadParam3),
                _ => self.op_int(SCode::LoadParam, index),
            }
        };
        self.code[i].ty = Some(ty);
    }

    fn store_param(&mut self, param: ParamDefId) {
        let p = self.ns().ast.param(param);
        let (ty, index) = (p.ty, p.index);
        let i = if self.ns().t(ty).is_wide() { self.op_int(SCode::StoreParamWide, index) } else { self.op_int(SCode::StoreParam, index) };
        self.code[i].ty = Some(ty);
    }

    fn assign_param(&mut self, assign: ExprId) -> CResult<()> {
        let (lhs, rhs) = self.binary_parts(assign);
        let wide = self.ns().t(self.expr_ty(assign)).is_wide();
        self.expr(rhs)?;
        if self.ns().ast.expr(assign).leave {
            self.op0(if wide { SCode::Dup2 } else { SCode::Dup });
        }
        let d = self.param_def(lhs);
        self.store_param(d);
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // Locals
    ////////////////////////////////////////////////////////////////

    fn load_local(&mut self, stmt: StmtId) {
        let l = self.ns().ast.local_def(stmt);
        let (ty, index) = (l.ty, l.index);
        let i = if self.ns().t(ty).is_wide() {
            self.op_int(SCode::LoadLocalWide, index)
        } else {
            match index {
                0 => self.op0(SCode::LoadLocal0),
                1 => self.op0(SCode::LoadLocal1),
                2 => self.op0(SCode::LoadLocal2),
                3 => self.op0(SCode::LoadLocal3),
                4 => self.op0(SCode::LoadLocal4),
                5 => self.op0(SCode::LoadLocal5),
                6 => self.op0(SCode::LoadLocal6),
                7 => self.op0(SCode::LoadLocal7),
                _ => self.op_int(SCode::LoadLocal, index),
            }
        };
        self.code[i].ty = Some(ty);
    }

    fn store_local(&mut self, stmt: StmtId) {
        let l = self.ns().ast.local_def(stmt);
        let (ty, index) = (l.ty, l.index);
        let i = if self.ns().t(ty).is_wide() {
            self.op_int(SCode::StoreLocalWide, index)
        } else {
            match index {
                0 => self.op0(SCode::StoreLocal0),
                1 => self.op0(SCode::StoreLocal1),
                2 => self.op0(SCode::StoreLocal2),
                3 => self.op0(SCode::StoreLocal3),
                4 => self.op0(SCode::StoreLocal4),
                5 => self.op0(SCode::StoreLocal5),
                6 => self.op0(SCode::StoreLocal6),
                7 => self.op0(SCode::StoreLocal7),
                _ => self.op_int(SCode::StoreLocal, index),
            }
        };
        self.code[i].ty = Some(ty);
    }

    fn assign_local(&mut self, assign: ExprId) -> CResult<()> {
        let (lhs, rhs) = self.binary_parts(assign);
        let wide = self.ns().t(self.expr_ty(assign)).is_wide();
        self.expr(rhs)?;
        if self.ns().ast.expr(assign).leave {
            self.op0(if wide { SCode::Dup2 } else { SCode::Dup });
        }
        let d = self.local_def(lhs);
        self.store_local(d);
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // Field
    ////////////////////////////////////////////////////////////////

    fn name_target(&self, e: ExprId) -> Option<ExprId> {
        self.ns().ast.expr(e).kind.name_expr().and_then(|n| n.target)
    }

    fn load_field(&mut self, expr: ExprId, ready_store_back: bool) -> CResult<()> {
        let field = self.field_of(expr);
        let ty = self.ns().s(field).type_();
        let f = self.ns().s(field);

        if f.is_define() {
            self.op_slot(SCode::LoadDefine, field);
            return Ok(());
        }

        if f.is_const() && f.is_static() {
            if !self.ns().t(ty).is_ref() {
                let loc = self.expr_loc(expr);
                return Err(self.throw_err("static const can only be used with ref fields", &loc));
            }
            self.op_slot(SCode::LoadConstStatic, field);
            return Ok(());
        }

        if f.is_static() {
            self.op0(SCode::LoadDataAddr);
        } else {
            let target = self.name_target(expr).unwrap_or_else(|| npe("expr.target"));
            self.expr(target)?;
        }
        if ready_store_back {
            self.op0(SCode::Dup);
        }

        // if safeNav check for null
        let is_null = self.pre_safe_nav(expr)?;

        // must use U1 version for IR
        let f = self.ns().s(field);
        if self.ns().t(ty).is_ref() {
            if f.is_inline() {
                self.op_slot(SCode::LoadInlineFieldU1, field);
            } else if f.is_const() {
                self.op_slot(SCode::LoadConstFieldU1, field);
            } else {
                self.op_slot(SCode::LoadRefFieldU1, field);
            }
        } else {
            match self.ns().t(ty).sizeof() {
                1 => self.op_slot(SCode::Load8BitFieldU1, field),
                2 => self.op_slot(SCode::Load16BitFieldU1, field),
                4 => self.op_slot(SCode::Load32BitFieldU1, field),
                8 => self.op_slot(SCode::Load64BitFieldU1, field),
                _ => illegal_state(),
            };
        }

        // if safeNav handle null case
        self.post_safe_nav(expr, is_null);
        Ok(())
    }

    fn store_field(&mut self, expr: ExprId) -> CResult<()> {
        let field = self.field_of(expr);
        let ty = self.ns().s(field).type_();
        let f = self.ns().s(field);

        if f.is_define() {
            let loc = self.expr_loc(expr);
            return Err(self.throw_err("Cannot store to a define field", &loc));
        }

        // must use U1 version for IR
        if self.ns().t(ty).is_ref() {
            if f.is_inline() || f.is_const() {
                illegal_state();
            }
            self.op_slot(SCode::StoreRefFieldU1, field);
        } else {
            match self.ns().t(ty).sizeof() {
                1 => self.op_slot(SCode::Store8BitFieldU1, field),
                2 => self.op_slot(SCode::Store16BitFieldU1, field),
                4 => self.op_slot(SCode::Store32BitFieldU1, field),
                8 => self.op_slot(SCode::Store64BitFieldU1, field),
                _ => illegal_state(),
            };
        }
        Ok(())
    }

    fn assign_field(&mut self, assign: ExprId) -> CResult<()> {
        let (lhs, rhs) = self.binary_parts(assign);
        let field = self.field_of(lhs);
        let wide = self.ns().t(self.ns().s(field).type_()).is_wide();

        if self.ns().s(field).is_static() {
            self.op0(SCode::LoadDataAddr);
        } else {
            let target = self.name_target(lhs).unwrap_or_else(|| npe("lhs.target"));
            self.expr(target)?;
        }

        self.expr(rhs)?;
        if self.ns().ast.expr(assign).leave {
            let i = self.op0(if wide { SCode::Dup2Down2 } else { SCode::DupDown2 });
            self.code[i].flags = self.dup_down_flags(lhs);
        }
        self.store_field(lhs)
    }

    ////////////////////////////////////////////////////////////////
    // Index
    ////////////////////////////////////////////////////////////////

    fn load_index(&mut self, expr: ExprId, ready_store_back: bool) -> CResult<()> {
        let (target, index) = self.index_parts(expr);

        // push target, index
        self.expr(target)?;
        self.expr(index)?;

        if ready_store_back {
            self.op0(SCode::Dup2);
        }

        let at = self.as_array_type(self.expr_ty(target));
        self.load_array(at);
        Ok(())
    }

    fn load_array(&mut self, array_type: ArrayTypeId) {
        let a = self.ns().array(array_type);
        let (of, is_const) = (a.of, a.is_const);
        let i = if self.ns().t(of).is_ref() {
            if is_const {
                self.op0(SCode::LoadConstArray)
            } else {
                self.op0(SCode::LoadRefArray)
            }
        } else {
            match self.ns().t(of).sizeof() {
                1 => self.op0(SCode::Load8BitArray),
                2 => self.op0(SCode::Load16BitArray),
                4 => self.op0(SCode::Load32BitArray),
                8 => self.op0(SCode::Load64BitArray),
                _ => illegal_state(),
            }
        };
        self.code[i].ty = Some(of);
    }

    fn store_index(&mut self, array_type: ArrayTypeId) {
        let a = self.ns().array(array_type);
        let (of, is_const) = (a.of, a.is_const);
        let i = if self.ns().t(of).is_ref() {
            if is_const {
                illegal_state();
            }
            self.op0(SCode::StoreRefArray)
        } else {
            match self.ns().t(of).sizeof() {
                1 => self.op0(SCode::Store8BitArray),
                2 => self.op0(SCode::Store16BitArray),
                4 => self.op0(SCode::Store32BitArray),
                8 => self.op0(SCode::Store64BitArray),
                _ => illegal_state(),
            }
        };
        self.code[i].ty = Some(of);
    }

    fn assign_index(&mut self, assign: ExprId) -> CResult<()> {
        let (lhs, rhs) = self.binary_parts(assign);
        let wide = self.ns().t(self.expr_ty(lhs)).is_wide();
        let (target, index) = self.index_parts(lhs);

        // push target, index
        self.expr(target)?;
        self.expr(index)?;

        // assign
        self.expr(rhs)?;
        if self.ns().ast.expr(assign).leave {
            self.op0(if wide { SCode::Dup2Down3 } else { SCode::DupDown3 });
        }
        let at = self.as_array_type(self.expr_ty(target));
        self.store_index(at);
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // Call
    ////////////////////////////////////////////////////////////////

    fn call(&mut self, call: ExprId) -> CResult<()> {
        let m = self.call_method(call);
        let ret = self.ns().s(m).return_type();
        let is_void = self.ns().t(ret).is_void();
        let (target, args) = match &self.ns().ast.expr(call).kind {
            ExprKind::Call { name, args, .. } => (name.target, *args),
            _ => illegal_state(),
        };
        let args = self.ns().ast.expr_list(args).clone();
        let mut interpolation = None;

        if let Some(t) = target {
            self.expr(t)?;
        }

        // if safeNav check for null
        let is_null = self.pre_safe_nav(call)?;

        if args.len() == 1 && self.expr_id(args[0]) == E::INTERPOLATION {
            interpolation = Some(args[0]);
            let first = self.ns().interpolation_first(args[0]);
            self.expr(first)?;
        } else {
            for a in &args {
                self.expr(*a)?;
            }
        }

        // a property set is a normal method call to one of the
        // Component.setx() methods; the difference is that if a
        // leave was performed then we need to duplicate the value
        // argument such that it is left on the stack
        let x = self.ns().ast.expr(call);
        if x.id == E::PROP_SET && x.leave {
            self.c.ns.ast.expr_mut(call).leave = false;
            let wide = self.ns().t(self.expr_ty(call)).is_wide();
            self.op0(if wide { SCode::Dup2Down3 } else { SCode::DupDown3 });
        }

        let ms = self.ns().s(m);
        if ms.is_virtual() || ms.is_override() {
            let target = target.unwrap_or_else(|| npe("call.target"));
            if self.expr_id(target) == E::SUPER {
                self.op_slot(SCode::Call, m); // non-virtual
            } else {
                self.op_slot(SCode::CallVirtual, m);
            }
        } else if ms.is_native() {
            if is_void {
                self.op_slot(SCode::CallNativeVoid, m);
            } else if self.ns().t(ret).is_wide() {
                self.op_slot(SCode::CallNativeWide, m);
            } else {
                self.op_slot(SCode::CallNative, m);
            }
        } else {
            self.op_slot(SCode::Call, m);
        }

        // if interpolation, then we need to use the return
        // OutStream to print the rest of the interpolation parts
        if let Some(interp) = interpolation {
            let (parts, print_methods) = match &self.ns().ast.expr(interp).kind {
                ExprKind::Interpolation { parts, print_methods, .. } => (parts.clone(), print_methods.clone()),
                _ => illegal_state(),
            };
            for (i, part) in parts.iter().enumerate().skip(1) {
                let print_method = print_methods
                    .as_ref()
                    .unwrap_or_else(|| npe("interpolation.printMethods"))
                    .get(i)
                    .copied()
                    .unwrap_or_else(|| throw("java.lang.ArrayIndexOutOfBoundsException", i));
                self.expr(*part)?;
                let print_method = print_method.unwrap_or_else(|| npe("printMethod"));
                self.op_slot(SCode::Call, print_method);
            }
        }

        // if safeNav handle null case
        self.post_safe_nav(call, is_null);

        // pop return if not used
        if !self.ns().ast.expr(call).leave && !is_void {
            self.op0(if self.ns().t(ret).is_wide() { SCode::Pop2 } else { SCode::Pop });
        }
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // Elvis
    ////////////////////////////////////////////////////////////////

    fn elvis(&mut self, expr: ExprId) -> CResult<()> {
        let (lhs, rhs) = self.binary_parts(expr);
        self.expr(lhs)?;
        self.op0(SCode::Dup);
        self.op0(SCode::LoadNull);
        self.op0(SCode::ObjEq);
        let is_null_jump = self.jump(SCode::JumpNonZero);
        let end_jump = self.jump(SCode::Jump);
        self.backpatch(is_null_jump);
        self.op0(SCode::Pop);
        self.expr(rhs)?;
        self.backpatch(end_jump);
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // Ternary
    ////////////////////////////////////////////////////////////////

    fn ternary(&mut self, expr: ExprId) -> CResult<()> {
        let (cond, t, f) = match &self.ns().ast.expr(expr).kind {
            ExprKind::Ternary { cond, true_expr, false_expr } => (*cond, *true_expr, *false_expr),
            _ => illegal_state(),
        };
        self.expr(cond)?;
        let false_jump = self.jump(SCode::JumpZero);
        self.expr(t)?;
        let end_jump = self.jump(SCode::Jump);
        self.backpatch(false_jump);
        self.expr(f)?;
        self.backpatch(end_jump);
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // Cast
    ////////////////////////////////////////////////////////////////

    fn cast(&mut self, cast: ExprId) -> CResult<()> {
        let target = match &self.ns().ast.expr(cast).kind {
            ExprKind::Cast { target } => *target,
            _ => illegal_state(),
        };
        self.expr(target)?;
        let from = self.expr_ty(target);
        let to = self.expr_ty(cast);
        let loc = self.expr_loc(cast);
        let opcode = self.cast_opcode(from, to, &loc)?;
        if opcode != 0 {
            self.op_type(opcode, to);
        }
        Ok(())
    }

    fn cast_opcode(&mut self, from: TypeRef, to: TypeRef, loc: &Location) -> CResult<i32> {
        let (f, t) = (self.ns().t(from), self.ns().t(to));
        if f.is_integer() {
            if t.is_integer() {
                return Ok(0);
            }
            if t.is_long() {
                return Ok(SCode::IntToLong);
            }
            if t.is_float() {
                return Ok(SCode::IntToFloat);
            }
            if t.is_double() {
                return Ok(SCode::IntToDouble);
            }
            if t.is_ref() {
                return Ok(0);
            }
        }

        if f.is_long() {
            if t.is_integer() {
                return Ok(SCode::LongToInt);
            }
            if t.is_long() {
                return Ok(0);
            }
            if t.is_float() {
                return Ok(SCode::LongToFloat);
            }
            if t.is_double() {
                return Ok(SCode::LongToDouble);
            }
        }

        if f.is_float() {
            if t.is_integer() {
                return Ok(SCode::FloatToInt);
            }
            if t.is_long() {
                return Ok(SCode::FloatToLong);
            }
            if t.is_float() {
                return Ok(0);
            }
            if t.is_double() {
                return Ok(SCode::FloatToDouble);
            }
        }

        if f.is_double() {
            if t.is_integer() {
                return Ok(SCode::DoubleToInt);
            }
            if t.is_long() {
                return Ok(SCode::DoubleToLong);
            }
            if t.is_float() {
                return Ok(SCode::DoubleToFloat);
            }
            if t.is_double() {
                return Ok(0);
            }
        }

        if f.is_ref() && t.is_ref() {
            return Ok(SCode::Cast);
        }

        let msg = format!("Cast {} -> {}", f, t);
        Err(self.throw_err(&msg, loc))
    }

    ////////////////////////////////////////////////////////////////
    // Safe Nav
    ////////////////////////////////////////////////////////////////

    fn safe_nav(&self, e: ExprId) -> bool {
        match self.ns().ast.expr(e).kind.name_expr() {
            Some(n) => n.safe_nav,
            None => throw("java.lang.ClassCastException", "cannot be cast to sedonac.ast.Expr$Name"),
        }
    }

    fn pre_safe_nav(&mut self, expr: ExprId) -> CResult<Option<usize>> {
        if !self.safe_nav(expr) {
            return Ok(None);
        }
        if self.name_target(expr).is_none() {
            let loc = self.expr_loc(expr);
            return Err(self.throw_err("Internal safeNav error", &loc));
        }
        self.op0(SCode::Dup);
        self.op0(SCode::LoadNull);
        self.op0(SCode::ObjEq);
        Ok(Some(self.jump(SCode::JumpNonZero)))
    }

    fn post_safe_nav(&mut self, expr: ExprId, is_null: Option<usize>) {
        if !self.safe_nav(expr) {
            return;
        }
        let is_null = is_null.unwrap_or_else(|| npe("isNull"));

        let ty = self.expr_ty(expr);
        let is_call = matches!(self.ns().ast.expr(expr).kind, ExprKind::Call { .. });
        if is_call && self.ns().t(ty).is_void() {
            let end = self.jump(SCode::Jump);
            self.backpatch(is_null);
            self.op0(SCode::Pop);
            self.backpatch(end);
        } else if self.ns().t(ty).is_primitive() {
            let end = self.jump(SCode::Jump);
            self.backpatch(is_null);
            self.op0(SCode::Pop);
            let zero = self.safe_nav_load_zero(ty);
            self.op0(zero);
            self.backpatch(end);
        } else {
            self.backpatch(is_null);
        }
    }

    fn safe_nav_load_zero(&self, t: TypeRef) -> i32 {
        let t = self.ns().t(t);
        if t.is_float() {
            return SCode::LoadF0;
        }
        if t.is_long() {
            return SCode::LoadL0;
        }
        if t.is_double() {
            return SCode::LoadD0;
        }
        SCode::LoadI0
    }

    ////////////////////////////////////////////////////////////////
    // Heap Management
    ////////////////////////////////////////////////////////////////

    fn sys_slot(&self, name: &str) -> SlotRef {
        let sys = self.ns().sys_type;
        self.ns().t(sys).slot(name).unwrap_or_else(|| npe(name))
    }

    fn new_expr(&mut self, expr: ExprId) -> CResult<()> {
        let ignore = IGNORE_JAVA;
        let (of, array_length) = match &self.ns().ast.expr(expr).kind {
            ExprKind::New { of, array_length } => (*of, *array_length),
            _ => illegal_state(),
        };
        let ty = self.ns().ast.expr(expr).ty;
        match array_length {
            None => {
                let i = self.op_type(SCode::SizeOf, of);
                self.code[i].flags = ignore;
                let malloc = self.sys_slot("malloc");
                let i = self.op_slot(SCode::CallNative, malloc);
                self.code[i].ty = ty;

                // call constructor for newly allocated object
                self.op0(SCode::Dup);
                let init = self.ns().t(of).slot(crate::namespace::slot::INSTANCE_INIT).unwrap_or_else(|| npe("_iInit"));
                self.op_slot(SCode::Call, init);
            }
            Some(len) => {
                if self.ns().t(of).is_ref() {
                    let s = self.sys_slot("sizeofRef");
                    let i = self.op_slot(SCode::LoadDefine, s);
                    self.code[i].flags = ignore;
                } else {
                    let i = self.op_type(SCode::SizeOf, of);
                    self.code[i].flags = ignore;
                }
                self.expr(len)?;
                let i = self.op0(SCode::IntMul);
                self.code[i].flags = ignore;
                let malloc = self.sys_slot("malloc");
                let i = self.op_slot(SCode::CallNative, malloc);
                self.code[i].ty = ty;
            }
        }
        Ok(())
    }

    fn delete_expr(&mut self, expr: ExprId) -> CResult<()> {
        let target = match &self.ns().ast.expr(expr).kind {
            ExprKind::Delete { target } => *target,
            _ => illegal_state(),
        };
        self.expr(target)?;
        let free = self.sys_slot("free");
        self.op_slot(SCode::CallNativeVoid, free);
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // Initializers
    ////////////////////////////////////////////////////////////////

    fn init_array(&mut self, expr: ExprId) -> CResult<()> {
        let (field, length) = match &self.ns().ast.expr(expr).kind {
            ExprKind::InitArray { field, length } => (*field, *length),
            _ => illegal_state(),
        };
        let field = field.unwrap_or_else(|| npe("expr.field"));
        let of = self.ns().t(self.expr_ty(field)).array_of();
        self.expr(field)?;
        self.expr(length.unwrap_or_else(|| npe("expr.length")))?;
        let q = self.ns().t(of).qname();
        self.op_str(SCode::SizeOf, q);
        self.op0(SCode::InitArray);
        Ok(())
    }

    fn init_virt(&mut self, expr: ExprId) {
        let i = self.op0(SCode::LoadParam0);
        self.code[i].ty = Some(self.self_);
        let q = self.ns().t(self.expr_ty(expr)).qname();
        self.op_str(SCode::InitVirt, q);
    }

    fn init_comp(&mut self, expr: ExprId) {
        let i = self.op0(SCode::LoadParam0);
        self.code[i].ty = Some(self.self_);
        let q = self.ns().t(self.expr_ty(expr)).qname();
        self.op_str(SCode::InitComp, q);
    }

    ////////////////////////////////////////////////////////////////
    // Logging
    ////////////////////////////////////////////////////////////////

    /// Assemble a logging statement such as log.error().
    /// We wrap a logging call with both a ifdefine (to compile
    /// out) and a jump around (to avoid running thru code
    /// on a disabled log level).
    fn log_stmt(&mut self, call: ExprId) -> CResult<()> {
        // don't even allow calling a logging method
        // on anything other than the define field itself;
        // otherwise we don't know how to check if the
        // log is enabled or disabled
        let target = self.name_target(call).unwrap_or_else(|| npe("call.target"));
        if self.expr_id(target) != E::FIELD || !self.ns().s(self.field_of(target)).is_define() {
            let loc = self.expr_loc(call);
            self.c.err_loc("Logging must be called on a define field", Some(loc));
            return Ok(());
        }
        let define = self.field_of(target);

        // this is the method we call to check
        // if the level is enable or disabled
        let m = self.call_method(call);
        let sig = format!("sys::Log.is{}", text_util::capitalize(self.ns().s(m).name()));
        let is_level = self.ns().resolve_method(&sig, false)?.unwrap_or_else(|| npe("isLevel"));

        // sys::OutStream.nl()  method
        let nl = self.ns().resolve_method("sys::OutStream.nl", false)?.unwrap_or_else(|| npe("nl"));

        self.op_slot(SCode::LoadDefine, define); // load define
        self.op_slot(SCode::Call, is_level); // check if level enabled
        let skip_jump = self.jump(SCode::JumpZero); // jump over if disabled
        self.c.ns.ast.expr_mut(call).leave = true; // force OutStream to be left on stack
        self.call(call)?; // make normal call
        self.op_slot(SCode::Call, nl); // force newline
        self.op0(SCode::Pop); // now pop OutStream from stack
        self.backpatch(skip_jump); // skip jumps to here
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // Code Buffer
    ////////////////////////////////////////////////////////////////

    /// Append a opcode with no arguments.
    fn op0(&mut self, opcode: i32) -> usize {
        self.op(IrOp::new(opcode))
    }

    /// Append a opcode with integer arg
    fn op_int(&mut self, opcode: i32, arg: i32) -> usize {
        self.op(IrOp::with_int(opcode, arg))
    }

    /// Append a opcode with arg
    fn op_str(&mut self, opcode: i32, arg: String) -> usize {
        self.op(IrOp::with_arg(opcode, arg))
    }

    /// Append a opcode with type arg
    fn op_type(&mut self, opcode: i32, arg: TypeRef) -> usize {
        let op = IrOp::with_type(self.ns(), opcode, arg);
        self.op(op)
    }

    /// Append a opcode with slot arg
    fn op_slot(&mut self, opcode: i32, arg: SlotRef) -> usize {
        let op = IrOp::with_slot(self.ns(), opcode, arg);
        self.op(op)
    }

    /// Append a opcode
    fn op(&mut self, mut op: IrOp) -> usize {
        let i = self.code.len();
        op.index = i as i32;
        op.loc = self.loc.clone();
        self.code.push(op);
        i
    }

    ////////////////////////////////////////////////////////////////
    // Jumping
    ////////////////////////////////////////////////////////////////

    /// Get operation at the specified position.
    pub fn at(&self, pos: usize) -> &IrOp {
        &self.code[pos]
    }

    /// Get index of next instruction.
    fn mark(&self) -> usize {
        self.code.len()
    }

    /// Add jump instruction with operation index.
    /// Return op to backpatch.
    fn jump(&mut self, opcode: i32) -> usize {
        self.jump_to(opcode, 0)
    }

    fn jump_to(&mut self, opcode: i32, mark: usize) -> usize {
        self.op_str(opcode, mark.to_string())
    }

    /// Backpatch a jump offset.
    fn backpatch(&mut self, op: usize) {
        let m = self.mark();
        self.backpatch_to(op, m);
    }

    fn backpatch_to(&mut self, op: usize, mark: usize) {
        self.code[op].arg = Some(mark.to_string());
    }

    /// Finish the code and jumps.
    fn finish(&mut self) {
        // backpatch any gotos
        for stmt in self.gotos.clone() {
            let (op, dest) = match &self.ns().ast.stmt(stmt).kind {
                StmtKind::Goto { op, dest_stmt, .. } => (*op, *dest_stmt),
                _ => illegal_state(),
            };
            let dest = dest.unwrap_or_else(|| npe("stmt.destStmt"));
            let mark = self.ns().ast.stmt(dest).mark;
            let op = op.unwrap_or_else(|| npe("stmt.op"));
            self.code[op].arg = Some(mark.to_string());
        }
    }
}

////////////////////////////////////////////////////////////////
// Literals (static)
////////////////////////////////////////////////////////////////

/// `CodeAsm.loadLiteral(expr)`
pub fn load_literal(ns: &Namespace, expr: ExprId) -> CResult<IrOp> {
    let x = ns.ast.expr(expr);
    Ok(match x.id {
        E::TRUE_LITERAL => load_int_op(1),
        E::FALSE_LITERAL => load_int_op(0),
        E::INT_LITERAL => load_int_op(x.as_int()),
        E::LONG_LITERAL => load_long_op(x.as_long()),
        E::FLOAT_LITERAL => load_float_op(x.as_float()),
        E::DOUBLE_LITERAL => load_double_op(x.as_double()),
        E::TIME_LITERAL => load_long_op(x.as_long()),
        E::STR_LITERAL => IrOp::with_arg(SCode::LoadStr, ns.expr_to_code_string(expr)?),
        E::BUF_LITERAL => IrOp::with_arg(SCode::LoadBuf, ns.expr_to_code_string(expr)?),
        E::NULL_LITERAL => load_null(ns, expr)?,
        E::TYPE_LITERAL => IrOp::with_type(ns, SCode::LoadType, x.as_type()),
        E::SLOT_LITERAL => IrOp::with_slot(ns, SCode::LoadSlot, x.as_slot()),
        E::SLOT_ID_LITERAL => IrOp::with_arg(SCode::LoadSlotId, ns.expr_to_code_string(expr)?),
        E::SIZE_OF => IrOp::with_arg(SCode::SizeOf, ns.expr_to_code_string(expr)?),
        _ => throw("java.lang.IllegalStateException", ns.expr_to_string(expr)),
    })
}

/// `CodeAsm.loadNull(expr)`
pub fn load_null(ns: &Namespace, expr: ExprId) -> CResult<IrOp> {
    let x = ns.ast.expr(expr);
    let ty = x.ty.unwrap_or_else(|| npe("expr.type"));
    let t = ns.t(ty);
    if t.is_ref() {
        return Ok(IrOp::new(SCode::LoadNull));
    }
    if t.is_bool() {
        return Ok(IrOp::new(SCode::LoadNullBool));
    }
    if t.is_float() {
        return Ok(IrOp::new(SCode::LoadNullFloat));
    }
    if t.is_double() {
        return Ok(IrOp::new(SCode::LoadNullDouble));
    }
    Err(Exception::illegal_state(format!("Invalid type for null: {} [{}]", t, x.loc)).into())
}

/// `CodeAsm.loadIntOp(val)`
pub fn load_int_op(val: i32) -> IrOp {
    match val {
        -1 => return IrOp::new(SCode::LoadIM1),
        0 => return IrOp::new(SCode::LoadI0),
        1 => return IrOp::new(SCode::LoadI1),
        2 => return IrOp::new(SCode::LoadI2),
        3 => return IrOp::new(SCode::LoadI3),
        4 => return IrOp::new(SCode::LoadI4),
        5 => return IrOp::new(SCode::LoadI5),
        _ => {}
    }

    if (0..=0xff).contains(&val) {
        IrOp::with_int(SCode::LoadIntU1, val)
    } else if (0..=0xffff).contains(&val) {
        IrOp::with_int(SCode::LoadIntU2, val)
    } else {
        IrOp::with_int(SCode::LoadInt, val)
    }
}

/// `CodeAsm.loadLongOp(val)`
pub fn load_long_op(val: i64) -> IrOp {
    if val == 0 {
        return IrOp::new(SCode::LoadL0);
    }
    if val == 1 {
        return IrOp::new(SCode::LoadL1);
    }
    IrOp::with_arg(SCode::LoadLong, format!("{}L", val))
}

/// `CodeAsm.loadFloatOp(f)`
pub fn load_float_op(f: f32) -> IrOp {
    if f == 0.0 {
        return IrOp::new(SCode::LoadF0);
    }
    if f == 1.0 {
        return IrOp::new(SCode::LoadF1);
    }
    IrOp::with_arg(SCode::LoadFloat, format!("{}F", sedona::env::float_format(f)))
}

/// `CodeAsm.loadDoubleOp(d)`
pub fn load_double_op(d: f64) -> IrOp {
    if d == 0.0 {
        return IrOp::new(SCode::LoadD0);
    }
    if d == 1.0 {
        return IrOp::new(SCode::LoadD1);
    }
    IrOp::with_arg(SCode::LoadDouble, format!("{}D", sedona::env::double_format(d)))
}

/// `Math.round(float)` (the JDK's bit-level algorithm: round half up, saturating, NaN
/// is 0).
pub fn java_round_f32(a: f32) -> i32 {
    let int_bits = a.to_bits() as i32;
    let biased_exp = (int_bits & 0x7F80_0000) >> 23;
    let shift = (24 - 2 + 127) - biased_exp;
    if (shift & -32) == 0 {
        let mut r = (int_bits & 0x007F_FFFF) | (0x007F_FFFF + 1);
        if int_bits < 0 {
            r = -r;
        }
        ((r >> shift) + 1) >> 1
    } else {
        a as i32
    }
}

/// `Math.round(double)` (the JDK's bit-level algorithm).
pub fn java_round_f64(a: f64) -> i64 {
    let long_bits = a.to_bits() as i64;
    let biased_exp = (long_bits & 0x7FF0_0000_0000_0000) >> 52;
    let shift = (53 - 2 + 1023) - biased_exp;
    if (shift & -64) == 0 {
        let mut r = (long_bits & 0x000F_FFFF_FFFF_FFFF) | (0x000F_FFFF_FFFF_FFFF + 1);
        if long_bits < 0 {
            r = -r;
        }
        ((r >> shift) + 1) >> 1
    } else {
        a as i64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn math_round() {
        assert_eq!(java_round_f32(0.49999997), 0);
        assert_eq!(java_round_f32(0.5), 1);
        assert_eq!(java_round_f32(-0.5), 0);
        assert_eq!(java_round_f32(-1.5), -1);
        assert_eq!(java_round_f32(2.5), 3);
        assert_eq!(java_round_f32(f32::NAN), 0);
        assert_eq!(java_round_f32(1e20), i32::MAX);
        assert_eq!(java_round_f32(-1e20), i32::MIN);
        assert_eq!(java_round_f64(0.49999999999999994), 0);
        assert_eq!(java_round_f64(-2.5), -2);
        assert_eq!(java_round_f64(1e300), i64::MAX);
        assert_eq!(java_round_f64(f64::NAN), 0);
    }

    #[test]
    fn int_ops() {
        assert_eq!(load_int_op(-1).opcode, SCode::LoadIM1);
        assert_eq!(load_int_op(255).opcode, SCode::LoadIntU1);
        assert_eq!(load_int_op(256).opcode, SCode::LoadIntU2);
        assert_eq!(load_int_op(-2).opcode, SCode::LoadInt);
        assert_eq!(load_long_op(5).arg.as_deref(), Some("5L"));
    }
}
