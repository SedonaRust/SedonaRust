//! Port of `sedona.sox.SoxException`.  Complete (shared by all tracks).

use crate::error::Error;
use std::fmt;

/// Base class for sox related exceptions.
///
/// A `RuntimeException` in the original, so `catch (Exception e)` and
/// `catch (SoxException e)` both see it, but `catch (IOException e)` does not.
#[derive(Debug, Clone)]
pub struct SoxException {
    /// `getMessage()`; `None` for `new SoxException()`.
    pub msg: Option<String>,
    /// The root cause.
    pub cause: Option<Box<Error>>,
}

impl SoxException {
    /// The Java class name, the prefix of `toString()`.
    pub const CLASS: &'static str = "sedona.sox.SoxException";

    /// `new SoxException(msg, cause)`
    pub fn with_cause(msg: impl Into<String>, cause: Error) -> SoxException {
        SoxException { msg: Some(msg.into()), cause: Some(Box::new(cause)) }
    }

    /// `new SoxException(msg)`
    pub fn new(msg: impl Into<String>) -> SoxException {
        SoxException { msg: Some(msg.into()), cause: None }
    }

    /// `new SoxException()`
    pub fn bare() -> SoxException {
        SoxException { msg: None, cause: None }
    }

    /// `getCause()`
    pub fn get_cause(&self) -> Option<&Error> {
        self.cause.as_deref()
    }

    /// `toString()`
    pub fn to_java_string(&self) -> String {
        match &self.msg {
            Some(m) => format!("{}: {}", Self::CLASS, m),
            None => Self::CLASS.to_string(),
        }
    }
}

impl fmt::Display for SoxException {
    /// `getMessage()`
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.msg.as_deref().unwrap_or(""))
    }
}
