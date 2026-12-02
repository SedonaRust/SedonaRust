//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   15 Feb 07  Brian Frank  Creation
//

//! Port of `sedonac.namespace.NativeId`.

use crate::location::Location;
use sedona::util::java;
use std::fmt;

/// NativeId models the id used to reference a native method function.
///
/// Equality and hashing use the string form `"<kitId>::<methodId>"`, like the original.
#[derive(Debug, Clone)]
pub struct NativeId {
    pub loc: Option<Location>,
    pub kit_id: i32,
    pub method_id: i32,
    pub string: String,
}

impl NativeId {
    /// `NativeId.parse(loc, id)`: `"<int>::<int>"`, or `None` if the string has another
    /// form (the original returns null when anything throws).
    pub fn parse(loc: Option<Location>, id: &str) -> Option<NativeId> {
        // work on UTF-16 indices like the original
        let units: Vec<u16> = id.encode_utf16().collect();
        let colon: i64 = units.iter().position(|&c| c == b':' as u16).map(|i| i as i64).unwrap_or(-1);
        // id.charAt(colon+1) != ':'  (out of range throws -> null)
        let next = (colon + 1) as usize;
        if next >= units.len() || units[next] != b':' as u16 {
            return None;
        }
        // id.substring(0, colon) with colon == -1 throws -> null
        if colon < 0 {
            return None;
        }
        let kit_part = String::from_utf16_lossy(&units[..colon as usize]);
        let method_part = String::from_utf16_lossy(&units[colon as usize + 2..]);
        let kit_id = java::parse_int(&kit_part).ok()?;
        let method_id = java::parse_int(&method_part).ok()?;
        Some(NativeId::new(loc, kit_id, method_id))
    }

    pub fn new(loc: Option<Location>, kit_id: i32, method_id: i32) -> NativeId {
        NativeId { loc, kit_id, method_id, string: format!("{}::{}", kit_id, method_id) }
    }

    /// `hashCode()`: the string's hash.
    pub fn hash_code(&self) -> i32 {
        java::string_hash_code(&self.string)
    }
}

impl PartialEq for NativeId {
    fn eq(&self, other: &NativeId) -> bool {
        self.string == other.string
    }
}

impl Eq for NativeId {}

impl std::hash::Hash for NativeId {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.string.hash(state);
    }
}

impl fmt::Display for NativeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.string)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse() {
        let n = NativeId::parse(None, "2::14").unwrap();
        assert_eq!((n.kit_id, n.method_id), (2, 14));
        assert_eq!(n.to_string(), "2::14");
        assert!(NativeId::parse(None, "2:14").is_none());
        assert!(NativeId::parse(None, "2::").is_none());
        assert!(NativeId::parse(None, "::3").is_none());
        assert!(NativeId::parse(None, "x::3").is_none());
        assert!(NativeId::parse(None, "23").is_none());
        assert_eq!(NativeId::parse(None, "+2::-1").unwrap().to_string(), "2::-1");
    }
}
