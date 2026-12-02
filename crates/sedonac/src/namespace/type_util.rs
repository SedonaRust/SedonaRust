//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   15 Feb 07  Brian Frank  Creation
//

//! Port of `sedonac.namespace.TypeUtil` ("TypeUtil deals with the fact that using Java
//! interfaces suck").

use super::slot::{RT_ACTION, RT_AS_STR, RT_CONFIG, RT_OPERATOR};
use super::{throw, Namespace, SlotRef, TypeRef};
use crate::ast::LiteralValue;
use crate::ir::IrTypeId;
use sedona::util::{text_util, Exception};
use sedona::Facets;

/// Return a is an instance of b.
pub fn is(ns: &Namespace, a: TypeRef, b: TypeRef) -> bool {
    // if the same this is easy
    if a == b {
        return true;
    }

    let ta = ns.t(a);
    let tb = ns.t(b);

    // treat all integers the same
    if ta.is_integer() && tb.is_integer() {
        return true;
    }

    // if either if arrays
    if ta.is_array() || tb.is_array() {
        // if only one is an array
        if !ta.is_array() {
            return false;
        }
        if !tb.is_array() {
            return tb.is_obj();
        }

        // if a[x] is b[x]
        let aof = ta.array_of();
        let bof = tb.array_of();
        if !ns.t(aof).is(bof) {
            return false;
        }

        // array of primitives must be exact match
        // for example byte[] is not a int[]
        if ns.t(aof).is_primitive() && aof != bof {
            return false;
        }

        // const and non-const are non-compatible since const
        // stores block indexes and non-const stores pointers
        if ta.is_const() != tb.is_const() {
            return false;
        }

        // check bounds, if b is bounded,
        // then a must have the same bounds
        let alen = ta.array_length();
        let blen = tb.array_length();
        let blen = match blen {
            None => return true,
            Some(l) => l,
        };
        let alen = match alen {
            None => return false,
            Some(l) => l,
        };
        return ns.len_equals(alen, blen);
    }

    // check signatures
    if ta.signature() == tb.signature() {
        return true;
    }

    // check inheritance chain
    let mut base = ta.base();
    while let Some(bt) = base {
        if is(ns, bt, b) {
            return true;
        }
        base = ns.t(bt).base();
    }
    false
}

/// Return a is the same type as b (identical, or the same signature).
pub fn equals(ns: &Namespace, a: TypeRef, o: TypeRef) -> bool {
    if a == o {
        return true;
    }
    ns.t(a).signature() == ns.t(o).signature()
}

/// Is the component a subclass of Component.
pub fn isa_component(ns: &Namespace, t: TypeRef) -> bool {
    if ns.t(t).is_component() {
        return true;
    }
    match ns.t(t).base() {
        None => false,
        Some(b) => isa_component(ns, b),
    }
}

/// Is the component a subclass of Virtual.
pub fn isa_virtual(ns: &Namespace, t: TypeRef) -> bool {
    if ns.t(t).is_virtual() {
        return true;
    }
    match ns.t(t).base() {
        None => false,
        Some(b) => isa_virtual(ns, b),
    }
}

/// Is the component a subclass of Test.
pub fn isa_test(ns: &Namespace, t: TypeRef) -> bool {
    if ns.t(t).qname() == "sys::Test" {
        return true;
    }
    match ns.t(t).base() {
        None => false,
        Some(b) => isa_test(ns, b),
    }
}

/// If the specified qname is a predefined type,
/// then return it's id, otherwise return -1.
pub fn predefined_id(qname: &str) -> i32 {
    if qname == "sys::Buf" {
        return super::type_ref::BUF_ID;
    }
    -1
}

/// Is the type reflective (component or predefined).
pub fn is_reflective(ns: &Namespace, t: TypeRef) -> bool {
    let v = ns.t(t);
    if v.isa_component() {
        return true;
    }
    if v.is_primitive() {
        return true;
    }
    if predefined_id(&v.qname()) > 0 {
        return true;
    }
    false
}

/// Is the slot inherited into subclasses.
pub fn is_inherited(ns: &Namespace, slot: SlotRef, into: TypeRef) -> bool {
    let s = ns.s(slot);
    if s.is_private() {
        return false;
    }

    if s.is_internal() {
        let kit_name = |t: TypeRef| match ns.t(t).kit() {
            Some(k) => ns.k(k).name().to_string(),
            None => throw("java.lang.NullPointerException", "kit()"),
        };
        let kit1 = kit_name(s.parent());
        let kit2 = kit_name(into);
        if kit1 != kit2 {
            return false;
        }
    }

    if s.is_method() && (s.is_instance_init() || s.is_static_init()) {
        return false;
    }

    true
}

/// Get the specified type instance as an IrType (`TypeDef.ir` once assembled).
pub fn ir(ns: &Namespace, t: Option<TypeRef>) -> Option<IrTypeId> {
    let t = t?;
    match t {
        TypeRef::Ir(id) => Some(id),
        TypeRef::Def(id) => match ns.ast.type_def(id).ir {
            Some(ir) => Some(ir),
            None => throw("java.lang.IllegalStateException", "TypeDef not assembled"),
        },
        other => {
            let class = match other {
                TypeRef::Primitive(_) => "sedonac.namespace.PrimitiveType",
                TypeRef::Stub(_) => "sedonac.namespace.StubType",
                TypeRef::Array(_) => "sedonac.namespace.ArrayType",
                _ => "sedonac.ast.UnresolvedType",
            };
            throw("java.lang.IllegalStateException", format!("Cannot map to IrType: {}", class))
        }
    }
}

/// If the specified type contains an inline
/// unsized array field, then return it.
pub fn get_unsized_array_field(ns: &Namespace, t: TypeRef) -> Option<SlotRef> {
    ns.t(t).slots().into_iter().find(|s| ns.s(*s).is_field() && ns.s(*s).ctor_length_param() > 0)
}

/// Map a field qname to a log qname.
pub fn to_log_name(ns: &Namespace, f: SlotRef) -> String {
    let n = ns.s(f).name();
    let q = ns.s(f).qname();
    if n == "log" {
        return q[..q.len() - ".log".len()].to_string();
    }
    if n.len() >= 4 && n.ends_with("Log") {
        return q[..q.len() - "Log".len()].to_string();
    }
    q.to_string()
}

/// Given a type, figure out which print method should be used.
pub fn to_print_method(ns: &Namespace, t: TypeRef) -> Result<Option<SlotRef>, Exception> {
    let v = ns.t(t);
    if v.is_str() {
        return ns.resolve_method("sys::OutStream.print", true);
    }
    if v.is_bool() {
        return ns.resolve_method("sys::OutStream.printBool", true);
    }
    if v.is_integer() {
        return ns.resolve_method("sys::OutStream.printInt", true);
    }
    if v.is_long() {
        return ns.resolve_method("sys::OutStream.printLong", true);
    }
    if v.is_float() {
        return ns.resolve_method("sys::OutStream.printFloat", true);
    }
    if v.is_double() {
        return ns.resolve_method("sys::OutStream.printDouble", true);
    }
    Ok(None)
}

/// Return if the testonly facet is set to true.
pub fn is_test_only(ns: &Namespace, t: TypeRef) -> Result<bool, Exception> {
    ns.t(t).facets().getb_or("testonly", false)
}

/// Map type flags to a String.
pub fn type_flags_to_string(ns: &Namespace, t: TypeRef) -> String {
    let v = ns.t(t);
    let mut s = String::new();
    if v.is_abstract() {
        s.push_str("abstract ");
    }
    if v.is_const() {
        s.push_str("const ");
    }
    if v.is_final() {
        s.push_str("final ");
    }
    if v.is_internal() {
        s.push_str("internal ");
    }
    s
}

/// Map slot flags to a String.
pub fn slot_flags_to_string(ns: &Namespace, slot: SlotRef) -> String {
    let v = ns.s(slot);
    let mut s = String::new();
    if !v.is_action() && !v.is_property() {
        if v.is_internal() {
            s.push_str("internal ");
        }
        if v.is_protected() {
            s.push_str("protected ");
        }
        if v.is_private() {
            s.push_str("private ");
        }
        if v.is_public() {
            s.push_str("public ");
        }
    }
    if v.is_abstract() {
        s.push_str("abstract ");
    } else if v.is_virtual() && !v.is_action() {
        s.push_str("virtual ");
    }
    if v.is_define() {
        s.push_str("define ");
    } else if v.is_static() {
        s.push_str("static ");
    }
    if v.is_property() {
        s.push_str("property ");
    } else if v.is_inline() {
        s.push_str("inline ");
    }
    if v.is_const() {
        s.push_str("const ");
    }
    if v.is_action() {
        s.push_str("action ");
    }
    if v.is_native() {
        s.push_str("native ");
    }
    if v.is_override() {
        s.push_str("override ");
    }
    s
}

/// Map a slot and facets to runtime flags (`TypeUtil.rtFlags(slot, facets)`); `is_method`
/// is `slot instanceof Method`.  A non-bool facet value is a `ClassCastException`.
pub fn rt_flags(is_method: bool, facets: &Facets) -> Result<i32, Exception> {
    let mut flags = 0;
    if is_method {
        flags |= RT_ACTION;
    }
    if facets.getb("config")? {
        flags |= RT_CONFIG;
    }
    if facets.getb("asStr")? {
        flags |= RT_AS_STR;
    }
    if facets.getb("operator")? {
        flags |= RT_OPERATOR;
    }
    Ok(flags)
}

/// Get the number of parameters which takes into
/// account the implicit this and wide parameters.
pub fn num_params(ns: &Namespace, m: SlotRef) -> i32 {
    let params = ns.s(m).param_types();
    let mut num_params = 0;
    for p in params {
        num_params += if ns.t(p).is_wide() { 2 } else { 1 };
    }
    if !ns.s(m).is_static() {
        num_params += 1;
    }
    num_params
}

/// Map a literal object to its code representation:
///   - null
///   - Boolean
///   - Integer
///   - Long
///   - Float
///   - Double
///   - String
///   - Buf
///   - Type
///   - Slot
///   - Object[]
pub fn to_code_string(ns: &Namespace, v: &LiteralValue) -> Result<String, Exception> {
    Ok(match v {
        LiteralValue::Null => return Err(Exception::illegal_state("Unexpected null value")),
        LiteralValue::Bool(b) => b.to_string(),
        LiteralValue::Int(i) => i.to_string(),
        LiteralValue::Long(l) => {
            if *l == i64::MIN {
                "0x8000_0000_0000_0000L".to_string()
            } else {
                format!("{}L", l)
            }
        }
        LiteralValue::Float(f) => format!("{}F", sedona::env::float_format(*f)),
        LiteralValue::Double(d) => format!("{}D", sedona::env::double_format(*d)),
        LiteralValue::Str(s) => format!("\"{}\"", text_util::to_literal(s)?),
        LiteralValue::Buf(b) => b.to_string(),
        LiteralValue::Type(t) => ns.t(*t).qname(),
        LiteralValue::Slot(s) => ns.s(*s).qname().to_string(),
        LiteralValue::Array(array) => {
            if array.is_empty() {
                return Ok("{,}".to_string());
            }
            let mut s = String::from("{");
            for (i, item) in array.iter().enumerate() {
                if i > 0 {
                    s.push(',');
                }
                s.push_str(&to_code_string(ns, item)?);
            }
            s.push('}');
            s
        }
        LiteralValue::Expr(_) => {
            return Err(Exception::illegal_state("Unexpected literal type: sedonac.ast.Expr$Literal"))
        }
    })
}

/// Get the value as a code string, but make it safe such that it
/// guaranteed no exception is thrown (for code reporting).
pub fn to_code_string_safe(ns: &Namespace, v: &LiteralValue) -> String {
    // the original's second try computes String.valueOf(v) and discards it
    to_code_string(ns, v).unwrap_or_else(|_| "???".to_string())
}
