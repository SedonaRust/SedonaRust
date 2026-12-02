//! Port of `sedona.kit.KitFile`.

use crate::util::java;
use crate::util::text_util;
use crate::util::{Exception, Result, Version};
use std::cmp::Ordering;
use std::fmt;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// KitFile models a file containing a specific kit version.
#[derive(Debug, Clone)]
pub struct KitFile {
    pub file: PathBuf,
    pub name: String,
    pub checksum: i32,
    pub version: Version,
}

fn file_name(file: &Path) -> String {
    file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

impl KitFile {
    /// Is the specified file a kit file?
    pub fn is_kit_file(f: &Path) -> bool {
        !f.is_dir() && file_name(f).ends_with(".kit")
    }

    /// Construct for specified file, which must be named
    /// `{name}-{checksum}-{version}.kit`.
    pub fn new(file: &Path) -> Result<KitFile> {
        let s = file_name(file);
        let s = match s.strip_suffix(".kit") {
            Some(s) => s,
            None => return Err(Exception::illegal_argument(format!("Not a .kit file: {}", file.display()))),
        };
        let toks = text_util::split(s, '-');
        if toks.len() != 3 {
            return Err(Exception::illegal_argument(format!("Invalid kit filename: {}", file.display())));
        }
        Ok(KitFile {
            file: file.to_path_buf(),
            name: toks[0].clone(),
            checksum: java::parse_long_radix(&toks[1], 16)? as i32,
            version: Version::parse(&toks[2])?,
        })
    }

    /// Does the kit file exist on the local disk.
    pub fn exists(&self) -> bool {
        self.file.exists()
    }

    /// `File.lastModified()`: milliseconds since the epoch, 0 if the file does not exist.
    fn last_modified(&self) -> i128 {
        std::fs::metadata(&self.file)
            .and_then(|m| m.modified())
            .ok()
            .map(|t| match t.duration_since(UNIX_EPOCH) {
                Ok(d) => d.as_millis() as i128,
                Err(e) => -(e.duration().as_millis() as i128),
            })
            .unwrap_or(0)
    }

    /// Return the best of two kits.  Highest version is best, or if both are the same
    /// version, then use file timestamp.
    pub fn best(a: Option<KitFile>, b: Option<KitFile>) -> Option<KitFile> {
        // if either is null, the other is better
        let (a, b) = match (a, b) {
            (None, b) => return b,
            (a, None) => return a,
            (Some(a), Some(b)) => (a, b),
        };

        // if one has greater version than it is better
        let cmp = a.version.compare_to(&b.version);
        if cmp > 0 {
            return Some(a);
        }
        if cmp < 0 {
            return Some(b);
        }

        // if both the same version then use file modified time
        if a.last_modified() > b.last_modified() {
            Some(a)
        } else {
            Some(b)
        }
    }

    pub fn hash_code(&self) -> i32 {
        java::string_hash_code(&self.to_string())
    }
}

impl fmt::Display for KitFile {
    /// Return the file name.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&file_name(&self.file))
    }
}

impl PartialEq for KitFile {
    /// Equals based on string file name.
    fn eq(&self, other: &KitFile) -> bool {
        self.to_string() == other.to_string()
    }
}

impl Eq for KitFile {}

impl PartialOrd for KitFile {
    fn partial_cmp(&self, other: &KitFile) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for KitFile {
    /// Compare based on string file name.
    fn cmp(&self, other: &KitFile) -> Ordering {
        java::compare_to(&self.to_string(), &other.to_string())
    }
}

impl std::hash::Hash for KitFile {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.to_string().hash(state);
    }
}
