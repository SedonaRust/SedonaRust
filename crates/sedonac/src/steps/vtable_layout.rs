//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   28 Mar 07  Brian Frank  Creation
//

//! Port of `sedonac.steps.VTableLayout`.

use crate::compiler::Compiler;
use crate::compiler_exception::CResult;
use crate::compiler_step::{CompilerStep, StepState};
use crate::ir::{IrSlotId, IrTypeId, IrVTable};
use crate::namespace::{throw, SlotRef, TypeRef};
use std::collections::HashMap;

/// VTableLayout builds each Component type's vtables with
/// all the virtual method references.
pub struct VTableLayout<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
}

impl<'a> VTableLayout<'a> {
    pub fn new(c: &'a mut Compiler) -> VTableLayout<'a> {
        VTableLayout { c, step: StepState::default() }
    }
}

impl CompilerStep for VTableLayout<'_> {
    fn run(&mut self) -> CResult<()> {
        self.c.log.debug("  VTableLayout");
        let virt_types = self.c.flat.as_ref().map(|f| f.virt_types.clone()).unwrap_or_default();
        for t in virt_types {
            self.layout(t);
        }
        self.c.quit_if_errors()
        // dump();
    }
}

impl VTableLayout<'_> {
    fn layout(&mut self, t: IrTypeId) {
        let mut vtable: Vec<IrSlotId> = Vec::new();
        // only looked up
        let mut map: HashMap<String, i32> = HashMap::new();

        // get my parent's vtable which I inherit
        if !self.c.ns.t(TypeRef::Ir(t)).is_virtual() {
            let base = match self.c.ns.ir.type_(t).base {
                Some(TypeRef::Ir(b)) => b,
                _ => throw("java.lang.ClassCastException", "base is not an IrType"),
            };
            let inherit = match &self.c.ns.ir.type_(base).vtable {
                Some(v) => v.methods.clone(),
                None => throw("java.lang.IllegalStateException", &self.c.ns.ir.type_(t).qname),
            };
            for m in inherit {
                let vindex = vtable.len() as i32;
                self.c.ns.ir.method_mut(m).vindex = vindex;
                map.insert(self.c.ns.ir.slot(m).name.clone(), vindex);
                vtable.push(m);
            }
        }

        // walk through my virtual/overriden methods
        for slot in self.c.ns.ir.type_(t).declared.clone() {
            // skip fields
            if self.c.ns.s(SlotRef::Ir(slot)).is_field() {
                continue;
            }
            let m = slot;
            let v = self.c.ns.s(SlotRef::Ir(m));

            // if override
            if v.is_override() {
                match map.get(&self.c.ns.ir.slot(m).name) {
                    None => {
                        let msg = format!("Unknown override '{}'", self.c.ns.ir.slot(m).qname);
                        self.c.err(&msg);
                    }
                    Some(&index) => {
                        self.c.ns.ir.method_mut(m).vindex = index;
                        vtable[index as usize] = m;
                    }
                }
            }
            // if new virtual
            else if v.is_virtual() {
                let vindex = vtable.len() as i32;
                self.c.ns.ir.method_mut(m).vindex = vindex;
                map.insert(self.c.ns.ir.slot(m).name.clone(), vindex);
                vtable.push(m);
            }
        }

        // save away vtable
        self.c.ns.ir.type_mut(t).vtable = Some(IrVTable { block_index: 0, methods: vtable });
    }

    /// `dump()` (unused in the original too)
    #[allow(dead_code)]
    fn dump(&self) {
        let ns = &self.c.ns;
        for t in self.c.flat.as_ref().map(|f| f.types.clone()).unwrap_or_default() {
            let ty = ns.ir.type_(t);
            let Some(vtable) = &ty.vtable else { continue };
            out_println!("---- {} vtable ----", ty.qname);
            for (i, m) in vtable.methods.iter().enumerate() {
                out_println!("  {}:  {}", i, ns.ir.slot(*m).qname);
            }
        }
    }
}
