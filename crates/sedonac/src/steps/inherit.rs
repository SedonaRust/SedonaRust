//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   28 Mar 07  Brian Frank  Creation
//

//! Port of `sedonac.steps.Inherit`.

use crate::ast::ast_visitor::walk_ast;
use crate::ast::{AstVisitor, SlotDefId, TypeDefId, WALK_TO_TYPES};
use crate::compiler::Compiler;
use crate::compiler_exception::CResult;
use crate::compiler_step::{CompilerStep, StepState};
use crate::namespace::{Namespace, SlotRef, TypeRef};

/// Inherit walks through all the types and maps inherited slots
/// into the slot namespace of each type.  We also use this step to
/// check for invalid overrides or slot name conflicts.
pub struct Inherit<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
}

impl<'a> Inherit<'a> {
    pub fn new(c: &'a mut Compiler) -> Inherit<'a> {
        Inherit { c, step: StepState::default() }
    }
}

impl CompilerStep for Inherit<'_> {
    fn run(&mut self) -> CResult<()> {
        self.c.log.debug("  Inherit");

        // first process the IR types
        for i in 0..self.c.kits.len() {
            let kit = self.c.kits[i];
            let types = self.c.ns.ir.kit(kit).types.clone();
            for t in types {
                self.inherit(TypeRef::Ir(t));
            }
        }

        // then process the AST types
        if let Some(kit) = self.c.ast {
            walk_ast(self, kit, WALK_TO_TYPES)?;
        }

        self.c.quit_if_errors()
    }
}

impl AstVisitor for Inherit<'_> {
    fn ns(&mut self) -> &mut Namespace {
        &mut self.c.ns
    }

    fn enter_type(&mut self, t: TypeDefId) -> CResult<()> {
        self.step.enter_type(t);
        self.inherit(TypeRef::Def(t));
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

impl Inherit<'_> {
    fn inherit(&mut self, t: TypeRef) {
        // if Ob, then nothing to inherit
        let base = match self.c.ns.t(t).base() {
            Some(b) => b,
            None => return,
        };

        // the types should be ordered by inheritance now, so that
        // means t's base type should already be fully inherited; so
        // now we inherit each of the base type's slots
        let slots = self.c.ns.t(base).slots();
        for slot in slots {
            self.inherit_slot(t, slot);
        }

        // check that everything I thought I was overriding was
        // actually overriding something found in base classes
        if let TypeRef::Def(def) = t {
            for d in self.c.ns.ast.slot_defs(def) {
                let s = self.c.ns.ast.slot(d);
                if self.c.ns.s(SlotRef::Def(d)).is_override() && s.overrides.is_none() {
                    let (msg, loc) = (format!("Override of unknown method '{}'", s.name), s.loc().clone());
                    self.c.err_loc(&msg, Some(loc));
                }
            }
        }
    }

    fn inherit_slot(&mut self, t: TypeRef, slot: SlotRef) {
        let ns = &self.c.ns;

        // we don't inherit special methods like initializers
        if !ns.s(slot).is_inherited(t) {
            return;
        }

        // check if we have a SlotDef with the same name
        let name = ns.s(slot).name().to_string();
        let qname = ns.s(slot).qname().to_string();
        let declared = ns.t(t).slot(&name);

        // if no duplicate, then add it and its inherited!
        let declared = match declared {
            None => {
                self.c.ns.add_slot(t, slot);
                return;
            }
            Some(d) => d,
        };

        // if not a SlotDef, then we are inherited IR types - skip
        // the following error checking
        let def = match declared {
            SlotRef::Def(d) => d,
            SlotRef::Ir(_) => return,
        };
        let loc = ns.ast.slot(def).loc().clone();
        let def_qname = ns.ast.slot(def).qname.clone();

        // check if the signatures don't match
        if !does_signatures_match(ns, slot, declared) {
            // if slot was marked override, then report mismatch signatures
            if ns.s(declared).is_override() {
                self.c.err_loc(&format!("Overridden method '{}' has different signature than '{}'", name, qname), Some(loc));
            }
            // otherwise just report a name conflict
            else {
                self.c.err_loc(&format!("Slot name '{}' conflicts with inherited slot '{}'", name, qname), Some(loc));
            }
            self.c.ns.ast.slot_mut(def).overrides = Some(declared);
            return;
        }

        // check that I marked the method as override
        if !ns.s(declared).is_override() {
            self.c.err_loc(&format!("Must use 'override' keyword to override '{}'", qname), Some(loc));
            self.c.ns.ast.slot_mut(def).overrides = Some(declared);
            return;
        }

        // cannot change from action to non-action, or vice-versa
        let (def_action, slot_action) = (ns.s(declared).is_action(), ns.s(slot).is_action());
        if def_action && !slot_action {
            self.c.err_loc(
                &format!("'{}' cannot be declared an action because it overrides non-action '{}'", def_qname, qname),
                Some(loc),
            );
            return;
        } else if slot_action && !def_action {
            self.c.err_loc(&format!("'{}' must be decalred as an action because it overrides action '{}'", def_qname, qname), Some(loc));
            return;
        }

        if !ns.s(slot).is_virtual() {
            self.c.err_loc(&format!("Cannot override non-virtual method '{}'", qname), Some(loc));
            self.c.ns.ast.slot_mut(def).overrides = Some(declared);
            return;
        }

        // it's overriden the exiting definition
        self.c.ns.ast.slot_mut(def).overrides = Some(slot);
    }
}

fn does_signatures_match(ns: &Namespace, a: SlotRef, b: SlotRef) -> bool {
    // fields are never matching overrides
    if ns.s(a).is_field() {
        return false;
    }
    if ns.s(b).is_field() {
        return false;
    }

    // check return types
    if !ns.t(ns.s(a).return_type()).equals(ns.s(b).return_type()) {
        return false;
    }

    // check param count
    let ap = ns.s(a).param_types();
    let bp = ns.s(b).param_types();
    if ap.len() != bp.len() {
        return false;
    }

    // check param types
    for i in 0..ap.len() {
        if !ns.t(ap[i]).equals(bp[i]) {
            return false;
        }
    }

    // must be a match!
    true
}
