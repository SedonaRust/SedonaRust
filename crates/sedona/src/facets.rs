//! Port of `sedona.Facets`.
//!
//! The original keeps the pairs in a `java.util.HashMap` and writes them (XML, `toString`)
//! in that map's iteration order, so the order is reproduced here with
//! [`JavaHashMap`](crate::util::java_hash_map::JavaHashMap).
//!
//! Java overloads are spelled out: `get(name)` is [`Facets::get`], `get(name, def)` is
//! `get(name).unwrap_or(def)`, `geti(name)` / `geti(name, def)` are [`Facets::geti`] /
//! [`Facets::geti_or`], and so on.  The typed getters cast in the original
//! (`(Int)map.get(name)`); a facet of another type is a `ClassCastException` there and an
//! `Err` here.  Setters on a read-only instance fail with
//! `IllegalStateException: Facets are readonly`.

use crate::schema::predefined_id;
use crate::schema::predefined_name;
use crate::util::java_hash_map::JavaHashMap;
use crate::util::text_util;
use crate::util::{Exception, Result};
use crate::value::Value;
use crate::xml::{XElem, XException, XWriter};
use std::fmt;

/// Facets stores the name/value pairs used to annotate types and slots with additional
/// meta-data.
#[derive(Debug, Clone)]
pub struct Facets {
    map: JavaHashMap<Value>,
    ro: bool,
}

impl Default for Facets {
    fn default() -> Self {
        Facets::new()
    }
}

impl Facets {
    /// `new Facets()`: empty and writable.
    pub fn new() -> Facets {
        Facets { map: JavaHashMap::with_capacity(7), ro: false }
    }

    /// `Facets.empty`: empty and read-only.
    pub fn empty() -> Facets {
        Facets::new().ro()
    }

    ////////////////////////////////////////////////////////////////
    // Methods
    ////////////////////////////////////////////////////////////////

    /// Return if this Facets instances if locked into read-only mode.
    pub fn is_ro(&self) -> bool {
        self.ro
    }

    /// Lock this Facets instance into read-only mode.  Any attempt to change read-only
    /// facets results in an error.  Return this.
    pub fn ro(mut self) -> Facets {
        self.ro = true;
        self
    }

    /// Return if size is zero.
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    /// Return number of key/value pairs.
    pub fn size(&self) -> usize {
        self.map.len()
    }

    /// Return list of keys, in the original's `HashMap` order.
    pub fn keys(&self) -> Vec<String> {
        self.map.keys()
    }

    /// The pairs in key order of [`Facets::keys`].
    pub fn iter(&self) -> impl Iterator<Item = (&str, &Value)> {
        self.map.iter()
    }

    ////////////////////////////////////////////////////////////////
    // Get
    ////////////////////////////////////////////////////////////////

    /// Get the facet for the specified name, or `None` if not mapped.
    pub fn get(&self, name: &str) -> Option<&Value> {
        self.map.get(name)
    }

    /// Get a `Str` facet, or `None` if not mapped.
    pub fn gets(&self, name: &str) -> Result<Option<&str>> {
        self.map.get(name).map(|v| v.as_str()).transpose()
    }

    /// Get a `Str` facet, or `def` if not mapped.
    pub fn gets_or<'a>(&'a self, name: &str, def: &'a str) -> Result<&'a str> {
        Ok(self.gets(name)?.unwrap_or(def))
    }

    /// Get a `Bool` facet, or `def` if not mapped.
    pub fn getb_or(&self, name: &str, def: bool) -> Result<bool> {
        self.map.get(name).map_or(Ok(def), |v| v.as_bool())
    }

    /// Convenience for `getb_or(name, false)`.
    pub fn getb(&self, name: &str) -> Result<bool> {
        self.getb_or(name, false)
    }

    /// Get an `Int` facet, or `def` if not mapped.
    pub fn geti_or(&self, name: &str, def: i32) -> Result<i32> {
        self.map.get(name).map_or(Ok(def), |v| v.as_int())
    }

    /// Convenience for `geti_or(name, 0)`.
    pub fn geti(&self, name: &str) -> Result<i32> {
        self.geti_or(name, 0)
    }

    /// Get a `Float` facet, or `def` if not mapped.
    pub fn getf_or(&self, name: &str, def: f32) -> Result<f32> {
        self.map.get(name).map_or(Ok(def), |v| v.as_float())
    }

    /// Convenience for `getf_or(name, 0.0)`.
    pub fn getf(&self, name: &str) -> Result<f32> {
        self.getf_or(name, 0.0)
    }

    ////////////////////////////////////////////////////////////////
    // Set
    ////////////////////////////////////////////////////////////////

    fn check_rw(&self) -> Result<()> {
        if self.ro {
            return Err(Exception::illegal_state("Facets are readonly"));
        }
        Ok(())
    }

    /// Set the specified name value pair.  If name is already mapped, then the old value
    /// is overriden.  Otherwise we add it.  Return this.
    pub fn set(&mut self, name: &str, val: Value) -> Result<&mut Facets> {
        self.check_rw()?;
        self.map.put(name, val);
        Ok(self)
    }

    /// Convenience for `set(name, Str.make(val))`.
    pub fn sets(&mut self, name: &str, val: &str) -> Result<&mut Facets> {
        self.set(name, Value::str(val))
    }

    /// Convenience for `set(name, Bool.make(val))`.
    pub fn setb(&mut self, name: &str, val: bool) -> Result<&mut Facets> {
        self.set(name, Value::bool(val))
    }

    /// Convenience for `set(name, Int.make(val))`.
    pub fn seti(&mut self, name: &str, val: i32) -> Result<&mut Facets> {
        self.set(name, Value::Int(val))
    }

    /// Convenience for `set(name, Float.make(val))`.
    pub fn setf(&mut self, name: &str, val: f32) -> Result<&mut Facets> {
        self.set(name, Value::float(val))
    }

    /// Remove the specified facet.
    pub fn remove(&mut self, name: &str) -> Result<&mut Facets> {
        self.check_rw()?;
        self.map.remove(name);
        Ok(self)
    }

    ////////////////////////////////////////////////////////////////
    // XML
    ////////////////////////////////////////////////////////////////

    /// Encode this facets into a XML document.
    pub fn encode_xml(&self, out: &mut XWriter<'_>, indent: i32) -> Result<()> {
        out.w(text_util::get_spaces(indent));
        out.w("<facets>\n");
        for (name, val) in self.iter() {
            let type_name = predefined_name(val.type_id())?;
            out.w(text_util::get_spaces(indent + 2));
            out.w("<").w(type_name).w(" ").attr("name", name).w(" ");
            out.attr("val", val.encode_string()?).w("/>\n");
        }
        out.w(text_util::get_spaces(indent));
        out.w("</facets>\n");
        Ok(())
    }

    /// Decode this type information from a XML document.  No element is `Facets.empty`.
    pub fn decode_xml(xml: Option<&XElem>) -> std::result::Result<Facets, XException> {
        let xml = match xml {
            None => return Ok(Facets::empty()),
            Some(xml) => xml,
        };
        let mut facets = Facets::new();
        for elem in xml.elems() {
            let type_id = elem.name();
            let name = elem.get("name")?;
            let val_str = elem.get("val")?;
            let val = predefined_id(type_id).and_then(|id| Value::decode_string_as(id, val_str))?;
            facets.map.put(name, val);
        }
        Ok(facets)
    }
}

impl fmt::Display for Facets {
    /// `[name, name=value, ...]`: a facet which is `Bool.TRUE` prints as just its name,
    /// other values print in their code form.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut s = String::from("[");
        for (name, val) in self.iter() {
            if s.len() > 1 {
                s.push_str(", ");
            }
            s.push_str(name);
            if *val != Value::TRUE {
                s.push('=');
                match val.to_code() {
                    Ok(code) => s.push_str(&code),
                    // toCode() throws for a Str with control characters
                    Err(_) => s.push_str(&format!("\"{}\"", val)),
                }
            }
        }
        s.push(']');
        f.write_str(&s)
    }
}

impl PartialEq for Facets {
    /// Same pairs (the original has no `equals`; this is a convenience for tests and
    /// callers).  The read-only flag and the order do not matter.
    fn eq(&self, other: &Facets) -> bool {
        self.size() == other.size() && self.iter().all(|(k, v)| other.get(k) == Some(v))
    }
}
