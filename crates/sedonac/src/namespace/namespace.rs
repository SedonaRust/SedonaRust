//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   15 Feb 07  Brian Frank  Creation
//

//! Port of `sedonac.namespace.Namespace`, which here also owns every arena of the
//! compile-time object graph (see `DESIGN.md`, "Data model").

use super::{ArrayType, KitRef, PrimitiveId, PrimitiveType, SlotRef, StubId, StubType, TypeRef};
use crate::ast::{Ast, UnresolvedType};
use crate::ir::Ir;
use sedona::util::java_hash_map::JavaHashMap;
use sedona::util::Exception;
use sedona::Facets;

/// Namespace stores a map of types used by a compiler pipeline.
///
/// It also owns the arenas that hold every object a [`TypeRef`], [`SlotRef`] or
/// [`KitRef`] can point to, plus the AST statements and expressions, so that one `&Namespace`
/// answers every `Type` / `Slot` / `Kit` query.
pub struct Namespace {
    /// `HashMap kits`: name -> kit, iterated in Java `HashMap` order by
    /// [`Namespace::resolve_type_by_simple_name`].
    kits: JavaHashMap<KitRef>,

    // stubs, replaced when sys is mounted
    pub obj_type: TypeRef,
    pub buf_type: TypeRef,
    pub comp_type: TypeRef,
    pub log_type: TypeRef,
    pub slot_type: TypeRef,
    pub str_type: TypeRef,
    pub sys_type: TypeRef,
    pub type_type: TypeRef,

    // primitives
    pub void_type: TypeRef,
    pub bool_type: TypeRef,
    pub byte_type: TypeRef,
    pub short_type: TypeRef,
    pub int_type: TypeRef,
    pub long_type: TypeRef,
    pub float_type: TypeRef,
    pub double_type: TypeRef,

    /// `Namespace.error`: used when we detect errors, but attempt to continue.
    pub error: TypeRef,

    /// Arena of `PrimitiveType`: index = type id for the eight primitives
    /// (`primitiveTypes`), then `error`.
    pub primitives: Vec<PrimitiveType>,
    /// Arena of `StubType`.
    pub stubs: Vec<StubType>,
    /// Arena of `ArrayType`.
    pub arrays: Vec<ArrayType>,
    /// Arena of `ArrayType.Len` (`ArrayType.len` holds an [`super::ArrayLenId`]).
    pub array_lens: Vec<super::ArrayLen>,
    /// Arena of `UnresolvedType`.
    pub unresolved: Vec<UnresolvedType>,
    /// Arena of the AST (kits, types, slots, params, blocks, statements, expressions).
    pub ast: Ast,
    /// Arena of the IR (kits, types, slots, addressables).
    pub ir: Ir,

    /// `Facets.empty`, returned by the types without facets.
    pub(crate) empty_facets: Facets,
}

impl Namespace {
    /// `new Namespace()`
    pub fn new() -> Namespace {
        // field initializers in declaration order: the stubs, then the primitives
        let stubs = vec![
            StubType::new(None, "Obj"),
            StubType::new(Some(TypeRef::Stub(StubId(0))), "Buf"),
            StubType::new(Some(TypeRef::Stub(StubId(0))), "Component"),
            StubType::new(Some(TypeRef::Stub(StubId(0))), "Log"),
            StubType::new(Some(TypeRef::Stub(StubId(0))), "Slot"),
            StubType::new(Some(TypeRef::Stub(StubId(0))), "Str"),
            StubType::new(Some(TypeRef::Stub(StubId(0))), "Sys"),
            StubType::new(Some(TypeRef::Stub(StubId(0))), "Type"),
        ];
        let primitives = vec![
            PrimitiveType::new("void", sedona::constants::VOID_ID, 0),
            PrimitiveType::new("bool", sedona::constants::BOOL_ID, 1),
            PrimitiveType::new("byte", sedona::constants::BYTE_ID, 1),
            PrimitiveType::new("short", sedona::constants::SHORT_ID, 2),
            PrimitiveType::new("int", sedona::constants::INT_ID, 4),
            PrimitiveType::new("long", sedona::constants::LONG_ID, 8),
            PrimitiveType::new("float", sedona::constants::FLOAT_ID, 4),
            PrimitiveType::new("double", sedona::constants::DOUBLE_ID, 8),
            // Namespace.error
            PrimitiveType::new("error", 0, 0),
        ];
        let p = |i: u32| TypeRef::Primitive(PrimitiveId(i));
        let s = |i: u32| TypeRef::Stub(StubId(i));
        Namespace {
            kits: JavaHashMap::default(),
            obj_type: s(0),
            buf_type: s(1),
            comp_type: s(2),
            log_type: s(3),
            slot_type: s(4),
            str_type: s(5),
            sys_type: s(6),
            type_type: s(7),
            void_type: p(0),
            bool_type: p(1),
            byte_type: p(2),
            short_type: p(3),
            int_type: p(4),
            long_type: p(5),
            float_type: p(6),
            double_type: p(7),
            error: p(8),
            primitives,
            stubs,
            arrays: Vec::new(),
            array_lens: Vec::new(),
            unresolved: Vec::new(),
            ast: Ast::default(),
            ir: Ir::default(),
            empty_facets: Facets::empty(),
        }
    }

    /// `primitiveTypes`: the eight primitives indexed by type id.
    pub fn primitive_types(&self) -> [TypeRef; 8] {
        [
            self.void_type,
            self.bool_type,
            self.byte_type,
            self.short_type,
            self.int_type,
            self.long_type,
            self.float_type,
            self.double_type,
        ]
    }

    /// `predefined()`: the primitives and `sys::Buf`, indexed by predefined type id.
    pub fn predefined(&self) -> Vec<TypeRef> {
        let mut v = self.primitive_types().to_vec();
        v.push(self.buf_type);
        v
    }

    /// `primitivesByName.get(name)`.
    ///
    /// The original keeps this map in a static that every `new Namespace()` refills, so it
    /// returns the primitives of the most recently created namespace.  A compiler only
    /// resolves names in its own namespace before any spawned compiler exists, so looking up
    /// this namespace's primitives is equivalent.
    pub fn primitive_by_name(&self, name: &str) -> Option<TypeRef> {
        self.primitives[..8].iter().position(|p| p.name == name).map(|i| TypeRef::Primitive(PrimitiveId(i as u32)))
    }

    /// `resolveKit(name)`
    pub fn resolve_kit(&self, name: &str) -> Option<KitRef> {
        self.kits.get(name).copied()
    }

    /// The mounted kits in `HashMap` iteration order (`kits.values()`).
    pub fn kits(&self) -> Vec<KitRef> {
        self.kits.iter().map(|(_, k)| *k).collect()
    }

    /// `resolveType(sig)`: a primitive name or `kit::Type`; `Ok(None)` if the kit or type
    /// is not found.  An invalid signature throws `IllegalStateException`.
    pub fn resolve_type(&self, sig: &str) -> Result<Option<TypeRef>, Exception> {
        let colon = sig.find(':');
        let is_qname = match colon {
            // sig.charAt(colon+1) throws StringIndexOutOfBoundsException for a trailing ':'
            Some(c) => match sig.as_bytes().get(c + 1) {
                Some(b':') => true,
                Some(_) => false,
                None => {
                    return Err(Exception::new(
                        "java.lang.StringIndexOutOfBoundsException",
                        format!("index {}, length {}", c + 1, sig.len()),
                    ))
                }
            },
            None => false,
        };
        if !is_qname {
            // check primitives
            if let Some(p) = self.primitive_by_name(sig) {
                return Ok(Some(p));
            }
            return Err(Exception::illegal_state(format!("Invalid type signature: {}", sig)));
        }
        let colon = colon.unwrap_or(0);
        let kit_name = &sig[..colon];
        let type_name = &sig[colon + 2..];
        let kit = match self.resolve_kit(kit_name) {
            Some(k) => k,
            None => return Ok(None),
        };
        Ok(self.k(kit).type_(type_name))
    }

    /// `resolveTypeBySimpleName(typeName)`: the type with that name in every kit, in kit
    /// `HashMap` order.
    pub fn resolve_type_by_simple_name(&self, type_name: &str) -> Vec<TypeRef> {
        let mut acc = Vec::new();
        for (_, kit) in self.kits.iter() {
            if let Some(t) = self.k(*kit).type_(type_name) {
                acc.push(t);
            }
        }
        acc
    }

    /// `resolveSlot(sig, checked)`: `"<type sig>.<slot>"`.
    pub fn resolve_slot(&self, sig: &str, checked: bool) -> Result<Option<SlotRef>, Exception> {
        let dot = match sig.find('.') {
            Some(d) => d,
            None => return Err(Exception::illegal_state(format!("Invalid method signature: {}", sig))),
        };
        let type_sig = &sig[..dot];
        let slot_name = &sig[dot + 1..];
        let ty = match self.resolve_type(type_sig)? {
            Some(t) => t,
            None => {
                if checked {
                    return Err(Exception::illegal_state(format!("Slot not found:: {}", sig)));
                }
                return Ok(None);
            }
        };
        let slot = self.t(ty).slot(slot_name);
        if slot.is_none() && checked {
            return Err(Exception::illegal_state(format!("Slot not found:: {}", sig)));
        }
        Ok(slot)
    }

    /// The `ClassCastException` of casting slot `s` to the interface `to`, with the
    /// message Java 21 gives it.
    fn slot_cast_exception(&self, s: SlotRef, to: &str) -> Exception {
        let from = match (s, self.s(s).is_method()) {
            (SlotRef::Def(_), true) => "sedonac.ast.MethodDef",
            (SlotRef::Def(_), false) => "sedonac.ast.FieldDef",
            (SlotRef::Ir(_), true) => "sedonac.ir.IrMethod",
            (SlotRef::Ir(_), false) => "sedonac.ir.IrField",
        };
        Exception::new(
            "java.lang.ClassCastException",
            format!("class {from} cannot be cast to class {to} ({from} and {to} are in unnamed module of loader 'app')"),
        )
    }

    /// `resolveField(sig)`: the cast to `Field` throws `ClassCastException` for a method.
    pub fn resolve_field(&self, sig: &str) -> Result<Option<SlotRef>, Exception> {
        let s = self.resolve_slot(sig, false)?;
        if let Some(s) = s {
            if !self.s(s).is_field() {
                return Err(self.slot_cast_exception(s, "sedonac.namespace.Field"));
            }
        }
        Ok(s)
    }

    /// `resolveMethod(sig, checked)`: the cast to `Method` throws `ClassCastException` for a
    /// field.
    pub fn resolve_method(&self, sig: &str, checked: bool) -> Result<Option<SlotRef>, Exception> {
        let s = self.resolve_slot(sig, checked)?;
        if let Some(s) = s {
            if !self.s(s).is_method() {
                return Err(self.slot_cast_exception(s, "sedonac.namespace.Method"));
            }
        }
        Ok(s)
    }

    /// `mount(kit)`: add a kit; mounting `sys` replaces the stubs.
    pub fn mount(&mut self, kit: KitRef) -> Result<(), Exception> {
        let name = self.k(kit).name().to_string();
        if self.resolve_kit(&name).is_some() {
            return Err(Exception::illegal_state(format!("duplicate kit: {}", name)));
        }
        self.kits.put(&name, kit);

        // if sys, then replace our stubs
        if name == "sys" {
            self.obj_type = self.required_type(kit, "Obj")?;
            self.buf_type = self.required_type(kit, "Buf")?;
            self.comp_type = self.required_type(kit, "Component")?;
            self.log_type = self.required_type(kit, "Log")?;
            self.slot_type = self.required_type(kit, "Slot")?;
            self.str_type = self.required_type(kit, "Str")?;
            self.sys_type = self.required_type(kit, "Sys")?;
            self.type_type = self.required_type(kit, "Type")?;
        }
        Ok(())
    }

    fn required_type(&self, kit: KitRef, name: &str) -> Result<TypeRef, Exception> {
        self.k(kit).type_(name).ok_or_else(|| Exception::illegal_state(name))
    }

    /// `Facets.empty`
    pub fn empty_facets(&self) -> &Facets {
        &self.empty_facets
    }
}

impl Default for Namespace {
    fn default() -> Self {
        Namespace::new()
    }
}
