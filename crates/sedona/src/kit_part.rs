//! Port of `sedona.KitPart`.

use crate::manifest::ManifestDb;
use crate::util::java;
use crate::util::text_util;
use crate::util::{Exception, Result, Version};
use std::fmt;

/// KitPart is used to identify a specific version of a Kit by the kit's globally unique
/// name and a 32-bit checksum.
#[derive(Debug, Clone)]
pub struct KitPart {
    pub name: String,
    pub checksum: i32,
    /// `{name}-{checksum}`, the checksum as 8 hex digits.
    pub key: String,
    /// optional version if known
    pub version: Option<Version>,
}

impl KitPart {
    /// Find the local kit zip file for the specified name, and return the checksum for
    /// that part.  If a local kit is not found by specified name then return `None`.
    pub fn for_local_kit(name: &str) -> Result<Option<KitPart>> {
        Ok(ManifestDb::global().load_for_local_kit(name)?.map(|km| km.part()))
    }

    /// Parse from "{name}-{checksum}" format.
    pub fn parse(s: &str) -> Result<KitPart> {
        let invalid = || Exception::illegal_argument(format!("Invalid KitPart format: {}", s));
        let dash = s.find('-').ok_or_else(invalid)?;
        let c = java::parse_long_radix(&s[dash + 1..], 16).map_err(|_| invalid())? as i32;
        Ok(KitPart::new(&s[..dash], c))
    }

    /// Construct with specified kit name and explicit checksum.
    pub fn new(name: &str, checksum: i32) -> KitPart {
        KitPart::with_version(name, checksum, None)
    }

    /// Construct with optional version.
    pub fn with_version(name: &str, checksum: i32, version: Option<Version>) -> KitPart {
        KitPart {
            name: name.to_string(),
            checksum,
            key: format!("{}-{}", name, text_util::int_to_hex_string(checksum)),
            version,
        }
    }

    pub fn hash_code(&self) -> i32 {
        java::string_hash_code(&self.key)
    }
}

impl PartialEq for KitPart {
    /// Two parts are equal if their keys are.
    fn eq(&self, other: &KitPart) -> bool {
        self.key == other.key
    }
}

impl Eq for KitPart {}

impl std::hash::Hash for KitPart {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.key.hash(state);
    }
}

impl fmt::Display for KitPart {
    /// Return key which is "{name}-{checksum}".
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.key)
    }
}
