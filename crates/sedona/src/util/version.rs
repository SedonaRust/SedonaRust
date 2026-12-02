//! Port of `sedona.util.Version`.

use super::{Exception, Result};
use std::cmp::Ordering;
use std::fmt;

/// Encapsulation of a decimal version string.  This version string must be a sequence of
/// positive decimal integers separated by "."'s and may have leading zeros (per
/// java.lang.Package specification).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Version {
    versions: Vec<i32>,
}

impl Version {
    /// Version of "0".
    pub fn null() -> Version {
        Version { versions: vec![0] }
    }

    /// If s is `None`, then return `None`, otherwise return the parsed version.
    pub fn parse_opt(s: Option<&str>) -> Result<Option<Version>> {
        match s {
            None => Ok(None),
            Some(s) => Version::parse(s).map(Some),
        }
    }

    /// Parse a version string (the original's `new Version(String)`).
    ///
    /// Fails with `IllegalArgumentException: Invalid version string "<s>"` if the string is
    /// incorrectly formatted.  As in the original, tokens are split the way
    /// `StringTokenizer(s, ".")` does (empty segments are skipped, so `"1..2"` is `1.2` and
    /// `"."` is a version with no segments), a segment may carry a leading `+`, and more
    /// than 16 segments are rejected.
    pub fn parse(s: &str) -> Result<Version> {
        let invalid = || Exception::illegal_argument(format!("Invalid version string \"{}\"", s));
        if s.is_empty() {
            return Err(invalid());
        }
        let mut versions = Vec::new();
        for tok in s.split('.').filter(|t| !t.is_empty()) {
            // Integer.parseInt: Unicode decimal digits count too
            let x: i32 = super::java::parse_int(tok).map_err(|_| invalid())?;
            if x < 0 {
                return Err(invalid());
            }
            if versions.len() >= 16 {
                return Err(invalid());
            }
            versions.push(x);
        }
        Ok(Version { versions })
    }

    /// Create version with the first `n` of the specified segments.
    pub fn from_segments(segs: &[i32], n: usize) -> Result<Version> {
        if n == 0 {
            return Err(Exception::illegal_argument(format!("Cannot create empty version: n = {}", n)));
        }
        match segs.get(..n) {
            Some(v) => Ok(Version { versions: v.to_vec() }),
            // System.arraycopy past the end of segs
            None => Err(Exception::new(
                "java.lang.ArrayIndexOutOfBoundsException",
                format!("arraycopy: last source index {} out of bounds for int[{}]", n, segs.len()),
            )),
        }
    }

    /// Get version at index 0 or -1
    pub fn major(&self) -> i32 {
        self.versions.first().copied().unwrap_or(-1)
    }

    /// Get version at index 1 or -1
    pub fn minor(&self) -> i32 {
        self.versions.get(1).copied().unwrap_or(-1)
    }

    /// Get version at index 2 or -1
    pub fn build(&self) -> i32 {
        self.versions.get(2).copied().unwrap_or(-1)
    }

    /// Get version at index 3 or -1
    pub fn patch(&self) -> i32 {
        self.versions.get(3).copied().unwrap_or(-1)
    }

    /// Get the version at index.  Panics if `index >= size()` (the original throws
    /// `ArrayIndexOutOfBoundsException`).
    pub fn get(&self, index: usize) -> i32 {
        self.versions[index]
    }

    /// Get the number of numbers in this Version.
    pub fn size(&self) -> usize {
        self.versions.len()
    }

    /// The null version is "0".
    pub fn is_null(&self) -> bool {
        self.versions.len() == 1 && self.versions[0] == 0
    }

    /// Return a negative integer, zero, or a positive integer as this Version is less than,
    /// equal to, or greater than the specified Version.  If the two versions are equal in
    /// the number of digits they contain, but one version has additional digits then that
    /// one is considered greater (ie, 1.0.1 > 1.0).
    pub fn compare_to(&self, v: &Version) -> i32 {
        match self.cmp(v) {
            Ordering::Less => -1,
            Ordering::Equal => 0,
            Ordering::Greater => 1,
        }
    }

    /// `Version.hashCode()`: `31 + toString().hashCode()`.
    pub fn hash_code(&self) -> i32 {
        31i32.wrapping_add(super::java::string_hash_code(&self.to_string()))
    }

    /// To string using the first `len` versions.
    pub fn to_string_len(&self, len: usize) -> String {
        let mut s = String::new();
        for (i, v) in self.versions.iter().take(len).enumerate() {
            if i > 0 {
                s.push('.');
            }
            s.push_str(&v.to_string());
        }
        s
    }
}

impl Ord for Version {
    fn cmp(&self, v: &Version) -> Ordering {
        for (a, b) in self.versions.iter().zip(v.versions.iter()) {
            match a.cmp(b) {
                Ordering::Equal => {}
                other => return other,
            }
        }
        self.versions.len().cmp(&v.versions.len())
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Version) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_string_len(self.versions.len()))
    }
}

impl std::str::FromStr for Version {
    type Err = Exception;
    fn from_str(s: &str) -> Result<Version> {
        Version::parse(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_access() {
        let v = Version::parse("1.2.29").unwrap();
        assert_eq!((v.major(), v.minor(), v.build(), v.patch()), (1, 2, 29, -1));
        assert_eq!(v.size(), 3);
        assert_eq!(v.get(2), 29);
        assert_eq!(v.to_string(), "1.2.29");
        assert_eq!(v.to_string_len(2), "1.2");
        assert_eq!(v.to_string_len(9), "1.2.29");
        assert_eq!(Version::parse("01.002").unwrap().to_string(), "1.2");
        assert!(Version::parse("0").unwrap().is_null());
        assert!(Version::null().is_null());
        assert!(!Version::parse("0.0").unwrap().is_null());
        assert_eq!(Version::parse_opt(None).unwrap(), None);
    }

    #[test]
    fn tokenizer_quirks() {
        assert_eq!(Version::parse("1..2").unwrap().to_string(), "1.2");
        assert_eq!(Version::parse(".1.").unwrap().to_string(), "1");
        assert_eq!(Version::parse(".").unwrap().size(), 0);
        assert_eq!(Version::parse(".").unwrap().major(), -1);
        assert_eq!(Version::parse("+1.2").unwrap().to_string(), "1.2");
    }

    #[test]
    fn invalid() {
        for bad in ["", "a", "1.a", "-1", "1.-2", " 1", "1 ", "1.2x", "99999999999", "1.1.1.1.1.1.1.1.1.1.1.1.1.1.1.1.1"] {
            let e = Version::parse(bad).unwrap_err();
            assert_eq!(e.to_java_string(), format!("java.lang.IllegalArgumentException: Invalid version string \"{}\"", bad));
        }
        assert!(Version::parse("1.1.1.1.1.1.1.1.1.1.1.1.1.1.1.1").is_ok());
        assert_eq!(Version::from_segments(&[1], 0).unwrap_err().message(), "Cannot create empty version: n = 0");
        assert_eq!(Version::from_segments(&[1, 2, 3], 2).unwrap().to_string(), "1.2");
        assert_eq!(
            Version::from_segments(&[1, 2], 5).unwrap_err().to_java_string(),
            "java.lang.ArrayIndexOutOfBoundsException: arraycopy: last source index 5 out of bounds for int[2]"
        );
    }

    #[test]
    fn compare() {
        let v = |s: &str| Version::parse(s).unwrap();
        assert_eq!(v("1.0").compare_to(&v("1.0")), 0);
        assert_eq!(v("1.0.1").compare_to(&v("1.0")), 1);
        assert_eq!(v("1.0").compare_to(&v("1.0.1")), -1);
        assert_eq!(v("1.10").compare_to(&v("1.9")), 1);
        assert_eq!(v("2").compare_to(&v("10")), -1);
        assert!(v("1.2.29") > v("1.2.28"));
        assert_eq!(v("1.0"), v("01.00"));
        assert_ne!(v("1.0"), v("1"));
        assert_eq!(v("1.2").hash_code(), 31 + crate::util::java::string_hash_code("1.2"));
    }
}
