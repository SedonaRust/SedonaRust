//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   16 Aug 06  Brian Frank  Creation
//

//! Port of `sedonac.ast.UnresolvedType`.
//!
//! Instances live in [`crate::namespace::Namespace::unresolved`]; the `Type` methods (most
//! of which throw "Type is unresolved") are on [`crate::namespace::TypeView`].

use crate::location::Location;
use crate::namespace::{Namespace, TypeRef, UnresolvedTypeId};

/// A type name from source that has not been resolved yet.  `toString()` is `name`.
#[derive(Debug, Clone)]
pub struct UnresolvedType {
    pub loc: Option<Location>,
    pub name: String,
    /// set when `name` contains a `:` past index 0 (a qualified name)
    pub qname: Option<String>,
}

impl UnresolvedType {
    pub fn new(loc: Option<Location>, name: impl Into<String>) -> UnresolvedType {
        let name = name.into();
        let qname = match name.find(':') {
            Some(i) if i > 0 => Some(name.clone()),
            _ => None,
        };
        UnresolvedType { loc, name, qname }
    }
}

impl Namespace {
    /// `new UnresolvedType(loc, name)`
    pub fn new_unresolved_type(&mut self, loc: Option<Location>, name: impl Into<String>) -> TypeRef {
        let id = UnresolvedTypeId(self.unresolved.len() as u32);
        self.unresolved.push(UnresolvedType::new(loc, name));
        TypeRef::Unresolved(id)
    }
}
