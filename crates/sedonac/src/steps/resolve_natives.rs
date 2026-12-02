//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   29 Mar 07  Brian Frank  Creation
//

//! Port of `sedonac.steps.ResolveNatives`.

use crate::ast::expr::rethrow;
use crate::compiler::Compiler;
use crate::compiler_exception::CResult;
use crate::compiler_step::{CompilerStep, StepState};
use crate::namespace::{throw, NativeId, SlotRef};
use std::collections::HashSet;

/// ResolveNatives matches the native definitions
/// from kit.xml to the MethodDefs.
pub struct ResolveNatives<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
}

impl<'a> ResolveNatives<'a> {
    pub fn new(c: &'a mut Compiler) -> ResolveNatives<'a> {
        ResolveNatives { c, step: StepState::default() }
    }
}

impl CompilerStep for ResolveNatives<'_> {
    fn run(&mut self) -> CResult<()> {
        let kit = self.c.ast.unwrap_or_else(|| throw("java.lang.NullPointerException", "compiler.ast"));
        let (kit_name, natives) = {
            let k = self.c.ns.ast.kit(kit);
            (k.name.clone(), k.natives.clone())
        };
        let qname_prefix = format!("{}::", kit_name);

        self.c.log.debug(&format!("  ResolveNatives [{}]", natives.len()));

        // `HashMap ids` (only looked up)
        let mut ids: HashSet<NativeId> = HashSet::new();
        let mut found = vec![false; natives.len()];
        for (i, n) in natives.iter().enumerate() {
            let qname = &n.qname;
            let id = &n.id;

            // check for duplicates
            if ids.contains(id) {
                self.c.err_loc(&format!("Duplicate native id '{}'", id), Some(n.loc.clone()));
                found[i] = true;
                continue;
            }
            ids.insert(id.clone());

            // check that qname is for my kit
            if !qname.starts_with(&qname_prefix) {
                self.c.err_loc(&format!("Invalid kit for native method '{}'", qname), Some(n.loc.clone()));
                found[i] = true;
                continue;
            }

            // resolve the method, if null skip (we check later)
            // `(MethodDef)ns.resolveMethod(qname)`: resolveMethod is `(Method)resolveSlot(sig)`,
            // so a field fails the cast to Method and an inherited IR method fails the cast to
            // MethodDef; both with Java 21's ClassCastException message.
            let slot = self.c.ns.resolve_slot(qname, false).unwrap_or_else(|e| rethrow(e));
            let m = match slot {
                None => continue,
                Some(s) if !self.c.ns.s(s).is_method() => {
                    let from = match s {
                        SlotRef::Def(_) => "sedonac.ast.FieldDef",
                        SlotRef::Ir(_) => "sedonac.ir.IrField",
                    };
                    cce(from, "sedonac.namespace.Method")
                }
                Some(SlotRef::Def(m)) => m,
                Some(SlotRef::Ir(_)) => cce("sedonac.ir.IrMethod", "sedonac.ast.MethodDef"),
            };

            // check method is native
            if !self.c.ns.s(SlotRef::Def(m)).is_native() {
                self.c.err_loc(&format!("Method is not native '{}'", qname), Some(n.loc.clone()));
                found[i] = true;
                continue;
            }

            // check method is not already assigned an id
            if self.c.ns.ast.method(m).native_id.is_some() {
                self.c.err_loc(&format!("Native method '{}' assigned multiple ids", qname), Some(n.loc.clone()));
                found[i] = true;
                continue;
            }

            // assign native id
            self.c.ns.ast.method_mut(m).native_id = Some(id.clone());
            found[i] = true;
        }

        // check we mapped all the ids
        for (i, n) in natives.iter().enumerate() {
            if !found[i] {
                self.c.err_loc(&format!("Native method not found '{}'", n.qname), Some(n.loc.clone()));
            }
        }

        // check that all the native methods were assigned ids
        let types = self.c.ns.ast.kit(kit).types.clone();
        for t in types {
            for m in self.c.ns.ast.method_defs(t) {
                if self.c.ns.s(SlotRef::Def(m)).is_native() && self.c.ns.ast.method(m).native_id.is_none() {
                    let msg = format!("Native method not assigned id '{}'", self.c.ns.ast.slot(m).qname);
                    let loc = self.c.ns.ast.slot(m).loc().clone();
                    self.c.err_loc(&msg, Some(loc));
                }
            }
        }

        Ok(())
    }
}

/// Java 21's `ClassCastException` message for a cast between two classes of the compiler
/// (both in the unnamed module of the application class loader).
fn cce(from: &str, to: &str) -> ! {
    throw(
        "java.lang.ClassCastException",
        format!("class {from} cannot be cast to class {to} ({from} and {to} are in unnamed module of loader 'app')"),
    )
}
