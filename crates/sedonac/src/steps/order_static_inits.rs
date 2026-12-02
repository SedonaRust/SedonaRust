//
// Copyright (c) 2006 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   27 Mar 09  Matthew Giannini Creation
//

//! Port of `sedonac.steps.OrderStaticInits`.

use crate::compiler::Compiler;
use crate::compiler_exception::{CResult, CompilerError};
use crate::compiler_step::{CompilerStep, StepState};
use crate::ir::IrKitId;
use crate::namespace::{type_util, TypeRef};
use crate::util::java_sort;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

/// Orders the static initializers such that if kit {@code K1} has a dependency
/// on kit {@code K2}, all of {@code K2}'s static initializers will be run
/// before {@code K1}'s.
///
/// There is no ordering of static initializers within a kit, except that
/// sys::Sys_sInit() is guaranteed to be the first static
/// initializer that is executed.
///
pub struct OrderStaticInits<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
}

impl<'a> OrderStaticInits<'a> {
    pub fn new(c: &'a mut Compiler) -> OrderStaticInits<'a> {
        OrderStaticInits { c, step: StepState::default() }
    }
}

impl CompilerStep for OrderStaticInits<'_> {
    fn run(&mut self) -> CResult<()> {
        // TODO: intra-kit sInit ordering.
        self.c.log.debug("  OrderStaticInits");
        let dependencies = self.graph_dependencies();
        let mut static_inits = self.c.flat.as_ref().map(|f| f.static_inits.clone()).unwrap_or_default();
        {
            let ns = &self.c.ns;
            let sys_type = ns.sys_type;
            java_sort::sort_by(&mut static_inits, |s1, s2| {
                // StaticInitComparator.compare
                let p1 = ns.ir.slot(*s1).parent;
                let p2 = ns.ir.slot(*s2).parent;

                // force sys::Sys._sInit to have highest precedence
                if type_util::is(ns, TypeRef::Ir(p1), sys_type) {
                    return Ordering::Less;
                } else if type_util::is(ns, TypeRef::Ir(p2), sys_type) {
                    return Ordering::Greater;
                }

                let k1 = &ns.ir.kit(ns.ir.type_(p1).kit).name;
                let k2 = &ns.ir.kit(ns.ir.type_(p2).kit).name;
                if k1 == k2 {
                    return Ordering::Equal;
                }

                let d1 = &dependencies[k1];
                let d2 = &dependencies[k2];
                if d1.contains(k2) {
                    Ordering::Greater
                } else if d2.contains(k1) {
                    Ordering::Less
                } else {
                    Ordering::Equal
                }
            })
            .map_err(CompilerError::Java)?;
        }
        if let Some(flat) = self.c.flat.as_mut() {
            flat.static_inits = static_inits;
        }
        self.c.quit_if_errors()?;

        if self.c.log.is_debug() {
            if let Some(flat) = self.c.flat.as_ref() {
                for s in &flat.static_inits {
                    self.c.log.debug(&format!("    {}", self.c.ns.ir.slot(*s).qname));
                }
            }
        }
        Ok(())
    }
}

impl OrderStaticInits<'_> {
    fn graph_dependencies(&mut self) -> HashMap<String, HashSet<String>> {
        let kits = self.c.kits.clone();
        let mut kits_by_name: HashMap<String, IrKitId> = HashMap::new();
        for k in &kits {
            kits_by_name.insert(self.c.ns.ir.kit(*k).name.clone(), *k);
        }

        let mut graph: HashMap<String, HashSet<String>> = HashMap::new();
        for k in &kits {
            let name = self.c.ns.ir.kit(*k).name.clone();
            let set = self.graph_kit_dependencies(&kits_by_name, &mut graph, *k, &name);
            graph.insert(name, set);
        }
        graph
    }

    fn graph_kit_dependencies(&mut self, by_name: &HashMap<String, IrKitId>, graph: &mut HashMap<String, HashSet<String>>, kit: IrKitId, path: &str) -> HashSet<String> {
        let mut kit_depends = HashSet::new();
        let depends: Vec<String> = match &self.c.ns.ir.kit(kit).manifest {
            Some(mf) => mf.depends.iter().map(|d| d.name().to_string()).collect(),
            None => crate::namespace::throw("java.lang.NullPointerException", "IrKit.manifest"),
        };
        for d in depends {
            let set = match graph.get(&d) {
                Some(set) => set.clone(),
                None => {
                    let dependency = match by_name.get(&d) {
                        Some(k) => *k,
                        None => {
                            let input = self.c.input.clone();
                            self.c.err_file(&format!("Dependency on '{}' required through '{}'", d, path), input.as_deref());
                            continue;
                        }
                    };
                    let set = self.graph_kit_dependencies(by_name, graph, dependency, &format!("{} -> {}", path, d));
                    graph.insert(d.clone(), set.clone());
                    set
                }
            };
            kit_depends.insert(d);
            kit_depends.extend(set);
        }
        kit_depends
    }
}
