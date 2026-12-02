//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   26 Apr 07  Brian Frank  Creation
//

//! Port of `sedonac.steps.AssignSlotIds`.

use crate::compiler::Compiler;
use crate::compiler_exception::CResult;
use crate::compiler_step::{CompilerStep, StepState};
use crate::ir::IrTypeId;
use crate::namespace::{illegal_state, throw, SlotRef, TypeRef};

/// AssignSlotIds is used to order the reflective slots of
/// each component type by slot id.
pub struct AssignSlotIds<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
}

impl<'a> AssignSlotIds<'a> {
    pub fn new(c: &'a mut Compiler) -> AssignSlotIds<'a> {
        AssignSlotIds { c, step: StepState::default() }
    }
}

impl CompilerStep for AssignSlotIds<'_> {
    fn run(&mut self) -> CResult<()> {
        self.c.log.debug("  AssignSlotIds");

        let comp_types = self.c.flat.as_ref().map(|f| f.comp_types.clone()).unwrap_or_default();
        for t in comp_types {
            self.assign_slot_ids(t);
        }
        Ok(())
    }
}

impl AssignSlotIds<'_> {
    fn assign_slot_ids(&mut self, t: IrTypeId) {
        let ns = &mut self.c.ns;

        // get base class slots
        let base: Vec<_> = if ns.t(TypeRef::Ir(t)).is_component() {
            Vec::new()
        } else {
            let base = match ns.ir.type_(t).base {
                Some(TypeRef::Ir(b)) => b,
                _ => throw("java.lang.ClassCastException", "base is not an IrType"),
            };
            match &ns.ir.type_(base).reflective_slots {
                Some(slots) => slots.clone(),
                None => throw("java.lang.IllegalStateException", &ns.ir.type_(t).qname),
            }
        };
        let mut acc = base;

        // add my declared reflective slots
        for slot in ns.ir.type_(t).declared.clone() {
            let v = ns.s(SlotRef::Ir(slot));
            if v.is_action() && v.is_override() {
                let name = v.name().to_string();
                for j in 0..acc.len() {
                    let inherited_action = acc[j];
                    let iv = ns.s(SlotRef::Ir(inherited_action));
                    if iv.is_action() && iv.name() == name {
                        // Action override - It should have same id as the action it
                        // is overridding, but reference the declared slot.
                        let id = ns.ir.slot(inherited_action).id;
                        if j as i32 != id {
                            illegal_state();
                        }
                        ns.ir.slot_mut(slot).id = id;
                        acc[j] = slot;
                        break;
                    }
                }
                if ns.ir.slot(slot).id < 0 {
                    throw("java.lang.IllegalStateException", format!("Did not override action {}", ns.ir.slot(slot).qname));
                }
            } else if v.is_property() || v.is_action() {
                ns.ir.slot_mut(slot).id = acc.len() as i32;
                acc.push(slot);
            }
        }

        // save reflective slots away
        ns.ir.type_mut(t).reflective_slots = Some(acc);
    }
}
