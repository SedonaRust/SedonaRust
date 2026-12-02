//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   15 Feb 07  Brian Frank  Creation
//

//! Port of `sedonac.namespace.StubType`.

use super::TypeRef;

/// StubType is models key bootstrap types so that we can compile sys.
///
/// The `Type` methods are on [`super::TypeView`]; `kit()` is `ns.resolveKit("sys")`.
#[derive(Debug, Clone)]
pub struct StubType {
    pub base: Option<TypeRef>,
    pub name: &'static str,
    /// `"sys::" + name`
    pub qname: String,
}

impl StubType {
    pub fn new(base: Option<TypeRef>, name: &'static str) -> StubType {
        StubType { base, name, qname: format!("sys::{}", name) }
    }
}
