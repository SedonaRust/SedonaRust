//! Port of `sedona.xml.XException`.

use super::XLocation;
use crate::util::Exception;
use std::fmt;

/// XException is used to indicate a problem parsing XML.
///
/// The original parser throws three kinds of things: `XException` (malformed XML, with the
/// location), `EOFException` (input ends inside a construct) and other `IOException`s
/// (malformed UTF-8, unreadable zip).  All of them are an `XException` here; `class` tells
/// them apart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XException {
    /// The Java class of the original exception: `sedona.xml.XException`,
    /// `java.io.EOFException`, `java.io.UTFDataFormatException`, ...
    pub class: &'static str,
    /// `getMessage()`; empty where the original has none.
    pub msg: String,
    pub location: Option<XLocation>,
    /// `toString()` of the underlying cause, if any.
    pub cause: Option<String>,
}

pub(crate) const XEXCEPTION: &str = "sedona.xml.XException";
pub(crate) const EOF_EXCEPTION: &str = "java.io.EOFException";

impl XException {
    /// `new XException(msg, location)`
    pub fn new(msg: impl Into<String>, location: Option<XLocation>) -> XException {
        XException { class: XEXCEPTION, msg: msg.into(), location, cause: None }
    }

    /// An exception of another Java class (no location).
    pub fn of_class(class: &'static str, msg: impl Into<String>) -> XException {
        XException { class, msg: msg.into(), location: None, cause: None }
    }

    /// `new EOFException(msg)`
    pub fn eof(msg: impl Into<String>) -> XException {
        XException::of_class(EOF_EXCEPTION, msg)
    }

    /// Is this the original's `EOFException`: the input ended in the middle of something.
    pub fn is_eof(&self) -> bool {
        self.class == EOF_EXCEPTION
    }

    /// `Throwable.toString()`: `<class>: <message>` (or just the class without a message).
    pub fn to_java_string(&self) -> String {
        if self.msg.is_empty() && self.class != XEXCEPTION {
            self.class.to_string()
        } else {
            format!("{}: {}", self.class, self.msg)
        }
    }
}

impl fmt::Display for XException {
    /// The message, followed by ` [<location>]` when a location is known.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.msg.is_empty() {
            f.write_str(self.class)?;
        } else {
            f.write_str(&self.msg)?;
        }
        if let Some(loc) = &self.location {
            write!(f, " [{}]", loc)?;
        }
        Ok(())
    }
}

impl std::error::Error for XException {}

impl From<std::io::Error> for XException {
    fn from(e: std::io::Error) -> XException {
        let ex = Exception::from(e);
        XException { class: ex.class, msg: ex.msg.unwrap_or_default(), location: None, cause: None }
    }
}

impl From<Exception> for XException {
    /// An exception of another class passing through XML code keeps its class and message.
    fn from(e: Exception) -> XException {
        XException { class: e.class, msg: e.msg.unwrap_or_default(), location: None, cause: None }
    }
}

impl From<XException> for Exception {
    fn from(e: XException) -> Exception {
        if e.msg.is_empty() && e.class != XEXCEPTION {
            Exception::bare(e.class)
        } else {
            Exception::new(e.class, e.msg)
        }
    }
}

impl From<XException> for std::io::Error {
    fn from(e: XException) -> std::io::Error {
        let kind = if e.is_eof() { std::io::ErrorKind::UnexpectedEof } else { std::io::ErrorKind::InvalidData };
        std::io::Error::new(kind, e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rendering() {
        let e = XException::new("Missing attr 'x'", Some(XLocation::with_line(Some("a.xml"), 3)));
        assert_eq!(e.to_string(), "Missing attr 'x' [a.xml:3]");
        assert_eq!(e.to_java_string(), "sedona.xml.XException: Missing attr 'x'");
        assert!(!e.is_eof());
        let e = XException::eof("Unexpected EOF in XML input");
        assert!(e.is_eof());
        assert_eq!(e.to_java_string(), "java.io.EOFException: Unexpected EOF in XML input");
        let e = XException::of_class("java.io.UTFDataFormatException", "");
        assert_eq!(e.to_java_string(), "java.io.UTFDataFormatException");
        assert_eq!(Exception::from(e).to_java_string(), "java.io.UTFDataFormatException");
    }
}
