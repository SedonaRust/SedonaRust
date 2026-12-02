//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   16 Aug 06  Brian Frank  Creation
//

//! Ports of `sedonac.ast.DependDef` and `sedonac.ast.IncludeDef`.

use crate::ir::IrKitId;
use crate::location::Location;
use sedona::util::java_hash_map::JavaHashMap;
use sedona::Depend;
use std::fmt;

/// Depend models a kit dependency.
#[derive(Debug, Clone)]
pub struct DependDef {
    pub loc: Location,
    pub depend: Depend,
}

impl DependDef {
    pub fn new(loc: Location, depend: Depend) -> DependDef {
        DependDef { loc, depend }
    }
}

impl fmt::Display for DependDef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.depend)
    }
}

/// IncludeDef models a set of type includes from a particular kit (`extends DependDef`).
#[derive(Debug, Clone)]
pub struct IncludeDef {
    pub loc: Location,
    pub depend: Depend,
    /// Maps include types to the ZipEntry source file in the sourceKit that
    /// defines the type (here: the entry name).
    ///
    /// The InitKitCompile step adds just the type names. Zip entries are
    /// mapped during the ResolveIncludes step.  A Java `HashMap`: keep its iteration order.
    pub type_to_source: JavaHashMap<Option<String>>,
    pub source_kit: Option<IrKitId>,
}

impl IncludeDef {
    pub fn new(loc: Location, depend: Depend) -> IncludeDef {
        IncludeDef { loc, depend, type_to_source: JavaHashMap::default(), source_kit: None }
    }
}

impl fmt::Display for IncludeDef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.depend)
    }
}
