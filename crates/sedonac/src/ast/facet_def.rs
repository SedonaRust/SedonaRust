//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   16 Aug 06  Brian Frank  Creation
//

//! Ports of `sedonac.ast.FacetDef` and `sedonac.ast.FacetsNode` (the base class of
//! `TypeDef` and `SlotDef`, embedded here as a `node` field).

use super::{Ast, ExprId, SlotDefId, TypeDefId};
use crate::location::Location;
use crate::namespace::throw;
use sedona::util::Exception;
use sedona::Facets;

/// `sedonac.ast.FacetDef`: `@name=val` in source.
#[derive(Debug, Clone)]
pub struct FacetDef {
    pub loc: Location,
    pub name: String,
    pub val: ExprId,
}

impl FacetDef {
    pub fn new(loc: Location, name: impl Into<String>, val: ExprId) -> FacetDef {
        FacetDef { loc, name: name.into(), val }
    }
}

/// `sedonac.ast.FacetsNode`: the facet definitions of a type or slot and, once
/// `ResolveFacets` has run, the resolved `Facets`.
#[derive(Debug, Clone)]
pub struct FacetsNode {
    pub loc: Location,
    pub facet_defs: Vec<FacetDef>,
    resolved_facets: Option<Facets>,
}

impl FacetsNode {
    pub fn new(loc: Location, facet_defs: Vec<FacetDef>) -> FacetsNode {
        FacetsNode { loc, facet_defs, resolved_facets: None }
    }

    /// `facets()`: throws `IllegalStateException` before they are resolved.
    pub fn facets(&self) -> &Facets {
        match &self.resolved_facets {
            Some(f) => f,
            None => throw("java.lang.IllegalStateException", "Facets haven't been resolved yet"),
        }
    }

    /// Whether `ResolveFacets` has run (no Java counterpart; for assertions and dumps).
    pub fn has_resolved_facets(&self) -> bool {
        self.resolved_facets.is_some()
    }

    /// `setResolvedFacets(f)`
    pub fn set_resolved_facets(&mut self, f: Facets) {
        self.resolved_facets = Some(f);
    }

    /// `setFacet(name, int val)`: replaces read-only facets with a fresh writable instance
    /// first (dropping their content, like the original).
    pub fn set_facet(&mut self, name: &str, val: i32) -> Result<(), Exception> {
        let _ = self.facets(); // facets must be resolved
        let f = self.resolved_facets.as_mut().unwrap_or_else(|| unreachable!());
        if f.is_ro() {
            *f = Facets::new();
        }
        f.seti(name, val)?;
        Ok(())
    }

    /// `addFacetDef(name, val)`: appends a facet def located at the node.
    pub fn add_facet_def(&mut self, name: &str, val: ExprId) {
        let loc = self.loc.clone();
        self.facet_defs.push(FacetDef::new(loc, name, val));
    }
}

/// Which node owns a [`FacetsNode`] (for the walker).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FacetsNodeRef {
    Type(TypeDefId),
    Slot(SlotDefId),
}

impl Ast {
    pub fn facets_node(&self, r: FacetsNodeRef) -> &FacetsNode {
        match r {
            FacetsNodeRef::Type(t) => &self.type_def(t).node,
            FacetsNodeRef::Slot(s) => &self.slot(s).node,
        }
    }

    pub fn facets_node_mut(&mut self, r: FacetsNodeRef) -> &mut FacetsNode {
        match r {
            FacetsNodeRef::Type(t) => &mut self.type_def_mut(t).node,
            FacetsNodeRef::Slot(s) => &mut self.slot_mut(s).node,
        }
    }
}
