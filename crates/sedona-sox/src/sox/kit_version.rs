//! Port of `sedona.sox.KitVersion`.  Owner: track (c).

use sedona::util::java::int_to_hex_string;
use sedona::util::{text_util, Version};
use std::fmt;

/// KitVersion is a kit name, checksum, version tuple.
#[derive(Debug, Clone, PartialEq)]
pub struct KitVersion {
    pub name: String,
    pub checksum: i32,
    pub version: Version,
}

impl KitVersion {
    pub fn new(name: &str, checksum: i32, version: Version) -> KitVersion {
        KitVersion { name: name.to_string(), checksum, version }
    }
}

impl fmt::Display for KitVersion {
    /// `padRight(name, 16) + " " + padRight(version, 8) + " 0x" + hex(checksum)`
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} {} 0x{}",
            text_util::pad_right(&self.name, 16),
            text_util::pad_right(&self.version.to_string(), 8),
            int_to_hex_string(self.checksum)
        )
    }
}
