//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   30 Mar 07  Brian Frank  Creation
//

//! Port of `sedonac.gen.ConstPool`.
//!
//! Output order matters (it is the image layout):
//! * ints, longs, floats, doubles, strings and bufs are written sorted by their Java
//!   `compareTo` (`Float.compareTo` / `Double.compareTo` order NaN last and -0.0 before
//!   0.0; `String.compareTo` compares UTF-16 units; `Buf.compareTo` compares `toString()`);
//! * qname types and qname slots are written in Java `HashMap` order of their qname
//!   (`sedona::util::java_hash_map::JavaHashMap`);
//! * arrays are written in Java `HashMap` order of `IrArray`, whose `hashCode` is
//!   `of.name().hashCode() ^ array.length` and whose `equals` compares the element type and
//!   the values: that needs a Java-ordered map with an explicit hash, which this module
//!   must provide (the `sedona` crate's map only takes `String` keys).
//!
//! Each pool entry is `IrAddressable`; refer to them with `AddrRef::Const(i)` where `i`
//! indexes [`ConstPool::entries`].  The lookup maps hold entry indices, with the Java key
//! semantics:
//! * `Float` / `Double` keys compare by `floatToIntBits` / `doubleToLongBits` (one NaN,
//!   `-0.0` distinct from `0.0`): key the maps by those bits
//!   (`crate::ast::expr::{float_to_int_bits, double_to_long_bits}`);
//! * `Buf` keys use `Buf.equals` (`sedona::Buf: PartialEq`);
//! * `IrArray` keys: hash `of.name().hashCode() ^ array.length`, equal when
//!   `of.equals(x.of)` (`type_util::equals`) and `Arrays.equals(array, x.array)`
//!   (`LiteralValue::java_equals` element-wise); [`crate::util::java_map::JavaMap`] gives
//!   the Java iteration order `arrays()` writes them in;
//! * qname types / slots are keyed by qname `String` in `JavaHashMap`, iterated in that
//!   order by `qnameTypes()` / `qnameSlots()`.
//!
//! Entries are never removed: when `ImageGen.ops()` redoes a method for far jumps it rolls
//! back only the backpatch list (`backpatch = origBackpatch`); pool entries created in the
//! abandoned pass stay in the pool (and are written), in Rust too.

use super::image_gen::{block_align, block_index, java_rem};
use crate::ast::expr::{double_to_long_bits, float_to_int_bits};
use crate::ast::{ExprId, LiteralValue};
use crate::namespace::type_ref::{BYTE_ID, DOUBLE_ID, FLOAT_ID, INT_ID, LONG_ID, SHORT_ID};
use crate::namespace::{illegal_state, throw, type_util, Namespace, SlotRef, TypeRef};
use crate::util::java_map::JavaMap;
use sedona::util::java;
use sedona::util::java_hash_map::JavaHashMap;
use sedona::Buf;
use std::collections::HashMap;

/// One addressable constant (`IrInt`, `IrLong`, `IrFloat`, `IrDouble`, `IrStr`, `IrBuf`,
/// `IrArray`, `IrQnameType`, `IrQnameSlot`).
#[derive(Debug, Clone)]
pub enum ConstEntry {
    Int { val: i32 },
    Long { val: i64 },
    Float { val: f32 },
    Double { val: f64 },
    Str { val: String },
    Buf { val: Buf },
    Array { of: TypeRef, array: Vec<LiteralValue> },
    /// `kitName` / `typeName` are `Str` entries
    QnameType { kit_name: u32, type_name: u32 },
    /// `qnameType` is a `QnameType` entry, `slotName` a `Str` entry
    QnameSlot { qname_type: u32, slot_name: u32 },
}

/// A pool entry and its block index.
#[derive(Debug, Clone)]
pub struct ConstSlot {
    pub entry: ConstEntry,
    pub block_index: i32,
}

/// ConstPool manages the pool of addressable constants:
///   - string literals
///   - time literals
///   - type qnames (references string literals)
///   - slot qnames (references type qname and string literals)
#[derive(Debug, Clone, Default)]
pub struct ConstPool {
    /// every entry, in creation order; `AddrRef::Const(i)` is `entries[i]`
    pub entries: Vec<ConstSlot>,

    // lookup maps: value -> index into `entries` (the Java `HashMap`s)
    /// `ints` (written sorted, so a std map is fine)
    pub ints: HashMap<i32, u32>,
    /// `longs` (written sorted)
    pub longs: HashMap<i64, u32>,
    /// `floats`, keyed by `floatToIntBits` (written sorted by `Float.compareTo`)
    pub floats: HashMap<u32, u32>,
    /// `doubles`, keyed by `doubleToLongBits` (written sorted by `Double.compareTo`)
    pub doubles: HashMap<u64, u32>,
    /// `strings` (written sorted by `String.compareTo`)
    pub strings: HashMap<String, u32>,
    /// `bufs` (written sorted by `Buf.compareTo`); looked up with `Buf.equals`
    pub bufs: Vec<(Buf, u32)>,
    /// `arrays`: `IrArray` keys (an `Array` entry) in Java `HashMap` order; the key is the
    /// entry index, compared through the entry's `of` / `array`; the value is the key
    /// itself (`arrays.put(key, key)`)
    pub arrays: JavaMap<u32, u32>,
    /// `qnameTypes`: type qname -> `QnameType` entry, in Java `HashMap` order
    pub qname_types: JavaHashMap<u32>,
    /// `qnameSlots`: slot qname -> `QnameSlot` entry, in Java `HashMap` order
    pub qname_slots: JavaHashMap<u32>,
}

impl ConstPool {
    /// `new ConstPool(parent)`
    pub fn new() -> ConstPool {
        ConstPool::default()
    }

    fn add(&mut self, entry: ConstEntry) -> u32 {
        let i = self.entries.len() as u32;
        self.entries.push(ConstSlot { entry, block_index: 0 });
        i
    }

    /// The block index of entry `i` (`getBlockIndex()`).
    pub fn block_index_of(&self, i: u32) -> i32 {
        self.entries[i as usize].block_index
    }

    /// `setBlockIndex(ix)` of entry `i`.
    pub fn set_block_index_of(&mut self, i: u32, ix: i32) {
        self.entries[i as usize].block_index = ix;
    }

    fn str_block_index(&self, i: u32) -> i32 {
        self.block_index_of(i)
    }

    ////////////////////////////////////////////////////////////////
    // Integers
    ////////////////////////////////////////////////////////////////

    /// `toInt(v)`
    pub fn to_int(&mut self, v: i32) -> u32 {
        if let Some(x) = self.ints.get(&v) {
            return *x;
        }
        let x = self.add(ConstEntry::Int { val: v });
        self.ints.insert(v, x);
        x
    }

    /// `ints()`
    pub fn write_ints(&mut self, code: &mut Buf, block_size: i32) {
        // pad to 4 bytes to align 32-bit values
        code.align(4);

        // sanity check to ensure we are both aligned on a
        // block index and on an 4-byte boundary
        if java_rem(code.size as i32, block_size) != 0 || code.size % 4 != 0 {
            illegal_state();
        }

        let mut keys: Vec<i32> = self.ints.keys().copied().collect();
        keys.sort();
        for k in keys {
            let x = self.ints[&k];
            self.set_block_index_of(x, block_index(code, block_size));
            code.i4(k);
            block_align(code, block_size);
        }
    }

    ////////////////////////////////////////////////////////////////
    // Longs
    ////////////////////////////////////////////////////////////////

    /// `toLong(v)`
    pub fn to_long(&mut self, v: i64) -> u32 {
        if let Some(x) = self.longs.get(&v) {
            return *x;
        }
        let x = self.add(ConstEntry::Long { val: v });
        self.longs.insert(v, x);
        x
    }

    /// `longs()`
    pub fn write_longs(&mut self, code: &mut Buf, block_size: i32) {
        // pad to 8 bytes to align 64-bit values
        code.align(8);

        // sanity check to ensure we are both aligned on a
        // block index and on an 8-byte boundary
        if java_rem(code.size as i32, block_size) != 0 || code.size % 8 != 0 {
            illegal_state();
        }

        let mut keys: Vec<i64> = self.longs.keys().copied().collect();
        keys.sort();
        for k in keys {
            let x = self.longs[&k];
            self.set_block_index_of(x, block_index(code, block_size));
            code.i8(k);
            block_align(code, block_size);
        }
    }

    ////////////////////////////////////////////////////////////////
    // Floats
    ////////////////////////////////////////////////////////////////

    /// `toFloat(v)`: `Float` keys compare by `floatToIntBits`.
    pub fn to_float(&mut self, v: f32) -> u32 {
        let bits = float_to_int_bits(v);
        if let Some(x) = self.floats.get(&bits) {
            return *x;
        }
        let x = self.add(ConstEntry::Float { val: v });
        self.floats.insert(bits, x);
        x
    }

    /// `floats()`
    pub fn write_floats(&mut self, code: &mut Buf, block_size: i32) {
        // pad to 4 bytes to align 32-bit floats
        code.align(4);

        // sanity check to ensure we are both aligned on a
        // block index and on an 4-byte boundary
        if java_rem(code.size as i32, block_size) != 0 || code.size % 4 != 0 {
            illegal_state();
        }

        // Arrays.sort(Float[]): Float.compareTo
        let mut keys: Vec<(f32, u32)> = self.floats.values().map(|x| (self.float_val(*x), *x)).collect();
        keys.sort_by(|a, b| java_float_compare(a.0, b.0));
        for (val, x) in keys {
            self.set_block_index_of(x, block_index(code, block_size));
            code.f4(val);
            block_align(code, block_size);
        }
    }

    fn float_val(&self, x: u32) -> f32 {
        match self.entries[x as usize].entry {
            ConstEntry::Float { val } => val,
            _ => unreachable!(),
        }
    }

    ////////////////////////////////////////////////////////////////
    // Doubles
    ////////////////////////////////////////////////////////////////

    /// `toDouble(v)`: `Double` keys compare by `doubleToLongBits`.
    pub fn to_double(&mut self, v: f64) -> u32 {
        let bits = double_to_long_bits(v);
        if let Some(x) = self.doubles.get(&bits) {
            return *x;
        }
        let x = self.add(ConstEntry::Double { val: v });
        self.doubles.insert(bits, x);
        x
    }

    /// `doubles()`
    pub fn write_doubles(&mut self, code: &mut Buf, block_size: i32, arm_double: bool) {
        // pad to 8 bytes to align 64-bit doubles
        code.align(8);

        // sanity check to ensure we are both aligned on a
        // block index and on an 8-byte boundary
        if java_rem(code.size as i32, block_size) != 0 || code.size % 8 != 0 {
            illegal_state();
        }

        // Arrays.sort(Double[]): Double.compareTo
        let mut keys: Vec<(f64, u32)> = self.doubles.values().map(|x| (self.double_val(*x), *x)).collect();
        keys.sort_by(|a, b| java_double_compare(a.0, b.0));
        for (val, x) in keys {
            self.set_block_index_of(x, block_index(code, block_size));
            write_double(code, val, arm_double);
            block_align(code, block_size);
        }
    }

    fn double_val(&self, x: u32) -> f64 {
        match self.entries[x as usize].entry {
            ConstEntry::Double { val } => val,
            _ => unreachable!(),
        }
    }

    ////////////////////////////////////////////////////////////////
    // Strings
    ////////////////////////////////////////////////////////////////

    /// `string(val)`
    pub fn string(&mut self, val: &str) -> u32 {
        if let Some(x) = self.strings.get(val) {
            return *x;
        }
        let x = self.add(ConstEntry::Str { val: val.to_string() });
        self.strings.insert(val.to_string(), x);
        x
    }

    /// `strings()`.  `Err(msg)` is the original's `throw err(msg)` (no location).
    pub fn write_strings(&mut self, code: &mut Buf, block_size: i32) -> Result<(), String> {
        let mut keys: Vec<&String> = self.strings.keys().collect();
        keys.sort_by(|a, b| java::compare_to(a, b));
        let keys: Vec<(String, u32)> = keys.into_iter().map(|k| (k.clone(), self.strings[k])).collect();
        for (val, x) in keys {
            self.set_block_index_of(x, block_index(code, block_size));
            write_str_literal(code, block_size, &val)?;
        }
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // Bufs
    ////////////////////////////////////////////////////////////////

    /// `buf(val)`: looked up with `Buf.equals`.
    pub fn buf(&mut self, val: &Buf) -> u32 {
        if let Some((_, x)) = self.bufs.iter().find(|(b, _)| b == val) {
            return *x;
        }
        let x = self.add(ConstEntry::Buf { val: val.clone() });
        self.bufs.push((val.clone(), x));
        x
    }

    /// `bufs()`
    pub fn write_bufs(&mut self, code: &mut Buf, block_size: i32) {
        // pad to 2 bytes to align 16-bit size fields
        code.align(2);

        // sanity check to ensure we are both aligned on a
        // block index and on an 2-byte boundary
        if java_rem(code.size as i32, block_size) != 0 || code.size % 2 != 0 {
            illegal_state();
        }

        // Arrays.sort(Buf[]): Buf.compareTo (consistent, so a stable sort is exact)
        let mut keys = self.bufs.clone();
        keys.sort_by(|a, b| a.0.compare_to(&b.0));
        for (val, x) in keys {
            self.set_block_index_of(x, block_index(code, block_size));
            code.u2(val.size as i32);
            code.u2(val.size as i32);
            code.append(&val);
            code.align(2); // leave padding
            block_align(code, block_size);
        }
    }

    ////////////////////////////////////////////////////////////////
    // Arrays
    ////////////////////////////////////////////////////////////////

    /// `array(literal)`: the `IrArray` key of the literal's element type and values.
    pub fn array(&mut self, ns: &Namespace, literal: ExprId) -> u32 {
        let e = ns.ast.expr(literal);
        let ty = e.ty.unwrap_or_else(|| throw("java.lang.NullPointerException", "literal.type"));
        let of = ns.t(ty).array_of();
        let array = e.as_array().to_vec();
        let hash = java::string_hash_code(ns.t(of).name()) ^ array.len() as i32;

        let entries = &self.entries;
        let eq = |k: &u32| match &entries[*k as usize].entry {
            ConstEntry::Array { of: kof, array: karray } => {
                // IrArray.equals: of.equals(x.of) && Arrays.equals(array, x.array)
                type_util::equals(ns, of, *kof) && array.len() == karray.len() && array.iter().zip(karray).all(|(a, b)| a.java_equals(b))
            }
            _ => false,
        };
        if let Some(&x) = self.arrays.get(hash, eq) {
            return x;
        }
        let x = self.add(ConstEntry::Array { of, array });
        self.arrays.put(hash, x, |_| false, x);
        x
    }

    /// `arrays()`.  `Err(msg)` is the original's `throw err(msg)` (no location).
    pub fn write_arrays(&mut self, ns: &Namespace, code: &mut Buf, block_size: i32, arm_double: bool) -> Result<(), String> {
        let arrays: Vec<u32> = self.arrays.values().copied().collect();
        for a in arrays {
            let (of, array) = match &self.entries[a as usize].entry {
                ConstEntry::Array { of, array } => (*of, array.clone()),
                _ => unreachable!(),
            };

            // 1. align to nearest block boundary or primitive boundary
            // 2. save block index
            // 3. write array values
            block_align(code, block_size);
            let ofv = ns.t(of);
            if ofv.is_str() {
                // first write the string values and save their block indices
                let mut str_indices = Vec::with_capacity(array.len());
                for v in &array {
                    str_indices.push(block_index(code, block_size));
                    match v {
                        LiteralValue::Str(s) => write_str_literal(code, block_size, s)?,
                        other => throw("java.lang.ClassCastException", format!("{} cannot be cast to java.lang.String", other.java_class_name())),
                    }
                }
                // now write the actual array of block indices
                code.align(2);
                self.set_block_index_of(a, block_index(code, block_size));
                for ix in str_indices {
                    code.u2(ix);
                }
            } else {
                let id = ofv.id();
                let cce = |v: &LiteralValue, to: &str| -> ! { throw("java.lang.ClassCastException", format!("{} cannot be cast to {}", v.java_class_name(), to)) };
                if id == BYTE_ID {
                    self.set_block_index_of(a, block_index(code, block_size));
                    for v in &array {
                        match v {
                            LiteralValue::Int(i) => code.u1(*i),
                            v => cce(v, "java.lang.Integer"),
                        }
                    }
                } else if id == SHORT_ID {
                    code.align(2);
                    self.set_block_index_of(a, block_index(code, block_size));
                    for v in &array {
                        match v {
                            LiteralValue::Int(i) => code.u2(*i),
                            v => cce(v, "java.lang.Integer"),
                        }
                    }
                } else if id == INT_ID {
                    code.align(4);
                    self.set_block_index_of(a, block_index(code, block_size));
                    for v in &array {
                        match v {
                            LiteralValue::Int(i) => code.i4(*i),
                            v => cce(v, "java.lang.Integer"),
                        }
                    }
                } else if id == LONG_ID {
                    code.align(8);
                    self.set_block_index_of(a, block_index(code, block_size));
                    for v in &array {
                        match v {
                            LiteralValue::Long(i) => code.i8(*i),
                            v => cce(v, "java.lang.Long"),
                        }
                    }
                } else if id == FLOAT_ID {
                    code.align(4);
                    self.set_block_index_of(a, block_index(code, block_size));
                    for v in &array {
                        match v {
                            LiteralValue::Float(f) => code.f4(*f),
                            v => cce(v, "java.lang.Float"),
                        }
                    }
                } else if id == DOUBLE_ID {
                    code.align(8);
                    self.set_block_index_of(a, block_index(code, block_size));
                    for v in &array {
                        match v {
                            LiteralValue::Double(d) => write_double(code, *d, arm_double),
                            v => cce(v, "java.lang.Double"),
                        }
                    }
                } else {
                    throw("java.lang.IllegalStateException", format!("array literal: {}", ofv));
                }
            }
        }
        block_align(code, block_size);
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // QnameType
    ////////////////////////////////////////////////////////////////

    /// `qnameType(type)`
    pub fn qname_type(&mut self, ns: &Namespace, t: TypeRef) -> u32 {
        let qname = ns.t(t).qname();
        if let Some(x) = self.qname_types.get(&qname) {
            return *x;
        }
        let kit_name = match ns.t(t).kit() {
            Some(k) => ns.k(k).name().to_string(),
            None => throw("java.lang.NullPointerException", "type.kit()"),
        };
        let kit_name = self.string(&kit_name);
        let type_name = self.string(ns.t(t).name());
        let x = self.add(ConstEntry::QnameType { kit_name, type_name });
        self.qname_types.put(&qname, x);
        x
    }

    /// `qnameTypes()`
    pub fn write_qname_types(&mut self, code: &mut Buf, block_size: i32) {
        code.align(2);
        let values: Vec<u32> = self.qname_types.iter().map(|(_, v)| *v).collect();
        for t in values {
            self.set_block_index_of(t, block_index(code, block_size));
            let (kit_name, type_name) = match self.entries[t as usize].entry {
                ConstEntry::QnameType { kit_name, type_name } => (kit_name, type_name),
                _ => unreachable!(),
            };

            if self.str_block_index(kit_name) <= 0 {
                illegal_state();
            }

            code.u2(self.str_block_index(kit_name));
            code.u2(self.str_block_index(type_name));
            block_align(code, block_size);
        }
    }

    ////////////////////////////////////////////////////////////////
    // QnameSlot
    ////////////////////////////////////////////////////////////////

    /// `qnameSlot(slot)`
    pub fn qname_slot(&mut self, ns: &Namespace, slot: SlotRef) -> u32 {
        let qname = ns.s(slot).qname().to_string();
        if let Some(x) = self.qname_slots.get(&qname) {
            return *x;
        }
        let qname_type = self.qname_type(ns, ns.s(slot).parent());
        let slot_name = self.string(ns.s(slot).name());
        let x = self.add(ConstEntry::QnameSlot { qname_type, slot_name });
        self.qname_slots.put(&qname, x);
        x
    }

    /// `qnameSlots()`
    pub fn write_qname_slots(&mut self, code: &mut Buf, block_size: i32) {
        code.align(2);
        let values: Vec<u32> = self.qname_slots.iter().map(|(_, v)| *v).collect();
        for s in values {
            self.set_block_index_of(s, block_index(code, block_size));
            let (qname_type, slot_name) = match self.entries[s as usize].entry {
                ConstEntry::QnameSlot { qname_type, slot_name } => (qname_type, slot_name),
                _ => unreachable!(),
            };

            if self.block_index_of(qname_type) <= 0 || self.block_index_of(slot_name) <= 0 {
                illegal_state();
            }

            code.u2(self.block_index_of(qname_type));
            code.u2(self.block_index_of(slot_name));
            block_align(code, block_size);
        }
    }
}

/// `writeStrLiteral(code, val)`: Latin-1 bytes plus a null terminator, then block align.
fn write_str_literal(code: &mut Buf, block_size: i32, val: &str) -> Result<(), String> {
    for ch in val.encode_utf16() {
        if ch > 0xff {
            return Err(format!("Invalid string literal: {}", val));
        }
        code.u1(ch as i32);
    }
    code.u1(0); // null terminator
    block_align(code, block_size);
    Ok(())
}

/// A double, in ARM layout (byte level little endian, 32-bit word level big endian) if
/// requested.
fn write_double(code: &mut Buf, val: f64, arm_double: bool) {
    if arm_double {
        // ARM chips layout 64-bit doubles with byte level
        // little endian and 32-bit word level big endian
        let bits = double_to_long_bits(val) as i64;
        code.i4(((bits >> 32) & 0xffff_ffff) as i32);
        code.i4((bits & 0xffff_ffff) as i32);
    } else {
        code.f8(val);
    }
}

/// `Float.compare`: by `floatToIntBits` order for NaN / signed zeros.
fn java_float_compare(a: f32, b: f32) -> std::cmp::Ordering {
    if a < b {
        return std::cmp::Ordering::Less;
    }
    if a > b {
        return std::cmp::Ordering::Greater;
    }
    let (x, y) = (float_to_int_bits(a) as i32, float_to_int_bits(b) as i32);
    x.cmp(&y)
}

/// `Double.compare`
fn java_double_compare(a: f64, b: f64) -> std::cmp::Ordering {
    if a < b {
        return std::cmp::Ordering::Less;
    }
    if a > b {
        return std::cmp::Ordering::Greater;
    }
    let (x, y) = (double_to_long_bits(a) as i64, double_to_long_bits(b) as i64);
    x.cmp(&y)
}
