//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   15 Feb 07  Brian Frank  Creation
//

//! Port of `sedonac.namespace.PrimitiveType`.
//!
//! The `Type` methods are on [`super::TypeView`]; this is the data.

/// PrimitiveType models the built-in primitive types.
///
/// Each [`super::Namespace`] owns its nine instances: the eight primitives at the index
/// equal to their type id, and `Namespace.error` (`"error"`, id 0, size 0) last.  The
/// original's `isBool()` etc. compare `name == "bool"` by identity, which is true exactly
/// for the instance created with that literal; comparing the names is equivalent.
#[derive(Debug, Clone)]
pub struct PrimitiveType {
    pub name: &'static str,
    pub id: i32,
    pub sizeof: i32,
}

impl PrimitiveType {
    pub fn new(name: &'static str, id: i32, sizeof: i32) -> PrimitiveType {
        PrimitiveType { name, id, sizeof }
    }

    pub fn is_bool(&self) -> bool {
        self.name == "bool"
    }
    pub fn is_byte(&self) -> bool {
        self.name == "byte"
    }
    pub fn is_float(&self) -> bool {
        self.name == "float"
    }
    pub fn is_int(&self) -> bool {
        self.name == "int"
    }
    pub fn is_long(&self) -> bool {
        self.name == "long"
    }
    pub fn is_double(&self) -> bool {
        self.name == "double"
    }
    pub fn is_short(&self) -> bool {
        self.name == "short"
    }
    pub fn is_void(&self) -> bool {
        self.name == "void"
    }
    pub fn is_integer(&self) -> bool {
        self.is_byte() || self.is_short() || self.is_int()
    }
    pub fn is_numeric(&self) -> bool {
        self.is_integer() || self.is_float() || self.is_long() || self.is_double()
    }
    pub fn is_wide(&self) -> bool {
        self.is_long() || self.is_double()
    }
    pub fn is_nullable(&self) -> bool {
        self.is_bool() || self.is_float() || self.is_double()
    }
}
