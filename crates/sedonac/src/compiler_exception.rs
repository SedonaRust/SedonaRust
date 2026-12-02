//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   15 Feb 07  Brian Frank  Creation
//

//! Port of `sedonac.CompilerException`, plus the error type every fallible compiler
//! function returns ([`CompilerError`] / [`CResult`]).
//!
//! # How Java's exceptions map
//!
//! * `throw err(...)` (record a `CompilerException` in `Compiler.errors`, then throw it)
//!   is `return Err(c.err(...).into())`.
//! * `err(...)` without `throw` (record and continue) is `c.err(...);`.
//! * `quitIfErrors()` is `c.quit_if_errors()?`: it returns the *first recorded* error.
//! * `catch (CompilerException e)` matches [`CompilerError::Compiler`].
//! * Other Java exceptions that the original code catches and handles
//!   (`catch (Exception e)` around I/O, number parsing, XML, arithmetic in const folding)
//!   travel as [`CompilerError::Java`], carrying the Java class name and message so that
//!   `getMessage()` / `toString()` can be reproduced.
//! * Java runtime exceptions that only signal a compiler bug (`UnsupportedOperationException`
//!   from a `Type` method that does not apply, `ClassCastException`, `IllegalStateException`
//!   sanity checks, NPEs) are Rust panics whose message starts with the Java class name.
//!   `main` turns a panic into the original's "Internal compiler error" exit.  See
//!   `DESIGN.md`, "Errors".

use crate::location::Location;
use sedona::util::Exception;
use sedona::xml::XException;
use std::fmt;

/// `sedonac.CompilerException`: a compile error with an optional location and cause.
#[derive(Debug, Clone)]
pub struct CompilerException {
    /// `getMessage()`
    pub msg: String,
    /// May be `None` (the Java field is null), e.g. for `err(msg)`.
    pub location: Option<Location>,
    /// `Throwable.toString()` of the cause, if any.  `CompilerLog.error` prints the cause's
    /// stack trace; the port prints this line only (Java stack frames have no counterpart).
    pub cause: Option<String>,
}

impl CompilerException {
    /// `new CompilerException(String msg, Location location)`
    pub fn new(msg: impl Into<String>, location: Option<Location>) -> CompilerException {
        CompilerException { msg: msg.into(), location, cause: None }
    }

    /// `new CompilerException(String msg, Location location, Throwable cause)`;
    /// `cause` is the cause's `toString()`.
    pub fn with_cause(msg: impl Into<String>, location: Option<Location>, cause: Option<String>) -> CompilerException {
        CompilerException { msg: msg.into(), location, cause }
    }

    /// `new CompilerException(XException e)`.
    ///
    /// The original dereferences `e.location` unconditionally, so an `XException` without
    /// a location makes the constructor throw a `NullPointerException`; that case returns
    /// the NPE as an `Err` so callers can propagate it exactly like the original does.
    pub fn from_xexception(e: &XException) -> Result<CompilerException, Exception> {
        match &e.location {
            Some(loc) => Ok(CompilerException {
                msg: e.msg.clone(),
                location: Some(Location::from_xlocation(loc)),
                cause: e.cause.clone(),
            }),
            None => Err(Exception::bare("java.lang.NullPointerException")),
        }
    }

    /// `getMessage()`
    pub fn message(&self) -> &str {
        &self.msg
    }

    /// `toLogString()`: `"<location>: <msg>"`, or just the message without a location.
    pub fn to_log_string(&self) -> String {
        match &self.location {
            Some(loc) => format!("{}: {}", loc, self.msg),
            None => self.msg.clone(),
        }
    }

    /// `Throwable.toString()`: `"sedonac.CompilerException: <msg>"`.
    pub fn to_java_string(&self) -> String {
        format!("sedonac.CompilerException: {}", self.msg)
    }
}

impl fmt::Display for CompilerException {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.to_java_string())
    }
}

impl std::error::Error for CompilerException {}

/// Anything a compiler function can "throw".
#[derive(Debug, Clone)]
pub enum CompilerError {
    /// A thrown `sedonac.CompilerException`.  Usually it was also recorded with
    /// `Compiler::err` (the `throw err(...)` idiom); `Main` relies on that: when a
    /// `CompilerException` escapes and nothing was recorded, it prints a stack trace instead
    /// of the error list.
    Compiler(CompilerException),
    /// Any other Java exception (class name + message), for the paths where the original
    /// catches `Exception` and reacts to it.
    Java(Exception),
}

impl CompilerError {
    /// `Throwable.toString()` of the thrown exception.
    pub fn to_java_string(&self) -> String {
        match self {
            CompilerError::Compiler(e) => e.to_java_string(),
            CompilerError::Java(e) => e.to_java_string(),
        }
    }

    /// `getMessage()` of the thrown exception (`None` when the Java message is null).
    pub fn message(&self) -> Option<&str> {
        match self {
            CompilerError::Compiler(e) => Some(&e.msg),
            CompilerError::Java(e) => e.msg.as_deref(),
        }
    }
}

impl From<CompilerException> for CompilerError {
    fn from(e: CompilerException) -> Self {
        CompilerError::Compiler(e)
    }
}

impl From<Exception> for CompilerError {
    fn from(e: Exception) -> Self {
        CompilerError::Java(e)
    }
}

impl From<std::io::Error> for CompilerError {
    fn from(e: std::io::Error) -> Self {
        CompilerError::Java(Exception::from(e))
    }
}

impl fmt::Display for CompilerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.to_java_string())
    }
}

impl std::error::Error for CompilerError {}

/// Result of anything that can throw in the original.
pub type CResult<T> = Result<T, CompilerError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_string() {
        let e = CompilerException::new("Boom", Some(Location::with_line(Some("a.sedona"), 3)));
        assert_eq!(e.to_log_string(), "a.sedona:3: Boom");
        assert_eq!(CompilerException::new("Boom", None).to_log_string(), "Boom");
        assert_eq!(e.to_java_string(), "sedonac.CompilerException: Boom");
    }
}
