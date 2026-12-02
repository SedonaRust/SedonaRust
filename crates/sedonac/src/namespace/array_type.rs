//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   15 Feb 07  Brian Frank  Creation
//

//! Port of `sedonac.namespace.ArrayType` (and its nested `Len` classes).

use super::{throw, unsupported, ArrayLenId, Namespace, SlotRef, TypeRef};
use crate::location::Location;

/// ArrayType models an array of another Type.
///
/// Mutable like the original: `ResolveTypes` / `ResolveIR` resolve `of` and `len` in place
/// and `IrFlat.postResolve` sets the length of `sys::Sys.logLevels` (it assigns a new
/// `Len`: `ns.new_array_len(..)`, then store the id in `len`).  No `Len` is mutated after
/// construction; to change a length, allocate a new one.  Instances live in
/// [`Namespace::arrays`]; the `Type` methods are on [`super::TypeView`].
#[derive(Debug, Clone)]
pub struct ArrayType {
    pub loc: Option<Location>,
    pub of: TypeRef,
    /// `None` for an unbounded array (`int[]`); the id is the `Len` object, which other
    /// `ArrayType`s may share.
    pub len: Option<ArrayLenId>,
    pub is_const: bool,
}

/// `ArrayType.Len` and its subclasses.
#[derive(Debug, Clone)]
pub enum ArrayLen {
    /// `LiteralLen`: `int[4]`
    Literal(i32),
    /// `UnresolvedLen`: `int[Foo.max]` before the define is resolved.
    Unresolved(String),
    /// `DefineLen`: the define field.  `None` where the original builds a `DefineLen` with a
    /// null field (after reporting an unresolved define); its methods then throw NPEs.
    Define(Option<SlotRef>),
}

impl Namespace {
    /// `new LiteralLen(..)` / `new UnresolvedLen(..)` / `new DefineLen(..)`
    pub fn new_array_len(&mut self, len: ArrayLen) -> ArrayLenId {
        let id = ArrayLenId(self.array_lens.len() as u32);
        self.array_lens.push(len);
        id
    }

    pub fn array_len(&self, id: ArrayLenId) -> &ArrayLen {
        &self.array_lens[id.index()]
    }

    /// `new ArrayType(loc, of, len, isConst)`: `len` is an existing `Len` object (shared,
    /// as in Java) or `None`.
    pub fn new_array_type(&mut self, loc: Option<Location>, of: TypeRef, len: Option<ArrayLenId>, is_const: bool) -> TypeRef {
        let id = super::ArrayTypeId(self.arrays.len() as u32);
        self.arrays.push(ArrayType { loc, of, len, is_const });
        TypeRef::Array(id)
    }

    pub fn array(&self, id: super::ArrayTypeId) -> &ArrayType {
        &self.arrays[id.index()]
    }

    pub fn array_mut(&mut self, id: super::ArrayTypeId) -> &mut ArrayType {
        &mut self.arrays[id.index()]
    }

    /// `Len.toString()`
    pub fn len_to_string(&self, len: ArrayLenId) -> String {
        match self.array_len(len) {
            ArrayLen::Literal(v) => v.to_string(),
            ArrayLen::Unresolved(id) => id.clone(),
            ArrayLen::Define(Some(f)) => self.s(*f).qname().to_string(),
            ArrayLen::Define(None) => throw("java.lang.NullPointerException", "DefineLen.field"),
        }
    }

    /// `Len.val()`
    pub fn len_val(&self, len: ArrayLenId) -> i32 {
        match self.array_len(len) {
            ArrayLen::Literal(v) => *v,
            ArrayLen::Unresolved(_) => unsupported(),
            ArrayLen::Define(Some(f)) => {
                // field.define().asInt()
                let define = self.s(*f).define().unwrap_or_else(|| throw("java.lang.NullPointerException", "define"));
                self.ast.expr(define).as_int()
            }
            ArrayLen::Define(None) => throw("java.lang.NullPointerException", "DefineLen.field"),
        }
    }

    /// `Len.equals(Object)`: identity first (true without calling `eq`, so an
    /// `UnresolvedLen` or a null-field `DefineLen` equals itself), then same class, then
    /// `LiteralLen` compares values, `DefineLen` compares field qnames and `UnresolvedLen`
    /// throws.
    pub fn len_equals(&self, a: ArrayLenId, b: ArrayLenId) -> bool {
        if a == b {
            return true;
        }
        match (self.array_len(a), self.array_len(b)) {
            (ArrayLen::Literal(x), ArrayLen::Literal(y)) => x == y,
            (ArrayLen::Unresolved(_), ArrayLen::Unresolved(_)) => unsupported(),
            (ArrayLen::Define(x), ArrayLen::Define(y)) => {
                let xq = match x {
                    Some(f) => self.s(*f).qname().to_string(),
                    None => throw("java.lang.NullPointerException", "DefineLen.field"),
                };
                let yq = match y {
                    Some(f) => self.s(*f).qname().to_string(),
                    None => throw("java.lang.NullPointerException", "DefineLen.field"),
                };
                xq == yq
            }
            _ => false,
        }
    }

    /// `ArrayType.signature()`: `"[const ]<of>[]"` or `"[const ]<of>[<len>]"`.
    pub fn array_signature(&self, id: super::ArrayTypeId) -> String {
        let a = self.array(id);
        let prefix = if a.is_const { "const " } else { "" };
        match &a.len {
            None => format!("{}{}[]", prefix, self.t(a.of)),
            Some(len) => format!("{}{}[{}]", prefix, self.t(a.of), self.len_to_string(*len)),
        }
    }
}
