//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   16 Aug 06  Brian Frank  Creation
//

//! Port of `sedonac.ast.KitDef`.

use super::{DependDef, IncludeDef, NativeDef, TypeDefId};
use crate::location::Location;
use crate::namespace::TypeRef;
use sedona::util::Version;
use std::collections::HashMap;

/// KitDef models the kit definition in the AST - it is parsed from "kit.xml".
///
/// The `Kit` interface methods are on [`crate::namespace::KitView`].
#[derive(Debug, Clone)]
pub struct KitDef {
    pub loc: Location,
    pub name: String,
    pub vendor: String,
    pub version: Option<Version>,
    pub description: String,
    pub include_source: bool,
    pub doc: bool,
    pub types: Vec<TypeDefId>,
    /// `typesByName`, built by `MountAstIntoNamespace` (null before).  Only looked up, never
    /// iterated, so a Rust map is fine.
    pub types_by_name: Option<HashMap<String, TypeDefId>>,
    pub depends: Vec<DependDef>,
    pub includes: Vec<IncludeDef>,
    pub natives: Vec<NativeDef>,
    /// includes primitives for sys
    pub reflective_types: Vec<TypeRef>,
}

impl KitDef {
    /// `new KitDef(loc)`; the other fields are set by `InitKitCompile`.
    pub fn new(loc: Location) -> KitDef {
        KitDef {
            loc,
            name: String::new(),
            vendor: String::new(),
            version: None,
            description: String::new(),
            include_source: false,
            doc: false,
            types: Vec::new(),
            types_by_name: None,
            depends: Vec::new(),
            includes: Vec::new(),
            natives: Vec::new(),
            reflective_types: Vec::new(),
        }
    }
}
