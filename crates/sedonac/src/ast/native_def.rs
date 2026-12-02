//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   16 Aug 06  Brian Frank  Creation
//

//! Port of `sedonac.ast.NativeDef`.

use crate::location::Location;
use crate::namespace::NativeId;
use std::fmt;

/// NativeDef models one native mapping from kit.xml.
#[derive(Debug, Clone)]
pub struct NativeDef {
    pub loc: Location,
    pub qname: String,
    pub id: NativeId,
}

impl NativeDef {
    pub fn new(loc: Location, qname: impl Into<String>, id: NativeId) -> NativeDef {
        NativeDef { loc, qname: qname.into(), id }
    }
}

impl fmt::Display for NativeDef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "native {} = {}", self.qname, self.id)
    }
}
