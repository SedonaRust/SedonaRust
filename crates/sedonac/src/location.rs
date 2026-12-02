//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   15 Feb 07  Brian Frank  Creation
//

//! Port of `sedonac.Location`: a filename and line number.

use sedona::util::java;
use sedona::xml::{XElem, XLocation};
use std::cmp::Ordering;
use std::fmt;
use std::path::Path;

/// Location stores a filename and line number.
///
/// `file` is `None` where the Java field is `null`; `line` and `col` are 0 when unknown.
/// Equality, hashing and ordering follow the Java `equals` / `hashCode` / `compareTo`.
#[derive(Debug, Clone, Default)]
pub struct Location {
    pub file: Option<String>,
    pub line: i32,
    pub col: i32,
}

impl Location {
    /// `Location.toString(File)`: the absolute path of a file (or `None` for `null`).
    ///
    /// `File.getAbsolutePath` resolves a relative path against `user.dir` without
    /// normalising `.` or `..`.
    pub fn file_to_string(f: Option<&Path>) -> Option<String> {
        let f = f?;
        let abs = if f.is_absolute() {
            f.to_path_buf()
        } else {
            match std::env::current_dir() {
                Ok(dir) => dir.join(f),
                Err(_) => f.to_path_buf(),
            }
        };
        Some(abs.to_string_lossy().into_owned())
    }

    /// `new Location(String file, int line, int col)`
    pub fn new(file: Option<&str>, line: i32, col: i32) -> Location {
        Location { file: file.map(|s| s.to_string()), line, col }
    }

    /// `new Location(String file, int line)`
    pub fn with_line(file: Option<&str>, line: i32) -> Location {
        Location::new(file, line, 0)
    }

    /// `new Location(String file)`
    pub fn from_str_opt(file: Option<&str>) -> Location {
        Location::new(file, 0, 0)
    }

    /// `new Location(String file)` for a non-null string.
    pub fn from_string(file: &str) -> Location {
        Location::new(Some(file), 0, 0)
    }

    /// `new Location(File file)`
    pub fn from_file(file: Option<&Path>) -> Location {
        Location { file: Location::file_to_string(file), line: 0, col: 0 }
    }

    /// `new Location(File zipFile, ZipEntry entry)`: `"<zip path>|<entry name>"`.
    pub fn from_zip_entry(zip_file: &Path, entry_name: &str) -> Location {
        // toString(zipFile) + "|" + entry.getName(); a null path prints "null"
        let zip = Location::file_to_string(Some(zip_file)).unwrap_or_else(|| "null".to_string());
        Location::from_string(&format!("{}|{}", zip, entry_name))
    }

    /// `new Location(XLocation xloc)`
    pub fn from_xlocation(xloc: &XLocation) -> Location {
        Location { file: xloc.file.clone(), line: xloc.line, col: xloc.col }
    }

    /// `new Location(XElem elem)`
    pub fn from_xelem(elem: &XElem) -> Location {
        Location::from_xlocation(&elem.location())
    }

    /// `Location.compareTo`: file (null first, then `String.compareTo`), line, column.
    pub fn compare_to(&self, other: &Location) -> Ordering {
        match &self.file {
            None => {
                if other.file.is_some() {
                    return Ordering::Less;
                }
            }
            Some(file) => {
                // a null other.file throws NullPointerException in the original
                let other_file = other.file.as_deref().expect("NullPointerException: Location.compareTo");
                let cmp = java::compare_to(file, other_file);
                if cmp != Ordering::Equal {
                    return cmp;
                }
            }
        }
        // the original subtracts ints; lines and columns are small, so this cannot wrap
        let cmp = self.line.wrapping_sub(other.line);
        if cmp != 0 {
            return cmp.cmp(&0);
        }
        self.col.wrapping_sub(other.col).cmp(&0)
    }

    /// `Location.hashCode`
    pub fn hash_code(&self) -> i32 {
        let prime: i32 = 31;
        let mut result: i32 = 1;
        result = prime.wrapping_mul(result).wrapping_add(self.col);
        result = prime
            .wrapping_mul(result)
            .wrapping_add(self.file.as_deref().map(java::string_hash_code).unwrap_or(0));
        result = prime.wrapping_mul(result).wrapping_add(self.line);
        result
    }

    /// `Location.toFileName`: the part of the file after the last `/` (or `\`).
    pub fn to_file_name(&self) -> Option<String> {
        let n = self.file.as_deref()?;
        // lastIndexOf('/') > 0, then lastIndexOf('\\') > 0 (a separator at index 0 is kept)
        if let Some(slash) = n.rfind('/') {
            if slash > 0 {
                return Some(n[slash + 1..].to_string());
            }
        }
        if let Some(slash) = n.rfind('\\') {
            if slash > 0 {
                return Some(n[slash + 1..].to_string());
            }
        }
        Some(n.to_string())
    }
}

impl PartialEq for Location {
    fn eq(&self, other: &Location) -> bool {
        self.col == other.col && self.file == other.file && self.line == other.line
    }
}

impl Eq for Location {}

impl std::hash::Hash for Location {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.hash_code().hash(state);
    }
}

impl fmt::Display for Location {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.file {
            None => {
                if self.line == 0 {
                    write!(f, "Unknown")
                } else {
                    write!(f, "Line {}", self.line)
                }
            }
            Some(file) => {
                if self.line == 0 {
                    write!(f, "{}", file)
                } else if self.col == 0 {
                    write!(f, "{}:{}", file, self.line)
                } else {
                    write!(f, "{}:{}:{}", file, self.line, self.col)
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_string() {
        assert_eq!(Location::default().to_string(), "Unknown");
        assert_eq!(Location::new(None, 3, 0).to_string(), "Line 3");
        assert_eq!(Location::from_string("a.sedona").to_string(), "a.sedona");
        assert_eq!(Location::with_line(Some("a.sedona"), 7).to_string(), "a.sedona:7");
        assert_eq!(Location::new(Some("a.sedona"), 7, 2).to_string(), "a.sedona:7:2");
    }

    #[test]
    fn compare() {
        let a = Location::new(Some("a"), 2, 1);
        let b = Location::new(Some("a"), 2, 5);
        let c = Location::new(Some("b"), 1, 1);
        assert_eq!(a.compare_to(&b), Ordering::Less);
        assert_eq!(c.compare_to(&b), Ordering::Greater);
        assert_eq!(Location::new(None, 9, 9).compare_to(&a), Ordering::Less);
        assert_eq!(a.compare_to(&a.clone()), Ordering::Equal);
    }

    #[test]
    fn file_name() {
        assert_eq!(Location::from_string("/x/y/Foo.sedona").to_file_name().as_deref(), Some("Foo.sedona"));
        assert_eq!(Location::from_string("/Foo.sedona").to_file_name().as_deref(), Some("/Foo.sedona"));
        assert_eq!(Location::from_string("c:\\x\\Foo.sedona").to_file_name().as_deref(), Some("Foo.sedona"));
    }
}
