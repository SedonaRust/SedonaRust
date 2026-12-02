//
// Copyright (c) 2009 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   12 May 09  Brian Frank  Creation
//

//! Port of `sedonac.steps.ResolveFacets`.

use crate::ast::ast_visitor::walk_ast;
use crate::ast::expr::rethrow;
use crate::ast::{AstVisitor, FacetsNodeRef, SlotDefId, TypeDefId, WALK_TO_SLOTS};
use crate::compiler::Compiler;
use crate::compiler_exception::CResult;
use crate::compiler_step::{CompilerStep, StepState};
use crate::namespace::{throw, type_util, Namespace};
use sedona::{Facets, Value};

/// ResolveFacets is used to map each type and slot's FacetDef[]
/// into a Facets instance by mapping the value Exprs into Values.
pub struct ResolveFacets<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
}

impl<'a> ResolveFacets<'a> {
    pub fn new(c: &'a mut Compiler) -> ResolveFacets<'a> {
        ResolveFacets { c, step: StepState::default() }
    }
}

impl CompilerStep for ResolveFacets<'_> {
    fn run(&mut self) -> CResult<()> {
        self.c.log.debug("  ResolveFacets");
        let kit = self.c.ast.unwrap_or_else(|| throw("java.lang.NullPointerException", "compiler.ast"));
        walk_ast(self, kit, WALK_TO_SLOTS)?;
        self.c.quit_if_errors()
    }
}

impl AstVisitor for ResolveFacets<'_> {
    fn ns(&mut self) -> &mut Namespace {
        &mut self.c.ns
    }

    fn enter_type(&mut self, t: TypeDefId) -> CResult<()> {
        self.step.enter_type(t);
        self.resolve(FacetsNodeRef::Type(t));
        Ok(())
    }

    fn exit_type(&mut self, _t: TypeDefId) -> CResult<()> {
        self.step.exit_type();
        Ok(())
    }

    fn enter_field(&mut self, f: SlotDefId) -> CResult<()> {
        self.step.enter_field(&self.c.ns, f);
        self.resolve(FacetsNodeRef::Slot(f));
        self.set_rt_flags(f, false);
        Ok(())
    }

    fn enter_method(&mut self, m: SlotDefId) -> CResult<()> {
        self.step.enter_method(&self.c.ns, m);
        self.resolve(FacetsNodeRef::Slot(m));
        self.set_rt_flags(m, true);
        Ok(())
    }

    fn exit_method(&mut self, _m: SlotDefId) -> CResult<()> {
        self.step.exit_method();
        Ok(())
    }
}

impl ResolveFacets<'_> {
    /// `s.setRtFlags(TypeUtil.rtFlags(s, s.facets()))`
    fn set_rt_flags(&mut self, s: SlotDefId, is_method: bool) {
        let flags = type_util::rt_flags(is_method, self.c.ns.ast.slot(s).node.facets()).unwrap_or_else(|e| rethrow(e));
        self.c.ns.ast.slot_mut(s).rt_flags = flags;
    }

    //////////////////////////////////////////////////////////////////////////
    // Resolve Facets
    //////////////////////////////////////////////////////////////////////////

    fn resolve(&mut self, node: FacetsNodeRef) {
        // if no facets defined this is easy
        let defs = self.c.ns.ast.facets_node(node).facet_defs.clone();
        if defs.is_empty() {
            self.c.ns.ast.facets_node_mut(node).set_resolved_facets(Facets::empty());
            return;
        }

        // resolve facets into
        let mut facets = Facets::new();
        for f in &defs {
            if facets.get(&f.name).is_some() {
                self.c.err_loc(&format!("Duplicate facet name '{}'", f.name), Some(f.loc.clone()));
            }
            let v = self.resolve_def(f);
            facets.set(&f.name, v).unwrap_or_else(|e| rethrow(e));
        }
        self.c.ns.ast.facets_node_mut(node).set_resolved_facets(facets);
    }

    fn resolve_def(&mut self, f: &crate::ast::FacetDef) -> Value {
        let literal = match self.c.ns.expr_to_literal(f.val) {
            Some(l) => l,
            None => {
                self.c.err_loc("Facet value must be a literal", Some(f.loc.clone()));
                return Value::TRUE;
            }
        };
        self.c.ns.literal_to_value(literal).unwrap_or_else(|e| rethrow(e))
    }
}
