//
// Copyright (c) 2008 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   20 May 08  Brian Frank  Creation
//

//! Port of `sedonac.steps.OptimizeIr`.

use crate::compiler::Compiler;
use crate::compiler_exception::CResult;
use crate::compiler_step::{CompilerStep, StepState};
use crate::ir::{IrOp, IrSlotId};
use crate::namespace::{illegal_state, throw, Namespace};
use crate::scode::scode as SCode;
use sedona::util::{java, text_util};

/// OptimizeIr performs peephole optimization on the IR instructions.
pub struct OptimizeIr<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
}

impl<'a> OptimizeIr<'a> {
    pub fn new(c: &'a mut Compiler) -> OptimizeIr<'a> {
        OptimizeIr { c, step: StepState::default() }
    }
}

impl CompilerStep for OptimizeIr<'_> {
    fn run(&mut self) -> CResult<()> {
        if !self.c.optimize {
            return Ok(());
        }
        self.c.log.debug("  OptimizeIr");
        let kit = self.c.ir.unwrap_or_else(|| throw("java.lang.NullPointerException", "compiler.ir"));
        let types = self.c.ns.ir.kit(kit).types.clone();
        for t in types {
            let declared = self.c.ns.ir.type_(t).declared.clone();
            for s in declared {
                if self.c.ns.ir.slot(s).is_method() {
                    self.optimize(s);
                }
            }
        }
        Ok(())
    }
}

/// What `peephole` returns: `b` itself (the op object moves) or a new op.
enum Join {
    B,
    New(IrOp),
}

/// Where position `p` of the joined array `n` comes from.
enum Src {
    Old(usize),
    X,
}

impl OptimizeIr<'_> {
    ////////////////////////////////////////////////////////////////
    // Optimize
    ////////////////////////////////////////////////////////////////

    /// Recursively optimize the method until we don't
    /// have any optimizations left.
    fn optimize(&mut self, m: IrSlotId) {
        let mut code = match self.c.ns.ir.method_mut(m).code.take() {
            None => return,
            Some(c) => c,
        };
        if code.len() >= 2 {
            // noPeephole.clear()
            for op in code.iter_mut() {
                op.no_peephole = false;
            }
            while do_optimize(&self.c.ns, &mut code) {}
            // the set lives only in OptimizeIr; leave no mark on the IR kept in memory
            for op in code.iter_mut() {
                op.no_peephole = false;
            }
        }
        self.c.ns.ir.method_mut(m).code = Some(code);
    }

}

/// Attempt to find a peephole optimization.
fn do_optimize(ns: &Namespace, code: &mut Vec<IrOp>) -> bool {
    let mut i = 0;
    while i + 1 < code.len() {
        if code[i].index != i as i32 {
            illegal_state();
        }

        if let Some(replace) = optimize_op(ns, &code[i]) {
            replace_op(code, i, replace);
            return true;
        }

        if let Some(join) = peephole(ns, &code[i], &code[i + 1]) {
            join_ops(code, i, join);
            return true;
        }
        i += 1;
    }
    false
}

/// Replace m.code[at] with x
fn replace_op(code: &mut [IrOp], at: usize, mut x: IrOp) {
    x.index = at as i32;
    code[at] = x;
}

fn parse_label(s: &Option<String>) -> i32 {
    let s = s.as_deref().unwrap_or_else(|| throw("java.lang.NumberFormatException", "null"));
    java::parse_int(s).unwrap_or_else(|e| crate::ast::expr::rethrow(e))
}

/// Merge m.code[at] and m.code[at+1] with x.
///
/// The original builds a new array `n` that shares op objects with the old one `o` and
/// mutates them through `n`; on the revert path it walks `o`.  Here the ops stay in
/// `code` (= `o`) while the labels are rewritten, `n[p]` is mapped to its `o` index (or
/// to the new op `x`), and `code` is only reshaped once the rewrite went through.
fn join_ops(code: &mut Vec<IrOp>, at: usize, x: Join) {
    // build new instruction array
    let is_cast = code[at].opcode == SCode::Cast;
    let n_len = code.len() - 1;
    let (mut x_op, x_src) = match x {
        Join::B => (None, Src::Old(at + 1)),
        Join::New(op) => (Some(op), Src::X),
    };
    let src = |p: usize| -> Src {
        if p < at {
            Src::Old(p)
        } else if p == at {
            match x_src {
                Src::Old(i) => Src::Old(i),
                Src::X => Src::X,
            }
        } else {
            Src::Old(p + 1)
        }
    };
    let at_i = at as i32;

    // update any jump labels
    for i in 0..n_len {
        let op: &mut IrOp = match src(i) {
            Src::Old(j) => &mut code[j],
            Src::X => x_op.as_mut().unwrap_or_else(|| illegal_state()),
        };
        op.index = i as i32;

        if op.is_jump() {
            let label = parse_label(&op.arg);
            if label == at_i + 1 {
                // this originally always threw an ISE, and I'm not sure what the
                // thinking was there.  This case can legitimately happen when
                // optimizing a Cast opcode, so we will explicitly check that case.
                if !is_cast {
                    // Instead of failing with ISE, let's revert back to state of
                    // opcodes when we entered this method and mark the offending
                    // opcode to be excluded from peephole optimization.
                    for (z, revert) in code.iter_mut().enumerate() {
                        revert.index = z as i32;
                        if revert.is_jump() {
                            let label = parse_label(&revert.arg);
                            if label >= at_i {
                                revert.arg = Some((label + 1).to_string());
                            }
                        }
                    }
                    code[at].no_peephole = true;
                    return;
                }
                op.arg = Some((label - 1).to_string());
            }
            if label > at_i {
                op.arg = Some((label - 1).to_string());
            }
        }

        if op.opcode == SCode::Switch {
            let arg = op.arg.clone().unwrap_or_else(|| throw("java.lang.NullPointerException", "op.arg"));
            let mut s = String::new();
            for (j, tok) in text_util::split(&arg, ',').iter().enumerate() {
                let mut label = java::parse_int(tok).unwrap_or_else(|e| crate::ast::expr::rethrow(e));
                if label == at_i + 1 {
                    let xs = match &x_op {
                        Some(x) => x.to_string(),
                        None => code[at + 1].to_string(),
                    };
                    throw("java.lang.IllegalStateException", xs);
                }
                if label > at_i {
                    label -= 1;
                }
                if j > 0 {
                    s.push(',');
                }
                s.push_str(&label.to_string());
            }
            let op: &mut IrOp = match src(i) {
                Src::Old(j) => &mut code[j],
                Src::X => x_op.as_mut().unwrap_or_else(|| illegal_state()),
            };
            op.arg = Some(s);
        }
    }

    // m.code = n
    match x_op {
        Some(x) => {
            code[at] = x;
            code.remove(at + 1);
        }
        None => {
            code.remove(at);
        }
    }
}

////////////////////////////////////////////////////////////////
// Single Opcode Optimization
////////////////////////////////////////////////////////////////

/// Can we replace the single opcode with a more efficient one?
/// Return null if no optimization.
fn optimize_op(ns: &Namespace, op: &IrOp) -> Option<IrOp> {
    // optimize method call:
    //   - Str.get into byte[] load instruction
    //   - Str.set into byte[] store instruction
    if op.opcode == SCode::Call {
        let slot = op.arg_to_slot().unwrap_or_else(|| throw("java.lang.NullPointerException", "op.argToSlot()"));
        let qname = ns.s(slot).qname();
        if qname == "sys::Str.get" {
            return Some(IrOp::new(SCode::Load8BitArray));
        }
        if qname == "sys::Str.set" {
            return Some(IrOp::new(SCode::Store8BitArray));
        }
    }
    None
}

////////////////////////////////////////////////////////////////
// Peephole
////////////////////////////////////////////////////////////////

/// `new IrOp(opcode, b.arg)`
fn with(opcode: i32, b: &IrOp) -> Option<Join> {
    Some(Join::New(IrOp { opcode, arg: b.arg.clone(), ..IrOp::default() }))
}

fn new_op(opcode: i32) -> Option<Join> {
    Some(Join::New(IrOp::new(opcode)))
}

/// Peephole optimize attempts to replace to consecutive
/// opcodes with a single opcode.  Return null if no
/// optimization.
fn peephole(ns: &Namespace, a: &IrOp, b: &IrOp) -> Option<Join> {
    if a.no_peephole {
        return None;
    }

    // cast is never used in the SVM (only used for JVM bytecode)
    if a.opcode == SCode::Cast {
        return Some(Join::B);
    }

    // LoadInlineFieldU1 where we can guarantee field
    // is at zero offset is an unnecessary operation since
    // the base address and field address is the same
    if a.opcode == SCode::LoadInlineFieldU1 && is_field_at_zero(ns, a.arg.as_deref()) {
        return Some(Join::B);
    }

    // LoadDataAddr  b
    if a.opcode == SCode::LoadDataAddr && b.opcode == SCode::LoadInlineFieldU1 {
        return with(SCode::LoadDataInlineFieldU1, b);
    }

    // LoadParam0  b
    if a.opcode == SCode::LoadParam0 {
        if b.opcode == SCode::LoadInlineFieldU1 {
            return with(SCode::LoadParam0InlineFieldU1, b);
        }
        if b.opcode == SCode::Call {
            return with(SCode::LoadParam0Call, b);
        }
    }

    // a JumpNonZero
    if b.opcode == SCode::JumpNonZero {
        match a.opcode {
            SCode::IntEq => return with(SCode::JumpIntEq, b),
            SCode::IntNotEq => return with(SCode::JumpIntNotEq, b),
            SCode::IntLt => return with(SCode::JumpIntLt, b),
            SCode::IntLtEq => return with(SCode::JumpIntLtEq, b),
            SCode::IntGt => return with(SCode::JumpIntGt, b),
            SCode::IntGtEq => return with(SCode::JumpIntGtEq, b),
            SCode::EqZero => return with(SCode::JumpZero, b),
            SCode::NotEqZero => return with(SCode::JumpNonZero, b),
            _ => {}
        }
    }

    // a JumpZero
    if b.opcode == SCode::JumpZero {
        match a.opcode {
            SCode::IntEq => return with(SCode::JumpIntNotEq, b),
            SCode::IntNotEq => return with(SCode::JumpIntEq, b),
            SCode::IntLt => return with(SCode::JumpIntGtEq, b),
            SCode::IntLtEq => return with(SCode::JumpIntGt, b),
            SCode::IntGt => return with(SCode::JumpIntLtEq, b),
            SCode::IntGtEq => return with(SCode::JumpIntLt, b),
            SCode::EqZero => return with(SCode::JumpNonZero, b),
            SCode::NotEqZero => return with(SCode::JumpZero, b),
            _ => {}
        }
    }

    // LoadI0 b
    if a.opcode == SCode::LoadI0 {
        if b.opcode == SCode::JumpIntEq {
            return with(SCode::JumpZero, b);
        }
        if b.opcode == SCode::JumpIntNotEq {
            return with(SCode::JumpNonZero, b);
        }

        if b.opcode == SCode::IntEq {
            return new_op(SCode::EqZero);
        }
        if b.opcode == SCode::IntNotEq {
            return new_op(SCode::NotEqZero);
        }
    }

    // LoadNull b (this probably isn't correct for a 64-bit VM,
    // but should work fine on a 32-bit VM where null is zero)
    if a.opcode == SCode::LoadNull {
        if b.opcode == SCode::ObjEq {
            return new_op(SCode::EqZero);
        }
        if b.opcode == SCode::ObjNotEq {
            return new_op(SCode::NotEqZero);
        }
    }

    None
}

/// Can we guarantee the field is at the zero offset.
/// To be conservative since we don't know how ImageGen
/// will layout the fields, we assume this is only valid
/// if the field's parent only has one field (but this fits
/// common cases like Str).
fn is_field_at_zero(ns: &Namespace, qname: Option<&str>) -> bool {
    let qname = qname.unwrap_or_else(|| throw("java.lang.NullPointerException", "qname"));
    let f = ns
        .resolve_slot(qname, false)
        .unwrap_or_else(|e| crate::ast::expr::rethrow(e))
        .unwrap_or_else(|| throw("java.lang.NullPointerException", "f"));
    if !ns.s(f).is_field() {
        throw("java.lang.ClassCastException", format!("{} cannot be cast to sedonac.namespace.Field", qname));
    }
    let parent = ns.s(f).parent();

    let mut num_fields = 0;
    for s in ns.t(parent).slots() {
        if ns.s(s).is_field() && !ns.s(s).is_static() {
            num_fields += 1;
        }
    }

    let base = ns.t(parent).base().unwrap_or_else(|| throw("java.lang.NullPointerException", "parent.base()"));
    num_fields == 1 && ns.t(base).is_obj()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn op(opcode: i32, arg: Option<&str>, index: usize) -> IrOp {
        IrOp { opcode, arg: arg.map(str::to_string), index: index as i32, ..IrOp::default() }
    }

    fn run(code: &mut Vec<IrOp>) {
        let ns = Namespace::new();
        while do_optimize(&ns, code) {}
    }

    fn show(code: &[IrOp]) -> Vec<String> {
        code.iter().map(|o| format!("{} {}{}", o.index, o, if o.no_peephole { " !" } else { "" })).collect()
    }

    #[test]
    fn join_rewrites_labels() {
        // LoadI0 IntEq JumpNonZero -> EqZero JumpNonZero -> JumpZero
        let mut code = vec![
            op(SCode::Jump, Some("5"), 0),
            op(SCode::LoadI0, None, 1),
            op(SCode::IntEq, None, 2),
            op(SCode::JumpNonZero, Some("0"), 3),
            op(SCode::Switch, Some("0,4,5"), 4),
            op(SCode::ReturnVoid, None, 5),
        ];
        run(&mut code);
        assert_eq!(show(&code), vec!["0 Jump 3", "1 JumpZero 0", "2 Switch 0,2,3", "3 ReturnVoid"]);

        // a jump to the IntEq: the first join moves it to the EqZero, the second join
        // (EqZero JumpNonZero) then hits label at+1 and reverts
        let mut code = vec![
            op(SCode::Jump, Some("3"), 0),
            op(SCode::LoadI0, None, 1),
            op(SCode::IntEq, None, 2),
            op(SCode::JumpNonZero, Some("0"), 3),
            op(SCode::Switch, Some("0,4,3"), 4),
            op(SCode::ReturnVoid, None, 5),
        ];
        run(&mut code);
        assert_eq!(show(&code), vec!["0 Jump 3", "1 EqZero !", "2 JumpNonZero 0", "3 Switch 0,3,2", "4 ReturnVoid"]);
    }

    #[test]
    fn join_revert_reincrements_labels() {
        // the jump to the op being merged away (label at+1) reverts the join; the revert
        // adds 1 to every label >= at of the old array, including the ones never
        // decremented (Jump 1 -> 2, Jump 2 -> 3), and marks o[at] noPeephole
        let mut code = vec![
            op(SCode::Jump, Some("1"), 0),
            op(SCode::LoadI0, None, 1),
            op(SCode::IntEq, None, 2),
            op(SCode::Jump, Some("2"), 3),
            op(SCode::Jump, Some("5"), 4),
            op(SCode::ReturnVoid, None, 5),
        ];
        run(&mut code);
        assert_eq!(show(&code), vec!["0 Jump 2", "1 LoadI0 !", "2 IntEq", "3 Jump 3", "4 Jump 6", "5 ReturnVoid"]);
    }

    #[test]
    fn cast_join_keeps_b() {
        // Cast is dropped (peephole returns b itself); a jump to b moves with it
        let mut code = vec![
            op(SCode::Jump, Some("2"), 0),
            op(SCode::Cast, Some("sys::Obj"), 1),
            op(SCode::ReturnPop, None, 2),
        ];
        run(&mut code);
        assert_eq!(show(&code), vec!["0 Jump 1", "1 ReturnPop"]);
    }
}
