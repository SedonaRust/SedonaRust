//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   14 Mar 07  Brian Frank  Creation
//

//! Port of `sedonac.ir.IrKit`.
//!
//! The `Kit` interface methods are on [`crate::namespace::KitView`].

use super::{IrKitId, IrTypeId};
use crate::location::Location;
use crate::namespace::{Namespace, TypeRef};
use sedona::kit::KitFile;
use sedona::manifest::KitManifest;
use sedona::util::Version;
use std::collections::HashMap;

/// `sedonac.ir.IrKit`
#[derive(Debug, Clone, Default)]
pub struct IrKit {
    pub loc: Option<Location>,
    pub file: Option<KitFile>,
    pub id: i32,
    pub name: String,
    pub version: Option<Version>,
    pub test: bool,
    pub types: Vec<IrTypeId>,
    /// Null until the kit's types are read (`type(name)` then warns and searches the
    /// list).  Only looked up, never iterated.
    pub types_by_name: Option<HashMap<String, IrTypeId>>,
    pub block_index: i32,
    pub manifest: Option<KitManifest>,
}

impl IrKit {
    /// `new IrKit(loc, name)`
    pub fn new(loc: Option<Location>, name: impl Into<String>) -> IrKit {
        IrKit { loc, name: name.into(), ..IrKit::default() }
    }

    /// `new IrKit(loc, KitFile)`
    pub fn from_file(loc: Option<Location>, file: KitFile) -> IrKit {
        IrKit { loc, name: file.name.clone(), file: Some(file), ..IrKit::default() }
    }
}

impl Namespace {
    /// `IrKit.reflectiveTypes()`
    pub fn ir_kit_reflective_types(&self, k: IrKitId) -> Vec<IrTypeId> {
        self.ir.kit(k).types.iter().copied().filter(|t| self.t(TypeRef::Ir(*t)).is_reflective()).collect()
    }

    /// `IrKit.compTypes()`
    pub fn ir_kit_comp_types(&self, k: IrKitId) -> Vec<IrTypeId> {
        self.ir.kit(k).types.iter().copied().filter(|t| self.t(TypeRef::Ir(*t)).isa_component()).collect()
    }

    /// `IrKit.dump()` (debug output to stdout)
    pub fn ir_kit_dump(&self, k: IrKitId) {
        let kit = self.ir.kit(k);
        out_println!("Kit {} [{}]", kit.name, kit.id);
        for t in &kit.types {
            self.ir_type_dump(*t);
        }
    }
}
