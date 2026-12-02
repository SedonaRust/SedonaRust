//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   8 Mar 07  Brian Frank  Creation
//

//! Port of `sedonac.steps.ResolveTypes`.
//!
//! Extended by `ResolveIR` in Java, which reuses `arrayLength` / `resolveDefine` / `resolveType`:
//! expose them as `pub(crate)` functions taking the compiler and the current type.

use crate::ast::ast_visitor::walk_ast;
use crate::ast::{expr, AstVisitor, ExprId, ExprKind, SlotDefId, TypeDefId, WALK_TO_EXPRS};
use crate::compiler::Compiler;
use crate::compiler_exception::CResult;
use crate::compiler_step::{CompilerStep, StepState};
use crate::location::Location;
use crate::namespace::{throw, ArrayLen, ArrayLenId, Namespace, SlotRef, TypeRef};

/// ResolveTypes maps the AST types into the namespace and walks the
/// AST to resolve UnresolvedTypes to their resolved Type in the
/// namespace.
pub struct ResolveTypes<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
}

impl<'a> ResolveTypes<'a> {
    pub fn new(c: &'a mut Compiler) -> ResolveTypes<'a> {
        ResolveTypes { c, step: StepState::default() }
    }
}

impl CompilerStep for ResolveTypes<'_> {
    fn run(&mut self) -> CResult<()> {
        self.c.log.debug("  ResolveTypes");
        let kit = self.c.ast.unwrap_or_else(|| throw("java.lang.NullPointerException", "compiler.ast"));
        walk_ast(self, kit, WALK_TO_EXPRS)?;
        self.c.quit_if_errors()
    }
}

impl AstVisitor for ResolveTypes<'_> {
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

    fn exit_field(&mut self, f: SlotDefId) -> CResult<()> {
        let ns = &mut self.c.ns;
        let ty = ns.ast.field(f).ty;
        if ns.s(SlotRef::Def(f)).is_const() {
            if let TypeRef::Array(a) = ty {
                let a = ns.array(a).clone();
                let t = ns.new_array_type(a.loc, a.of, a.len, true);
                ns.ast.field_mut(f).ty = t;
            }
        }
        Ok(())
    }

    fn type_(&mut self, ty: TypeRef) -> CResult<TypeRef> {
        match ty {
            // if array, then resolve base type and potentially
            // array length  if it is a define
            TypeRef::Array(a) => {
                let of = self.c.ns.array(a).of;
                let of = self.type_(of)?;
                self.c.ns.array_mut(a).of = of;
                let (len, loc) = (self.c.ns.array(a).len, self.c.ns.array(a).loc.clone());
                let len = array_length(self.c, self.step.cur_type.map(TypeRef::Def), len, loc.as_ref())?;
                self.c.ns.array_mut(a).len = len;
                Ok(ty)
            }
            // if stub type
            TypeRef::Stub(s) => {
                let qname = self.c.ns.stubs[s.index()].qname.clone();
                match self.c.ns.resolve_type(&qname)? {
                    Some(t) => Ok(t),
                    None => throw("java.lang.IllegalStateException", format!("Using StubType: {}", qname)),
                }
            }
            // attempt to resolve
            TypeRef::Unresolved(u) => {
                let (name, loc) = {
                    let r = &self.c.ns.unresolved[u.index()];
                    (r.name.clone(), r.loc.clone())
                };
                match resolve_type_name(self.c, &name, loc.as_ref(), true)? {
                    Some(t) => Ok(t),
                    None => Ok(ty),
                }
            }
            // if not unresolved we are done
            _ => Ok(ty),
        }
    }

    fn expr(&mut self, e: ExprId) -> CResult<ExprId> {
        // if an unresolved name with no target, might
        // be a Type name such as Sys.ticks()
        let x = self.c.ns.ast.expr(e);
        if x.id == expr::NAME {
            if let ExprKind::Name(n) = &x.kind {
                if n.target.is_none() {
                    let (name, loc) = (n.name.clone(), x.loc.clone());
                    if let Some(t) = resolve_type_name(self.c, &name, Some(&loc), false)? {
                        return Ok(self.c.ns.new_static_type(loc, t));
                    }
                }
            }
        }
        Ok(e)
    }
}

/// `ResolveTypes.resolveType(String name, Location loc, boolean reportErr)`: match a simple
/// type name against every mounted kit (or a qualified name directly).
pub(crate) fn resolve_type_name(c: &mut Compiler, name: &str, loc: Option<&Location>, report_err: bool) -> CResult<Option<TypeRef>> {
    // for right now we match type name to all the
    // types imported from our dependency
    let matches = c.ns.resolve_type_by_simple_name(name);

    // if no matches
    if matches.is_empty() {
        let mut qname_type = None;
        if name.find("::").is_some_and(|i| i > 0) {
            qname_type = c.ns.resolve_type(name)?;
            if qname_type.is_some() {
                return Ok(qname_type);
            }
        }

        if report_err {
            c.err_loc(&format!("Unknown type '{}'", name), loc.cloned());
        }
        return Ok(qname_type);
    }

    // if more than one match
    if matches.len() > 1 {
        let msg = format!("Ambiguous type '{}' and '{}'", c.ns.t(matches[0]), c.ns.t(matches[1]));
        c.err_loc(&msg, loc.cloned());
        return Ok(None);
    }

    Ok(Some(matches[0]))
}

/// `ResolveTypes.arrayLength(len, loc)`: an `UnresolvedLen` becomes a `DefineLen` (with a
/// null field if the define cannot be resolved); other lengths are returned as is.
pub(crate) fn array_length(c: &mut Compiler, cur_type: Option<TypeRef>, len: Option<ArrayLenId>, loc: Option<&Location>) -> CResult<Option<ArrayLenId>> {
    // we only care about unresolved lengths
    let id = match len.map(|l| c.ns.array_len(l)) {
        Some(ArrayLen::Unresolved(id)) => id.clone(),
        _ => return Ok(len),
    };
    let define = resolve_define(c, cur_type, &id, loc)?;
    if let Some(d) = define {
        let ty = c.ns.s(d).type_();
        if !c.ns.t(ty).is_int() {
            c.err_loc("Array length define must be int type", loc.cloned());
        }
    }
    Ok(Some(c.ns.new_array_len(ArrayLen::Define(define))))
}

/// `ResolveTypes.resolveDefine(id, loc)`: `id` is `slot`, `Type.slot` or `kit::Type.slot`;
/// an unqualified id is looked up in `cur_type` (`curType`, null outside a type: the
/// original's `NullPointerException`).
pub(crate) fn resolve_define(c: &mut Compiler, cur_type: Option<TypeRef>, id: &str, loc: Option<&Location>) -> CResult<Option<SlotRef>> {
    let mut base = cur_type;
    let slot_name;

    // check if we have a fully qualified define
    match id.find('.') {
        None => slot_name = id.to_string(),
        Some(dot) => {
            slot_name = id[dot + 1..].to_string();
            let t = &id[..dot];
            base = if !t.contains(':') { resolve_type_name(c, t, loc, false)? } else { c.ns.resolve_type(t)? };
            if base.is_none() {
                c.err_loc(&format!("Unresolved base type in define '{}'", id), loc.cloned());
                return Ok(None);
            }
        }
    }

    // resolve slot
    let base = base.unwrap_or_else(|| throw("java.lang.NullPointerException", "ResolveTypes.curType"));
    let slot = match c.ns.t(base).slot(&slot_name) {
        Some(s) => s,
        None => {
            c.err_loc(&format!("Unresolved define '{}'", id), loc.cloned());
            return Ok(None);
        }
    };

    // check that it's a field
    if !c.ns.s(slot).is_field() {
        c.err_loc(&format!("Expected define field, not method '{}'", id), loc.cloned());
        return Ok(None);
    }

    // check that it's a define
    if !c.ns.s(slot).is_define() {
        c.err_loc(&format!("Expected '{}' to be a define", id), loc.cloned());
        return Ok(None);
    }

    Ok(Some(slot))
}
