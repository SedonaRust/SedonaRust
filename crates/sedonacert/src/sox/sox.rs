//
// Copyright (c) 2009 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   16 Jun 09  Brian Frank  Creation
//

//! Port of `sedonacert.sox.Sox`: the bundle for sox protocol tests.
//!
//! Also holds the `sedona.Component` / `sedona.Schema` conveniences the tests call on a
//! `SoxComponent` (`x.slot("i")`, `x.getInt("b")`, `schema.type(qname)`, ...), each
//! failing like the Java call would (`null` -> `NullPointerException`).

use super::{
    sox_add::SoxAdd, sox_delete::SoxDelete, sox_invoke::SoxInvoke, sox_links::SoxLinks, sox_login::SoxLogin, sox_query::SoxQuery,
    sox_read_write::SoxReadWrite, sox_rename::SoxRename, sox_reorder::SoxReorder, sox_subscribe::SoxSubscribe, sox_update::SoxUpdate,
};
use crate::bundle::Bundle;
use crate::runner::Runner;
use crate::test::Test;
use crate::throwable::{non_null, Comp, Result};
use sedona::{Buf, Component, Link, Schema, Slot, Type, Value};
use sedona_sox::sox::SoxComponent;

/// The fields of the bundle class.
#[derive(Debug, Clone)]
pub struct SoxFields {
    /// The id of the `SoxCert` component `SoxAdd` created (`-1` until then).
    pub sox_cert_id: i32,
}

/// The `sox` bundle.
pub type Sox = Bundle<SoxFields>;

/// `new Sox(runner)`
pub fn new() -> Sox {
    Bundle::new(
        "sox",
        vec![
            Box::new(SoxLogin),
            Box::new(SoxAdd),
            Box::new(SoxReadWrite),
            Box::new(SoxInvoke),
            Box::new(SoxLinks),
            Box::new(SoxUpdate),
            Box::new(SoxSubscribe),
            Box::new(SoxRename),
            Box::new(SoxReorder),
            Box::new(SoxDelete),
            Box::new(SoxQuery),
        ],
        SoxFields { sox_cert_id: -1 },
    )
}

impl SoxFields {
    /// `soxCertComp()`
    pub fn sox_cert_comp(&self, runner: &Runner) -> Result<Comp> {
        if self.sox_cert_id <= 0 {
            return Err(Test::fail_msg("Cannot if SoxAdd fails"));
        }
        non_null(runner.sox()?.load(self.sox_cert_id)?)
    }
}

////////////////////////////////////////////////////////////////
// Component / Schema conveniences
////////////////////////////////////////////////////////////////

/// The sox component's `CONFIG|RUNTIME|LINKS|TREE` masks.
pub const TREE: i32 = SoxComponent::TREE;
pub const CONFIG: i32 = SoxComponent::CONFIG;
pub const RUNTIME: i32 = SoxComponent::RUNTIME;
pub const LINKS: i32 = SoxComponent::LINKS;

/// `comp.slot(name)` where the result is dereferenced.
pub fn slot(comp: &SoxComponent, name: &str) -> Result<Slot> {
    non_null(comp.type_().slot_named(name))
}

/// `schema.type(qname)` (`null` if not found).
pub fn schema_type(schema: &Schema, qname: &str) -> Result<Option<Type>> {
    Ok(schema.type_named(qname)?)
}

/// `schema.type(qname)` where the result is dereferenced.
pub fn schema_type_nn(schema: &Schema, qname: &str) -> Result<Type> {
    non_null(schema_type(schema, qname)?)
}

/// `comp.get(name)`: `get(slot(name, true))`, which is `null` when the client holds no
/// value for the slot (`verifyEq(Object, Object)` then reports `null != ...`).
pub fn get(comp: &SoxComponent, name: &str) -> Result<Option<Value>> {
    let state = comp.lock();
    let slot = state.slot_checked(name)?;
    Ok(state.get(&slot).cloned())
}

/// `((Buf)comp.get(name))`, dereferenced
pub fn get_buf(comp: &SoxComponent, name: &str) -> Result<Buf> {
    Ok(non_null(get(comp, name)?)?.as_buf()?.clone())
}

/// `comp.getBool(name)`
pub fn get_bool(comp: &SoxComponent, name: &str) -> Result<bool> {
    Ok(comp.lock().get_bool_named(name)?)
}

/// `comp.getInt(name)`
pub fn get_int(comp: &SoxComponent, name: &str) -> Result<i32> {
    Ok(comp.lock().get_int_named(name)?)
}

/// `comp.getLong(name)`
pub fn get_long(comp: &SoxComponent, name: &str) -> Result<i64> {
    Ok(comp.lock().get_long_named(name)?)
}

/// `comp.getFloat(name)`
pub fn get_float(comp: &SoxComponent, name: &str) -> Result<f32> {
    Ok(comp.lock().get_float_named(name)?)
}

/// `comp.getDouble(name)`
pub fn get_double(comp: &SoxComponent, name: &str) -> Result<f64> {
    Ok(comp.lock().get_double_named(name)?)
}

/// `new Link(from, from.slot(fromSlot), to, to.slot(toSlot))`
pub fn link(from: &SoxComponent, from_slot: &str, to: &SoxComponent, to_slot: &str) -> Result<Link> {
    let fs = slot(from, from_slot)?;
    let ts = slot(to, to_slot)?;
    Ok(Link::new(from.id(), fs.id, to.id(), ts.id))
}

/// `Byte.make(val)`
pub fn byte(val: i32) -> Result<Value> {
    Ok(Value::byte(val)?)
}

/// `Short.make(val)`
pub fn short(val: i32) -> Result<Value> {
    Ok(Value::short(val)?)
}

/// `new Buf(bytes)`
pub fn buf(bytes: &[u8]) -> Value {
    Value::Buf(Buf::from_bytes(bytes.to_vec()))
}

/// `new Value[] {Int.make(0xf), Bool.make(false), Byte.make(b)}`: the config values of a
/// new `SoxCert` (meta, z, b).
pub fn cert_values(b: i32) -> Result<Vec<Value>> {
    Ok(vec![Value::int(0xf), Value::bool(false), byte(b)?])
}

/// `array[i]` with Java's int index (out of bounds -> `ArrayIndexOutOfBoundsException`).
pub fn at<T: Clone>(array: &[T], i: i32) -> Result<T> {
    if i < 0 {
        return Err(crate::throwable::Throwable::new(
            "java.lang.ArrayIndexOutOfBoundsException",
            Some(&format!("Index {} out of bounds for length {}", i, array.len())),
        ));
    }
    crate::throwable::index(array, i as usize)
}

/// `array.length`
pub fn len<T>(array: &[T]) -> i32 {
    array.len() as i32
}
