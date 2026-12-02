//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   21 Mar 07  Brian Frank  Creation
//

//! Port of `sedonac.steps.InstanceInit`.

use crate::ast::ast_visitor::walk_ast;
use crate::ast::{AstVisitor, SlotDefId, TypeDefId, WALK_TO_TYPES};
use crate::compiler::Compiler;
use crate::compiler_exception::CResult;
use crate::compiler_step::{CompilerStep, StepState};
use crate::namespace::slot::INSTANCE_INIT;
use crate::namespace::{throw, Namespace, TypeRef};

/// InstanceInit ensures ever type has an instance initializer:
pub struct InstanceInit<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
}

impl<'a> InstanceInit<'a> {
    pub fn new(c: &'a mut Compiler) -> InstanceInit<'a> {
        InstanceInit { c, step: StepState::default() }
    }
}

impl CompilerStep for InstanceInit<'_> {
    fn run(&mut self) -> CResult<()> {
        self.c.log.debug("  InstanceInit");
        let kit = self.c.ast.unwrap_or_else(|| throw("java.lang.NullPointerException", "compiler.ast"));
        walk_ast(self, kit, WALK_TO_TYPES)?;
        self.c.quit_if_errors()
    }
}

impl AstVisitor for InstanceInit<'_> {
    fn ns(&mut self) -> &mut Namespace {
        &mut self.c.ns
    }

    fn enter_type(&mut self, t: TypeDefId) -> CResult<()> {
        self.step.enter_type(t);
        let ns = &mut self.c.ns;

        // force every type to have an instance initializer,
        // eventually it should get pruned via dead code
        // optimization if it isn't used
        let m = ns.make_instance_init(t);
        let loc = ns.ast.slot(m).loc().clone();

        // if we have a base class (other than sys::Obj), then
        // call it's instanceInit
        if let Some(base) = ns.ast.type_def(t).base {
            if !ns.t(base).is_obj() {
                let super_init = match ns.t(base).slot(INSTANCE_INIT) {
                    Some(s) => s,
                    None => throw("java.lang.IllegalStateException", ns.t(base).qname()),
                };
                if !ns.s(super_init).is_method() {
                    throw("java.lang.ClassCastException", "Field cannot be cast to Method");
                }
                let sup = ns.new_super(loc.clone());
                let call = ns.new_call(loc.clone(), Some(sup), super_init, Vec::new());
                let stmt = ns.expr_to_stmt(call);
                add_init_stmt(ns, m, stmt);
            }
        }

        // if this is a Virtual, then we need to initialize the vtable field
        if ns.t(TypeRef::Def(t)).isa_virtual() {
            let e = ns.new_init_virt(loc.clone(), TypeRef::Def(t));
            let stmt = ns.expr_to_stmt(e);
            add_init_stmt(ns, m, stmt);
        }

        // if this is a Component, then we need to initialize the type field
        if ns.t(TypeRef::Def(t)).isa_component() {
            let e = ns.new_init_comp(loc, TypeRef::Def(t));
            let stmt = ns.expr_to_stmt(e);
            add_init_stmt(ns, m, stmt);
        }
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
}

/// `m.code.add(m.initStmtIndex++, stmt)`; like Java, `m.code` is dereferenced (and a
/// missing body throws the NPE) only when a statement is actually added.
pub(crate) fn add_init_stmt(ns: &mut Namespace, m: SlotDefId, stmt: crate::ast::StmtId) {
    let code = ns.ast.method(m).code.unwrap_or_else(|| throw("java.lang.NullPointerException", "MethodDef.code"));
    let i = ns.ast.method(m).init_stmt_index;
    ns.ast.method_mut(m).init_stmt_index = i + 1;
    ns.ast.block_mut(code).add_at(i as usize, stmt);
}
