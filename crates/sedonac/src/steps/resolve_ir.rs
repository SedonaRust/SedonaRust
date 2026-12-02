//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   14 Mar 07  Brian Frank  Creation
//

//! Port of `sedonac.steps.ResolveIR`.
//!
//! Extends `ResolveTypes` in Java (uses its `arrayLength` / `resolveDefine`); note that it
//! overrides `err(String)` to use its own `loc` field, which is never set (always null).

use super::resolve_types;
use crate::compiler::Compiler;
use crate::compiler_exception::CResult;
use crate::compiler_step::{CompilerStep, StepState};
use crate::ir::{IrFlat, IrSlotId, IrTypeId, ResolvedArg};
use crate::location::Location;
use crate::namespace::{throw, SlotRef, TypeRef};
use crate::scode::scode as SCode;
use std::collections::HashSet;

/// ResolveIR walks all the kits, types, and slots to resolve qnames
/// into their IrType and IrSlot references and ensures that we don't
/// have any unresolved references.
pub struct ResolveIR<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
    /// qnames already reported as unresolved (`HashMap unresolved`)
    unresolved: HashSet<String>,
    /// never set in the original
    loc: Option<Location>,
}

/// The kind of slot an op argument must resolve to (`Class expected`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Expected {
    Any,
    Method,
    Field,
}

impl<'a> ResolveIR<'a> {
    pub fn new(c: &'a mut Compiler) -> ResolveIR<'a> {
        ResolveIR { c, step: StepState::default(), unresolved: HashSet::new(), loc: None }
    }

    fn walk(&mut self, flat: &mut IrFlat) -> CResult<()> {
        // pre-resolve flattening
        flat.pre_resolve(&self.c.ns);

        // walk base, fields and methods
        for t in flat.types.clone() {
            self.resolve_base(t)?;
        }
        for f in flat.fields.clone() {
            self.resolve_field(f)?;
        }
        for m in flat.methods.clone() {
            self.resolve_method(m)?;
        }
        self.c.quit_if_errors()?;

        // post-resolve flattening
        flat.post_resolve(&mut self.c.ns);
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // Slot Resolution
    ////////////////////////////////////////////////////////////////

    fn resolve_base(&mut self, t: IrTypeId) -> CResult<()> {
        let base = match self.c.ns.ir.type_(t).base {
            Some(b) => b,
            None => return Ok(()),
        };
        let qname = self.c.ns.ir.type_(t).qname.clone();
        let resolved = self.resolve_type(&qname, base)?;
        self.c.ns.ir.type_mut(t).base = Some(resolved);
        Ok(())
    }

    fn resolve_field(&mut self, f: IrSlotId) -> CResult<()> {
        let qname = self.c.ns.ir.slot(f).qname.clone();
        let ty = self.c.ns.ir.field(f).ty;
        let ty = self.resolve_type(&qname, ty)?;
        self.c.ns.ir.field_mut(f).ty = ty;
        let is_const = self.c.ns.s(SlotRef::Ir(f)).is_const();
        if is_const && self.c.ns.t(ty).is_array() && self.c.ns.t(self.c.ns.t(ty).array_of()).is_ref() {
            let arr = match ty {
                TypeRef::Array(a) => self.c.ns.array(a).clone(),
                _ => throw("java.lang.ClassCastException", "not an ArrayType"),
            };
            let t = self.c.ns.new_array_type(arr.loc, arr.of, arr.len, true);
            self.c.ns.ir.field_mut(f).ty = t;
        }

        if let Some(arg) = self.c.ns.ir.field(f).ctor_length_arg {
            let e = self.c.ns.ast.expr(arg);
            if let Some(name) = e.kind.name_expr() {
                let id = name.name.clone();
                let loc = e.loc.clone();
                let x = self.c.ns.resolve_slot(&id, false)?;
                if let Some(x) = x {
                    if !self.c.ns.s(x).is_field() {
                        throw("java.lang.ClassCastException", format!("{} cannot be cast to sedonac.namespace.Field", id));
                    }
                }
                match x {
                    None => {
                        self.c.err_loc(&format!("Unknown ctorLengthArg '{}' for '{}'", id, qname), Some(loc));
                    }
                    Some(x) => {
                        let e = self.c.ns.new_field_expr(loc, None, x, false);
                        self.c.ns.ir.field_mut(f).ctor_length_arg = Some(e);
                    }
                }
            }
        }
        Ok(())
    }

    fn resolve_method(&mut self, m: IrSlotId) -> CResult<()> {
        let qname = self.c.ns.ir.slot(m).qname.clone();
        let ret = self.c.ns.ir.method(m).ret;
        let ret = self.resolve_type(&qname, ret)?;
        self.c.ns.ir.method_mut(m).ret = ret;
        let n = self.c.ns.ir.method(m).params.len();
        for i in 0..n {
            let p = self.c.ns.ir.method(m).params[i];
            let p = self.resolve_type(&qname, p)?;
            self.c.ns.ir.method_mut(m).params[i] = p;
        }
        self.resolve_ops(m, &qname)
    }

    fn resolve_ops(&mut self, m: IrSlotId, m_qname: &str) -> CResult<()> {
        let ops: Vec<(i32, Option<String>)> = match &self.c.ns.ir.method(m).code {
            None => return Ok(()),
            Some(code) => code.iter().map(|op| (op.arg_type(), op.arg.clone())).collect(),
        };
        for (i, (arg_type, arg)) in ops.into_iter().enumerate() {
            let resolved = match arg_type {
                SCode::typeArg => Some(self.resolve_type_name(m_qname, required_arg(arg))?.map(ResolvedArg::Type)),
                SCode::slotArg => Some(self.resolve_slot(m_qname, &required_arg(arg), Expected::Any)?.map(ResolvedArg::Slot)),
                SCode::methodArg => Some(self.resolve_slot(m_qname, &required_arg(arg), Expected::Method)?.map(ResolvedArg::Slot)),
                SCode::fieldArg => Some(self.resolve_slot(m_qname, &required_arg(arg), Expected::Field)?.map(ResolvedArg::Slot)),
                _ => None,
            };
            if let Some(resolved) = resolved {
                if let Some(code) = self.c.ns.ir.method_mut(m).code.as_mut() {
                    code[i].resolved_arg = resolved;
                }
            }
        }
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // QName Resolve
    ////////////////////////////////////////////////////////////////

    /// `resolveType(String refQname, Type type)`
    fn resolve_type(&mut self, ref_qname: &str, ty: TypeRef) -> CResult<TypeRef> {
        match ty {
            TypeRef::Array(a) => {
                let of = self.c.ns.array(a).of;
                let of = self.resolve_type(ref_qname, of)?;
                self.c.ns.array_mut(a).of = of;
                let len = self.c.ns.array(a).len;
                let loc = self.c.ns.array(a).loc.clone();
                let len = resolve_types::array_length(self.c, self.step.cur_type.map(TypeRef::Def), len, loc.as_ref())?;
                self.c.ns.array_mut(a).len = len;
                Ok(ty)
            }
            TypeRef::Stub(s) => {
                let qname = self.c.ns.stubs[s.index()].qname.clone();
                match self.c.ns.resolve_type(&qname)? {
                    Some(t) => Ok(t),
                    None => throw("java.lang.IllegalStateException", qname),
                }
            }
            TypeRef::Unresolved(u) => {
                let signature = self.c.ns.unresolved[u.index()].name.clone();
                match self.resolve_type_name(ref_qname, signature)? {
                    Some(t) => Ok(t),
                    None => Ok(ty),
                }
            }
            _ => Ok(ty),
        }
    }

    /// `resolveType(String refQname, String qname)`
    fn resolve_type_name(&mut self, ref_qname: &str, qname: String) -> CResult<Option<TypeRef>> {
        let t = self.c.ns.resolve_type(&qname)?;
        if t.is_none() && self.unresolved.insert(qname.clone()) {
            self.err(&format!("Unresolvable type {} used by {}", qname, ref_qname));
        }
        Ok(t)
    }

    fn resolve_slot(&mut self, m_qname: &str, qname: &str, expected: Expected) -> CResult<Option<SlotRef>> {
        let slot = self.c.ns.resolve_slot(qname, false)?;
        let wrong_class = match (slot, expected) {
            (Some(s), Expected::Method) => !self.c.ns.s(s).is_method(),
            (Some(s), Expected::Field) => !self.c.ns.s(s).is_field(),
            _ => false,
        };
        if (slot.is_none() || wrong_class) && self.unresolved.insert(qname.to_string()) {
            self.err(&format!("Unresolvable slot {} in {}", qname, m_qname));
        }
        // (IrSlot)slot
        if let Some(SlotRef::Def(_)) = slot {
            throw("java.lang.ClassCastException", format!("{} cannot be cast to sedonac.ir.IrSlot", qname));
        }
        Ok(slot)
    }

    /// `ResolveIR.err(String)`: reports at the never-set `loc` field.
    fn err(&mut self, msg: &str) {
        let loc = self.loc.clone();
        self.c.err_loc(msg, loc);
    }
}

/// An op of a type / slot / method / field kind always carries an argument; a missing one
/// is the original's `NullPointerException`.
fn required_arg(arg: Option<String>) -> String {
    arg.unwrap_or_else(|| throw("java.lang.NullPointerException", "IrOp.arg"))
}

impl CompilerStep for ResolveIR<'_> {
    fn run(&mut self) -> CResult<()> {
        self.c.log.debug("  ResolveIR");

        let mut flat = match self.c.flat.take() {
            Some(f) => f,
            None => throw("java.lang.NullPointerException", "compiler.flat"),
        };
        let r = self.walk(&mut flat);
        self.c.flat = Some(flat);
        r
    }
}
