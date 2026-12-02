//! Port of `sedona.xml.XNs`.

use std::fmt;

/// XNs models an XML namespace.  XNs are usually created as attributes on XElems using the
/// `XElem::define_ns()` and `XElem::define_default_ns()` methods.  Two XNs instances are
/// equal if they have the same uri.
#[derive(Debug, Clone)]
pub struct XNs {
    pub(crate) prefix: String,
    pub(crate) uri: String,
}

impl XNs {
    /// Create a new XNs instance with the specified prefix and uri.
    pub fn new(prefix: &str, uri: &str) -> XNs {
        XNs { prefix: prefix.to_string(), uri: uri.to_string() }
    }

    /// Return if this a default XNs namespace which has a prefix of "".
    pub fn is_default(&self) -> bool {
        self.prefix.is_empty()
    }

    /// Get the prefix used to tag elements with this namespace.  If this is the default
    /// namespace then return "".
    pub fn prefix(&self) -> &str {
        &self.prefix
    }

    /// Get the uri which defines a universally unique namespace.
    pub fn uri(&self) -> &str {
        &self.uri
    }

    /// `XNs.hashCode()`: the uri's `String.hashCode()`.
    pub fn hash_code(&self) -> i32 {
        crate::util::java::string_hash_code(&self.uri)
    }

    /// Two (possibly absent) namespaces are equal if both are absent or they have the exact
    /// same uri characters.
    pub fn equals(ns1: Option<&XNs>, ns2: Option<&XNs>) -> bool {
        match (ns1, ns2) {
            (None, None) => true,
            (Some(a), Some(b)) => a == b,
            _ => false,
        }
    }
}

impl PartialEq for XNs {
    /// Two instances of XNs are equal if they have the exact same uri characters.
    fn eq(&self, other: &XNs) -> bool {
        self.uri == other.uri
    }
}

impl Eq for XNs {}

impl std::hash::Hash for XNs {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.uri.hash(state);
    }
}

impl fmt::Display for XNs {
    /// Return uri.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.uri)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity() {
        let a = XNs::new("a", "http://x/");
        let b = XNs::new("b", "http://x/");
        let c = XNs::new("", "http://y/");
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert!(c.is_default() && !a.is_default());
        assert_eq!(a.to_string(), "http://x/");
        assert_eq!((a.prefix(), a.uri()), ("a", "http://x/"));
        assert!(XNs::equals(None, None));
        assert!(XNs::equals(Some(&a), Some(&b)));
        assert!(!XNs::equals(Some(&a), None));
        assert_eq!(a.hash_code(), b.hash_code());
    }
}
