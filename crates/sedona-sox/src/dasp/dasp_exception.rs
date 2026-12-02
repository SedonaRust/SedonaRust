//! Port of `sedona.dasp.DaspException`.  Complete (shared by all tracks).

use crate::error::Error;
use sedona::util::java::int_to_hex_string;
use std::fmt;

/// Base class for sox related exceptions (the original's doc comment; it is the DASP one).
///
/// A subclass of `java.io.IOException` in the original: see [`Error::is_io_exception`].
#[derive(Debug, Clone)]
pub struct DaspException {
    /// `getMessage()`; `None` for `new DaspException()`.
    pub msg: Option<String>,
    /// The root cause.
    pub cause: Option<Box<Error>>,
    /// The DASP error code, `-1` when there is none.
    pub error_code: i32,
}

impl DaspException {
    /// The Java class name, the prefix of `toString()`.
    pub const CLASS: &'static str = "sedona.dasp.DaspException";

    /// `new DaspException(msg, cause, errorCode)`
    pub fn with_cause(msg: impl Into<String>, cause: Error, error_code: i32) -> DaspException {
        DaspException { msg: Some(msg.into()), cause: Some(Box::new(cause)), error_code }
    }

    /// `new DaspException(msg, errorCode)`
    pub fn with_code(msg: impl Into<String>, error_code: i32) -> DaspException {
        DaspException { msg: Some(msg.into()), cause: None, error_code }
    }

    /// `new DaspException(msg)`
    pub fn new(msg: impl Into<String>) -> DaspException {
        DaspException { msg: Some(msg.into()), cause: None, error_code: -1 }
    }

    /// `new DaspException()`
    pub fn bare() -> DaspException {
        DaspException { msg: None, cause: None, error_code: -1 }
    }

    /// `getCause()`
    pub fn get_cause(&self) -> Option<&Error> {
        self.cause.as_deref()
    }

    /// `toString()`: append the error code to the string if not -1.
    pub fn to_java_string(&self) -> String {
        let mut s = match &self.msg {
            Some(m) => format!("{}: {}", Self::CLASS, m),
            None => Self::CLASS.to_string(),
        };
        if self.error_code != -1 {
            s.push_str(&format!(" (err=0x{})", int_to_hex_string(self.error_code)));
        }
        s
    }
}

impl fmt::Display for DaspException {
    /// `getMessage()`
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.msg.as_deref().unwrap_or(""))
    }
}
