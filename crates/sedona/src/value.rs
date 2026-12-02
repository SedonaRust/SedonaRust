//! Port of `sedona.Value` and its subclasses `Bool`, `Byte`, `Short`, `Int`, `Long`,
//! `Float`, `Double`, `Str` (and `Buf`, which lives in [`crate::buf`]).
//!
//! The original is an abstract class with one subclass per kind of value; here it is one
//! enum.  `Value` is the Java representation of a Sedona Obj or primitive which can be
//! used as the value of a slot.  Values are immutable (except `Buf`, which should be
//! treated as immutable).
//!
//! | Java                                   | Rust                                        |
//! |----------------------------------------|---------------------------------------------|
//! | `Bool.TRUE` / `FALSE` / `NULL`         | `Value::Bool(Bool::True / False / Null)`    |
//! | `Byte.make(i)` / `Short.make(i)`       | [`Value::byte`] / [`Value::short`] (range checked) |
//! | `Int.make(i)` / `Long.make(l)`         | `Value::Int(i)` / `Value::Long(l)`          |
//! | `Float.make(f)` / `Double.make(d)`     | [`Value::float`] / [`Value::double`]        |
//! | `Float.NULL` / `Double.NULL`           | `Value::float(f32::NAN)` / `Value::double(f64::NAN)` |
//! | `Str.make(s)`                          | [`Value::str`]                              |
//! | `new Buf(..)`                          | `Value::Buf(buf)`                           |
//! | `v.decodeString(s)` / `v.decodeBinary(in)` (an instance decodes a new value of its own type) | [`Value::decode_string`] / [`Value::decode_binary`], or by type id: [`Value::decode_string_as`] / [`Value::decode_binary_as`] |
//! | `equals` / `hashCode` / `toString`     | `PartialEq` / [`Value::hash_code`] / `Display` |
//! | a `null` value                         | `Option<Value>::None`                       |
//!
//! `Float.make` and `Double.make` map every zero to `+0.0` and every NaN to the one null
//! value.  `Value::Float(-0.0)` can be written directly in Rust; every operation here
//! treats it as the original would after `make` (see [`Value::float`]).
//!
//! `Str.encodeString()` throws for control characters other than `\0 \n \r \t`
//! (`TextUtil.toLiteral`), so [`Value::encode_string`] returns a `Result`.  `Display`
//! cannot fail and prints such a string with the control characters as they are.

use crate::buf::Buf;
use crate::constants::*;
use crate::env;
use crate::util::java;
use crate::util::text_util;
use crate::util::{Exception, Result};
use std::fmt;
use std::io;

/// `sedona.Bool`: a true or false condition, or the special null value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Bool {
    False,
    True,
    /// `Bool.NULL`.  Its `val` is true.
    Null,
}

impl Bool {
    /// `Bool.make(val)`
    pub fn make(val: bool) -> Bool {
        if val {
            Bool::True
        } else {
            Bool::False
        }
    }

    /// The `val` field: `Bool.NULL.val` is true.
    pub fn val(self) -> bool {
        self != Bool::False
    }

    pub fn is_null(self) -> bool {
        self == Bool::Null
    }
}

impl From<bool> for Bool {
    fn from(val: bool) -> Bool {
        Bool::make(val)
    }
}

/// See the module documentation.
#[derive(Debug, Clone)]
pub enum Value {
    /// `sedona.Bool`
    Bool(Bool),
    /// `sedona.Byte`: an unsigned 8-bit value.
    Byte(u8),
    /// `sedona.Short`: an unsigned 16-bit value.
    Short(u16),
    /// `sedona.Int`: a signed 32 bit integer value.
    Int(i32),
    /// `sedona.Long`: a signed 64 bit integer value.
    Long(i64),
    /// `sedona.Float`: a 32-bit float value; NaN is the null value.
    Float(f32),
    /// `sedona.Double`: a 64-bit float value; NaN is the null value.
    Double(f64),
    /// `sedona.Buf`
    Buf(Buf),
    /// `sedona.Str`: a null terminated ASCII string.
    Str(String),
}

fn norm_f32(v: f32) -> f32 {
    if v == 0.0 {
        0.0
    } else if v.is_nan() {
        f32::NAN
    } else {
        v
    }
}

fn norm_f64(v: f64) -> f64 {
    if v == 0.0 {
        0.0
    } else if v.is_nan() {
        f64::NAN
    } else {
        v
    }
}

/// The exception of a failed `Buf` read: an `EOFException` has no message in the original.
pub(crate) fn io_ex(e: io::Error) -> Exception {
    if e.kind() == io::ErrorKind::UnexpectedEof {
        Exception::eof()
    } else {
        Exception::from(e)
    }
}

impl Value {
    ////////////////////////////////////////////////////////////////
    // Construction
    ////////////////////////////////////////////////////////////////

    pub const TRUE: Value = Value::Bool(Bool::True);
    pub const FALSE: Value = Value::Bool(Bool::False);
    /// `Bool.NULL`
    pub const NULL_BOOL: Value = Value::Bool(Bool::Null);

    /// `Bool.make(val)`
    pub fn bool(val: bool) -> Value {
        Value::Bool(Bool::make(val))
    }

    /// `Byte.make(val)`: fails with `IllegalArgumentException` outside `[0-255]`.
    pub fn byte(val: i32) -> Result<Value> {
        if !(0..=255).contains(&val) {
            return Err(Exception::illegal_argument(format!("Valid Byte range [0-255]: val = {}", val)));
        }
        Ok(Value::Byte(val as u8))
    }

    /// `Short.make(val)`: fails with `IllegalArgumentException` outside `[0-65535]`.
    pub fn short(val: i32) -> Result<Value> {
        if !(0..=65535).contains(&val) {
            return Err(Exception::illegal_argument(format!("Valid Short range [0-65535]: val = {}", val)));
        }
        Ok(Value::Short(val as u16))
    }

    /// `Int.make(val)`
    pub fn int(val: i32) -> Value {
        Value::Int(val)
    }

    /// `Long.make(val)`
    pub fn long(val: i64) -> Value {
        Value::Long(val)
    }

    /// `Float.make(val)`: any zero is `Float.ZERO` (`+0.0`), any NaN is `Float.NULL`.
    pub fn float(val: f32) -> Value {
        Value::Float(norm_f32(val))
    }

    /// `Double.make(val)`: any zero is `Double.ZERO` (`+0.0`), any NaN is `Double.NULL`.
    pub fn double(val: f64) -> Value {
        Value::Double(norm_f64(val))
    }

    /// `Str.make(val)`
    pub fn str(val: impl Into<String>) -> Value {
        Value::Str(val.into())
    }

    /// Given a sys type id, return the default Value instance.
    pub fn default_for_type(type_id: i32) -> Result<Value> {
        Ok(match type_id {
            BOOL_ID => Value::FALSE,
            BYTE_ID => Value::Byte(0),
            SHORT_ID => Value::Short(0),
            INT_ID => Value::Int(0),
            LONG_ID => Value::Long(0),
            FLOAT_ID => Value::Float(0.0),
            DOUBLE_ID => Value::Double(0.0),
            BUF_ID => Value::Buf(Buf::new()),
            STR_ID => Value::Str(String::new()),
            _ => return Err(Exception::illegal_state(format!("Value.defaultForType({})", type_id))),
        })
    }

    ////////////////////////////////////////////////////////////////
    // Identity
    ////////////////////////////////////////////////////////////////

    /// Get the type id.
    pub fn type_id(&self) -> i32 {
        match self {
            Value::Bool(_) => BOOL_ID,
            Value::Byte(_) => BYTE_ID,
            Value::Short(_) => SHORT_ID,
            Value::Int(_) => INT_ID,
            Value::Long(_) => LONG_ID,
            Value::Float(_) => FLOAT_ID,
            Value::Double(_) => DOUBLE_ID,
            Value::Buf(_) => BUF_ID,
            Value::Str(_) => STR_ID,
        }
    }

    /// Is this the special value which represents null.
    pub fn is_null(&self) -> bool {
        match self {
            Value::Bool(b) => b.is_null(),
            Value::Float(f) => f.is_nan(),
            Value::Double(d) => d.is_nan(),
            _ => false,
        }
    }

    /// Return the hash code (the original's `hashCode()`).
    pub fn hash_code(&self) -> i32 {
        match self {
            Value::Bool(b) => java::string_hash_code(bool_str(*b)),
            Value::Byte(v) => *v as i32,
            Value::Short(v) => *v as i32,
            Value::Int(v) => *v,
            Value::Long(v) => (*v ^ ((*v as u64) >> 32) as i64) as i32,
            Value::Float(v) => float_bits(*v) as i32,
            Value::Double(v) => {
                let hash = double_bits(*v);
                (hash ^ (hash >> 32)) as i32
            }
            Value::Buf(b) => b.hash_code(),
            Value::Str(s) => java::string_hash_code(s),
        }
    }

    /// `Str.isAscii()`: are the str contents 7-bit ASCII.  False for other kinds of value.
    pub fn is_ascii(&self) -> bool {
        matches!(self, Value::Str(s) if s.is_ascii())
    }

    ////////////////////////////////////////////////////////////////
    // Typed access (the original's casts and `.val`)
    ////////////////////////////////////////////////////////////////

    fn class_name(&self) -> &'static str {
        match self {
            Value::Bool(_) => "sedona.Bool",
            Value::Byte(_) => "sedona.Byte",
            Value::Short(_) => "sedona.Short",
            Value::Int(_) => "sedona.Int",
            Value::Long(_) => "sedona.Long",
            Value::Float(_) => "sedona.Float",
            Value::Double(_) => "sedona.Double",
            Value::Buf(_) => "sedona.Buf",
            Value::Str(_) => "sedona.Str",
        }
    }

    /// The `ClassCastException` a Java cast of this value to `target` raises.
    pub(crate) fn cast_error(&self, target: &str) -> Exception {
        // the JVM's message for classes loaded from the class path
        let from = self.class_name();
        Exception::new(
            "java.lang.ClassCastException",
            format!(
                "class {from} cannot be cast to class sedona.{target} ({from} and sedona.{target} are in unnamed module of loader 'app')"
            ),
        )
    }

    /// `((Bool)v).val`
    pub fn as_bool(&self) -> Result<bool> {
        match self {
            Value::Bool(b) => Ok(b.val()),
            _ => Err(self.cast_error("Bool")),
        }
    }

    /// `((Byte)v).val`
    pub fn as_byte(&self) -> Result<i32> {
        match self {
            Value::Byte(v) => Ok(*v as i32),
            _ => Err(self.cast_error("Byte")),
        }
    }

    /// `((Short)v).val`
    pub fn as_short(&self) -> Result<i32> {
        match self {
            Value::Short(v) => Ok(*v as i32),
            _ => Err(self.cast_error("Short")),
        }
    }

    /// `((Int)v).val`
    pub fn as_int(&self) -> Result<i32> {
        match self {
            Value::Int(v) => Ok(*v),
            _ => Err(self.cast_error("Int")),
        }
    }

    /// `((Long)v).val`
    pub fn as_long(&self) -> Result<i64> {
        match self {
            Value::Long(v) => Ok(*v),
            _ => Err(self.cast_error("Long")),
        }
    }

    /// `((Float)v).val`
    pub fn as_float(&self) -> Result<f32> {
        match self {
            Value::Float(v) => Ok(norm_f32(*v)),
            _ => Err(self.cast_error("Float")),
        }
    }

    /// `((Double)v).val`
    pub fn as_double(&self) -> Result<f64> {
        match self {
            Value::Double(v) => Ok(norm_f64(*v)),
            _ => Err(self.cast_error("Double")),
        }
    }

    /// `(Buf)v`
    pub fn as_buf(&self) -> Result<&Buf> {
        match self {
            Value::Buf(b) => Ok(b),
            _ => Err(self.cast_error("Buf")),
        }
    }

    /// `((Str)v).val`
    pub fn as_str(&self) -> Result<&str> {
        match self {
            Value::Str(s) => Ok(s),
            _ => Err(self.cast_error("Str")),
        }
    }

    ////////////////////////////////////////////////////////////////
    // IO
    ////////////////////////////////////////////////////////////////

    /// Encode to string.
    pub fn encode_string(&self) -> Result<String> {
        Ok(match self {
            Value::Bool(b) => bool_str(*b).to_string(),
            Value::Byte(v) => v.to_string(),
            Value::Short(v) => v.to_string(),
            Value::Int(v) => v.to_string(),
            Value::Long(v) => v.to_string(),
            Value::Float(v) => {
                if v.is_nan() {
                    "null".to_string()
                } else {
                    env::float_format(norm_f32(*v))
                }
            }
            Value::Double(v) => {
                if v.is_nan() {
                    "null".to_string()
                } else {
                    env::double_format(norm_f64(*v))
                }
            }
            Value::Buf(b) => b.encode_string(),
            Value::Str(s) => text_util::to_literal(s)?,
        })
    }

    /// Decode a new Value of this value's type from its string encoding.
    pub fn decode_string(&self, s: &str) -> Result<Value> {
        Value::decode_string_as(self.type_id(), s)
    }

    /// `Value.defaultForType(typeId).decodeString(s)`
    pub fn decode_string_as(type_id: i32, s: &str) -> Result<Value> {
        match type_id {
            BOOL_ID => match s {
                "true" => Ok(Value::TRUE),
                "false" => Ok(Value::FALSE),
                "null" => Ok(Value::NULL_BOOL),
                "nullbool" => Ok(Value::NULL_BOOL), // TODO obsolete from 1.0.7+
                _ => Err(Exception::illegal_argument(format!("Invalid Bool syntax: {}", s))),
            },
            BYTE_ID => Value::byte(java::decode_int(s)?),
            SHORT_ID => Value::short(java::decode_int(s)?),
            INT_ID => Ok(Value::Int(java::decode_int(s)?)),
            LONG_ID => Ok(Value::Long(java::decode_long(s)?)),
            FLOAT_ID => {
                if s == "null" || s == "nullfloat" {
                    // "nullfloat": TODO obsolete 1.0.7+
                    return Ok(Value::Float(f32::NAN));
                }
                Ok(Value::float(java::parse_float(s)?))
            }
            DOUBLE_ID => {
                if s == "null" {
                    return Ok(Value::Double(f64::NAN));
                }
                Ok(Value::double(java::parse_double(s)?))
            }
            BUF_ID => Ok(Value::Buf(Buf::decode_string(s)?)),
            STR_ID => Ok(Value::Str(text_util::from_literal(s)?)),
            _ => Err(Exception::illegal_state(format!("Value.defaultForType({})", type_id))),
        }
    }

    /// Encode to binary format.
    pub fn encode_binary(&self, out: &mut Buf) {
        match self {
            Value::Bool(Bool::Null) => out.u1(2),
            Value::Bool(b) => out.u1(b.val() as i32),
            Value::Byte(v) => out.u1(*v as i32),
            Value::Short(v) => out.u2(*v as i32),
            Value::Int(v) => out.i4(*v),
            Value::Long(v) => out.i8(*v),
            Value::Float(v) => out.f4(norm_f32(*v)),
            Value::Double(v) => out.f8(norm_f64(*v)),
            Value::Buf(b) => b.encode_binary(out),
            Value::Str(s) => {
                // same as Buf (assume ASCII for now): the low byte of each UTF-16 char
                let units: Vec<u16> = s.encode_utf16().collect();
                out.u2(units.len() as i32 + 1);
                for u in units {
                    out.u1(u as i32);
                }
                out.u1(0);
            }
        }
    }

    /// Decode a new Value of this value's type from binary format.
    pub fn decode_binary(&self, input: &mut Buf) -> Result<Value> {
        Value::decode_binary_as(self.type_id(), input)
    }

    /// `Value.defaultForType(typeId).decodeBinary(in)`
    pub fn decode_binary_as(type_id: i32, input: &mut Buf) -> Result<Value> {
        match type_id {
            BOOL_ID => Ok(match input.read_u1().map_err(io_ex)? {
                2 => Value::NULL_BOOL,
                0 => Value::FALSE,
                _ => Value::TRUE,
            }),
            BYTE_ID => Value::byte(input.read_u1().map_err(io_ex)?),
            SHORT_ID => Value::short(input.read_u2().map_err(io_ex)?),
            INT_ID => Ok(Value::Int(input.read_i4().map_err(io_ex)?)),
            LONG_ID => Ok(Value::Long(input.read_i8().map_err(io_ex)?)),
            FLOAT_ID => Ok(Value::float(input.read_f4().map_err(io_ex)?)),
            DOUBLE_ID => Ok(Value::double(input.read_f8().map_err(io_ex)?)),
            BUF_ID => Ok(Value::Buf(Buf::decode_binary(input).map_err(io_ex)?)),
            STR_ID => {
                let size = input.read_u2().map_err(io_ex)?;
                if size == 0 {
                    return Ok(Value::Str(String::new()));
                }
                let mut s = String::with_capacity(size as usize - 1);
                for _ in 0..size - 1 {
                    s.push(input.read_u1().map_err(io_ex)? as u8 as char);
                }
                if input.read_u1().map_err(io_ex)? != 0 {
                    return Err(Exception::io(format!("Str not null terminated: {}", s)));
                }
                Ok(Value::Str(s))
            }
            _ => Err(Exception::illegal_state(format!("Value.defaultForType({})", type_id))),
        }
    }

    /// Encode to Java/C code string.
    pub fn to_code(&self) -> Result<String> {
        match self {
            Value::Str(s) => Ok(format!("\"{}\"", text_util::to_literal(s)?)),
            _ => self.encode_string(),
        }
    }
}

fn bool_str(b: Bool) -> &'static str {
    match b {
        Bool::Null => "null",
        Bool::True => "true",
        Bool::False => "false",
    }
}

/// `Float.floatToIntBits` after `Float.make`.
fn float_bits(v: f32) -> u32 {
    if v.is_nan() {
        0x7fc0_0000
    } else {
        norm_f32(v).to_bits()
    }
}

/// `Double.doubleToLongBits` after `Double.make`.
fn double_bits(v: f64) -> i64 {
    if v.is_nan() {
        0x7ff8_0000_0000_0000
    } else {
        norm_f64(v).to_bits() as i64
    }
}

impl PartialEq for Value {
    /// The original's `equals`: same kind of value and same content.  Float and Double
    /// nulls (NaN) are equal to each other; `Bool.NULL` is only equal to itself.
    fn eq(&self, other: &Value) -> bool {
        match (self, other) {
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Byte(a), Value::Byte(b)) => a == b,
            (Value::Short(a), Value::Short(b)) => a == b,
            (Value::Int(a), Value::Int(b)) => a == b,
            (Value::Long(a), Value::Long(b)) => a == b,
            (Value::Float(a), Value::Float(b)) => (a.is_nan() && b.is_nan()) || a == b,
            (Value::Double(a), Value::Double(b)) => (a.is_nan() && b.is_nan()) || a == b,
            (Value::Buf(a), Value::Buf(b)) => a == b,
            (Value::Str(a), Value::Str(b)) => a == b,
            _ => false,
        }
    }
}

impl Eq for Value {}

impl std::hash::Hash for Value {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        state.write_i32(self.hash_code());
    }
}

impl fmt::Display for Value {
    /// `toString()`: the string encoding, except for a Buf which prints as `0x[..]`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Buf(b) => fmt::Display::fmt(b, f),
            Value::Str(s) => match text_util::to_literal(s) {
                Ok(lit) => f.write_str(&lit),
                Err(_) => f.write_str(s),
            },
            _ => match self.encode_string() {
                Ok(s) => f.write_str(&s),
                Err(_) => Err(fmt::Error),
            },
        }
    }
}

impl From<bool> for Value {
    fn from(v: bool) -> Value {
        Value::bool(v)
    }
}

impl From<i32> for Value {
    fn from(v: i32) -> Value {
        Value::Int(v)
    }
}

impl From<i64> for Value {
    fn from(v: i64) -> Value {
        Value::Long(v)
    }
}

impl From<f32> for Value {
    fn from(v: f32) -> Value {
        Value::float(v)
    }
}

impl From<f64> for Value {
    fn from(v: f64) -> Value {
        Value::double(v)
    }
}

impl From<&str> for Value {
    fn from(v: &str) -> Value {
        Value::Str(v.to_string())
    }
}

impl From<String> for Value {
    fn from(v: String) -> Value {
        Value::Str(v)
    }
}

impl From<Buf> for Value {
    fn from(v: Buf) -> Value {
        Value::Buf(v)
    }
}
