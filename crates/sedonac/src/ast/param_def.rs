//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   16 Aug 06  Brian Frank  Creation
//

//! Port of `sedonac.ast.ParamDef` (a `VarDef`).

use crate::location::Location;
use crate::namespace::TypeRef;

/// `sedonac.ast.ParamDef`; `toString()` is `"<type> <name>"`.
#[derive(Debug, Clone)]
pub struct ParamDef {
    pub loc: Location,
    pub index: i32,
    pub ty: TypeRef,
    pub name: String,
}

impl ParamDef {
    pub fn new(loc: Location, index: i32, ty: TypeRef, name: impl Into<String>) -> ParamDef {
        ParamDef { loc, index, ty, name: name.into() }
    }
}
