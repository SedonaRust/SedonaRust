//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   15 Feb 07  Brian Frank  Creation
//

//! Port of the interface `sedonac.namespace.Kit`, implemented by `KitDef` and `IrKit`.
//!
//! Not to be confused with `sedona::Kit` used to represent kits at runtime.

use super::{KitRef, Namespace, TypeRef};

/// A `Kit` reference together with the namespace that can answer questions about it.
#[derive(Clone, Copy)]
pub struct KitView<'a> {
    pub ns: &'a Namespace,
    pub k: KitRef,
}

impl Namespace {
    /// View a kit to call the `Kit` interface methods on it.
    pub fn k(&self, k: KitRef) -> KitView<'_> {
        KitView { ns: self, k }
    }
}

impl<'a> KitView<'a> {
    /// Get globally unique name of kit.
    pub fn name(&self) -> &'a str {
        match self.k {
            KitRef::Def(id) => &self.ns.ast.kit(id).name,
            KitRef::Ir(id) => &self.ns.ir.kit(id).name,
        }
    }

    /// Get the list of types defined by kit.
    pub fn types(&self) -> Vec<TypeRef> {
        match self.k {
            KitRef::Def(id) => self.ns.ast.kit(id).types.iter().map(|t| TypeRef::Def(*t)).collect(),
            KitRef::Ir(id) => self.ns.ir.kit(id).types.iter().map(|t| TypeRef::Ir(*t)).collect(),
        }
    }

    /// Get a type by its name or return null if no type with specified name.
    ///
    /// `KitDef` throws a `NullPointerException` before `MountAstIntoNamespace` has built its
    /// map; `IrKit` prints a warning and searches its list.
    pub fn type_(&self, name: &str) -> Option<TypeRef> {
        match self.k {
            KitRef::Def(id) => {
                let kit = self.ns.ast.kit(id);
                let map = kit
                    .types_by_name
                    .as_ref()
                    .unwrap_or_else(|| super::throw("java.lang.NullPointerException", "KitDef.typesByName"));
                map.get(name).map(|t| TypeRef::Def(*t))
            }
            KitRef::Ir(id) => {
                let kit = self.ns.ir.kit(id);
                if let Some(map) = &kit.types_by_name {
                    return map.get(name).map(|t| TypeRef::Ir(*t));
                }
                out_println!("WARNING: IrKit.typesByName not set yet");
                kit.types.iter().find(|t| self.ns.ir.type_(**t).name == name).map(|t| TypeRef::Ir(*t))
            }
        }
    }
}
