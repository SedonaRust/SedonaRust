//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   14 Mar 07  Brian Frank  Creation
//

//! Port of `sedonac.ir.IrPrimitive`.

use crate::namespace::{Namespace, TypeRef};

/// `sedonac.ir.IrPrimitive`: the addressable stand-in for a primitive type in an image.
#[derive(Debug, Clone)]
pub struct IrPrimitive {
    /// a `TypeRef::Primitive`
    pub ty: TypeRef,
    pub block_index: i32,
}

impl IrPrimitive {
    pub fn new(ty: TypeRef) -> IrPrimitive {
        IrPrimitive { ty, block_index: 0 }
    }

    /// `toString()`: `type.toString()`, which for a primitive is its signature (the
    /// keyword).  Needs the namespace, so it is a method rather than `Display`.
    pub fn to_java_string(&self, ns: &Namespace) -> String {
        ns.t(self.ty).signature()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_java_string_is_the_keyword() {
        let ns = Namespace::new();
        let names: Vec<String> = ns.primitive_types().iter().map(|t| IrPrimitive::new(*t).to_java_string(&ns)).collect();
        assert!(names.iter().any(|n| n == "int"));
        assert!(names.iter().any(|n| n == "void"));
    }
}
