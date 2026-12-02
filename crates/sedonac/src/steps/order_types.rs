//
// Original Work:
//   Copyright (c) 2006, Brian Frank and Andy Frank
// 
// Derivative Work:
//   Copyright (c) 2007 Tridium, Inc.
//   Licensed under the Academic Free License version 3.0
//
// History:
//   20 Feb 07  Brian Frank  Creation
//

//! Port of `sedonac.steps.OrderTypes`.
//!
//! Abstract base of `OrderIrTypes` and `OrderAstTypes`: port `order(...)` as a shared
//! function both call.

use crate::compiler::Compiler;
use crate::compiler_exception::CResult;
use crate::compiler_step::{CompilerStep, StepState};
use crate::location::Location;
use crate::namespace::{throw, TypeRef};
use sedona::util::java;
use std::collections::HashMap;

/// OrderTypes orders the list of Types from top to bottom such that any
/// inherited types are guaranteed to be positioned first in the types list.
/// During this process we check for duplicate type names and cyclic inheritance.
///
/// Abstract in Java; the concrete steps call [`order`].
pub struct OrderTypes<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
}

impl<'a> OrderTypes<'a> {
    pub fn new(c: &'a mut Compiler) -> OrderTypes<'a> {
        OrderTypes { c, step: StepState::default() }
    }
}

impl CompilerStep for OrderTypes<'_> {
    fn run(&mut self) -> CResult<()> {
        // abstract in the original
        throw("java.lang.AbstractMethodError", "sedonac.steps.OrderTypes.run()")
    }
}

/// `OrderTypes.order(Type[] types)`: sorts `types` in place by qname, then reorders it so
/// that every base type comes before its subtypes.
pub(crate) fn order(c: &mut Compiler, types: &mut [TypeRef]) -> CResult<()> {
    c.log.debug("  OrderTypes");

    // Kit cksum is dependent on the order of the types. We must ensure that
    // the type order is the same across platforms, so we sort the types
    // before ordering them by inheritance.  (A stable sort, like Arrays.sort.)
    let qnames: HashMap<TypeRef, String> = types.iter().map(|t| (*t, c.ns.t(*t).qname())).collect();
    types.sort_by(|a, b| java::compare_to(&qnames[a], &qnames[b]));

    // create the todo map which is our working input,
    // check for duplicate type names in this loop
    let mut todo: HashMap<String, TypeRef> = HashMap::new();
    for t in types.iter() {
        let qname = c.ns.t(*t).qname();
        if todo.contains_key(&qname) {
            let loc = to_loc(c, *t);
            c.err_loc(&format!("Duplicate type name: {}", qname), Some(loc));
        } else {
            todo.insert(qname, *t);
        }
    }
    c.quit_if_errors()?;

    // process each type in order
    let mut state = OrderState { todo, processing: HashMap::new(), ordered: Vec::new() };
    for t in types.iter() {
        process(c, &mut state, *t);
    }
    c.quit_if_errors()?;

    // use ordered types for rest of pipeline
    if state.ordered.len() != types.len() {
        throw("java.lang.IllegalStateException", "OrderTypes");
    }
    types.copy_from_slice(&state.ordered);

    if c.log.is_debug() {
        for t in types.iter() {
            let s = c.ns.t(*t).to_string();
            c.log.debug(&format!("    {}", s));
        }
    }
    Ok(())
}

struct OrderState {
    /// map of qname to types left to process
    todo: HashMap<String, TypeRef>,
    /// map of qname to types being processed
    processing: HashMap<String, TypeRef>,
    /// ordered result list
    ordered: Vec<TypeRef>,
}

fn process(c: &mut Compiler, state: &mut OrderState, t: TypeRef) {
    // check that this type is still in the todo
    // list, otherwise we've already processed it
    let t = match state.todo.get(&c.ns.t(t).qname()) {
        Some(t) => *t,
        None => return,
    };
    let qname = c.ns.t(t).qname();

    // check if this guy is in the processing queue,
    // in which case we have cyclic inheritance
    if state.processing.contains_key(&qname) {
        let loc = to_loc(c, t);
        c.err_loc(&format!("Cyclic inheritance: {}", qname), Some(loc));
        return;
    }
    state.processing.insert(qname.clone(), t);

    // process inheritance
    if let Some(base) = c.ns.t(t).base() {
        process(c, state, base);
    }

    // now that is has been processed, removed it the
    // todo map and add it to the ordered result list
    state.processing.remove(&qname);
    state.todo.remove(&qname);
    state.ordered.push(t);
}

/// `OrderTypes.toLoc(t)`
pub(crate) fn to_loc(c: &Compiler, t: TypeRef) -> Location {
    match t {
        TypeRef::Def(id) => c.ns.ast.type_def(id).loc().clone(),
        _ => Location::from_string(&c.ns.t(t).qname()),
    }
}
