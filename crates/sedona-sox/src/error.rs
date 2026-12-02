//! The crate's error type: the exceptions `sedona.dasp`, `sedona.sox` and the JDK throw on
//! the client paths, kept apart so callers can tell them apart the way the original's
//! `catch` clauses do (`catch (DaspException e)` reads `e.errorCode`, `catch (SoxException e)`
//! catches only Sox errors, and so on).
//!
//! This module is shared by all three tracks and is complete; do not change its shape
//! without updating `DESIGN.md`.
//!
//! | Java                                   | Rust                                  |
//! |----------------------------------------|---------------------------------------|
//! | `sedona.dasp.DaspException` (an `IOException`) | [`Error::Dasp`] holding [`DaspException`] |
//! | `sedona.sox.SoxException` (a `RuntimeException`) | [`Error::Sox`] holding [`SoxException`]  |
//! | `sedona.Schema.MissingKitManifestException` and friends | [`Error::Schema`]          |
//! | any other JDK exception (`IOException`, `IllegalArgumentException`, `IllegalStateException`, `NumberFormatException`, `NullPointerException`, ...) | [`Error::Java`] holding [`sedona::util::Exception`] |
//!
//! `Display` is `getMessage()`, [`Error::to_java_string`] is `Throwable.toString()`.  Where the
//! original calls `e.printStackTrace()` the port prints `to_java_string()` to stderr (no stack
//! frames), as `crates/sedonac` does.

use crate::dasp::dasp_exception::DaspException;
use crate::sox::sox_exception::SoxException;
use sedona::util::Exception;
use sedona::SchemaError;
use std::fmt;

/// See the module documentation.
#[derive(Debug, Clone)]
pub enum Error {
    /// `sedona.dasp.DaspException`
    Dasp(DaspException),
    /// `sedona.sox.SoxException`
    Sox(SoxException),
    /// An exception thrown by `Schema.load` (`MissingKitManifestException`, ...).
    Schema(SchemaError),
    /// Any other Java exception, by class name and message.
    Java(Exception),
}

/// Result alias of the `dasp` and `sox` modules.
pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    /// `getMessage()`, with `null` rendered as the empty string.
    pub fn message(&self) -> String {
        match self {
            Error::Dasp(e) => e.msg.clone().unwrap_or_default(),
            Error::Sox(e) => e.msg.clone().unwrap_or_default(),
            Error::Schema(e) => e.message(),
            Error::Java(e) => e.message().to_string(),
        }
    }

    /// `Throwable.toString()`.
    pub fn to_java_string(&self) -> String {
        match self {
            Error::Dasp(e) => e.to_java_string(),
            Error::Sox(e) => e.to_java_string(),
            Error::Schema(e) => e.to_java_string(),
            Error::Java(e) => e.to_java_string(),
        }
    }

    /// `e.printStackTrace()`: `toString()` on stderr.
    pub fn print_stack_trace(&self) {
        jeprintln!("{}", self.to_java_string());
    }

    /// The Java class name (`sedona.dasp.DaspException`, `java.io.IOException`, ...).
    pub fn class_name(&self) -> &'static str {
        match self {
            Error::Dasp(_) => DaspException::CLASS,
            Error::Sox(_) => SoxException::CLASS,
            Error::Schema(SchemaError::MissingKitManifest(_)) => "sedona.Schema$MissingKitManifestException",
            Error::Schema(SchemaError::Xml(_)) => "sedona.xml.XException",
            Error::Schema(SchemaError::Other(e)) => e.class,
            Error::Java(e) => e.class,
        }
    }

    /// `e instanceof java.io.IOException`: true for `DaspException` (a subclass), the JDK's
    /// `IOException` family and `XException`.
    pub fn is_io_exception(&self) -> bool {
        match self {
            Error::Dasp(_) => true,
            Error::Sox(_) => false,
            Error::Schema(SchemaError::Xml(_)) => false,
            Error::Schema(SchemaError::MissingKitManifest(_)) => false,
            Error::Schema(SchemaError::Other(e)) | Error::Java(e) => matches!(
                e.class,
                "java.io.IOException"
                    | "java.io.EOFException"
                    | "java.io.FileNotFoundException"
                    | "java.io.UnsupportedEncodingException"
                    | "java.net.SocketException"
                    | "java.net.SocketTimeoutException"
                    | "java.net.UnknownHostException"
            ),
        }
    }

    /// A `java.lang.Error` rather than an `Exception` (the port raises only
    /// `StackOverflowError`, see `SoxClient::cache_remove`): the original's
    /// `catch (Exception e)` clauses do not catch it.
    pub fn is_jvm_error(&self) -> bool {
        matches!(self, Error::Java(e) if e.class == "java.lang.StackOverflowError")
    }

    /// `new StackOverflowError()` (no message).
    pub fn stack_overflow() -> Error {
        Error::Java(Exception::bare("java.lang.StackOverflowError"))
    }

    /// The DASP error code of a `DaspException` (`-1` when it has none); `None` for any
    /// other exception.
    pub fn dasp_error_code(&self) -> Option<i32> {
        match self {
            Error::Dasp(e) => Some(e.error_code),
            _ => None,
        }
    }

    ////// constructors for the JDK exceptions the client code throws //////

    /// `new IOException(msg)`
    pub fn io(msg: impl Into<String>) -> Error {
        Error::Java(Exception::io(msg))
    }

    /// `new IllegalArgumentException(msg)`
    pub fn illegal_argument(msg: impl Into<String>) -> Error {
        Error::Java(Exception::illegal_argument(msg))
    }

    /// `new IllegalStateException(msg)`
    pub fn illegal_state(msg: impl Into<String>) -> Error {
        Error::Java(Exception::illegal_state(msg))
    }

    /// `new IllegalStateException()` (no message).
    pub fn illegal_state_bare() -> Error {
        Error::Java(Exception::bare("java.lang.IllegalStateException"))
    }

    /// `new Exception(msg)`
    pub fn exception(msg: impl Into<String>) -> Error {
        Error::Java(Exception::exception(msg))
    }

    /// A `NullPointerException`, for the original's dereferences of fields that can be null
    /// (`client.util` after a close, `comm.session()` after a disconnect).
    pub fn null_pointer(msg: impl Into<String>) -> Error {
        Error::Java(Exception::new("java.lang.NullPointerException", msg))
    }

    /// `new SoxException(msg)`
    pub fn sox(msg: impl Into<String>) -> Error {
        Error::Sox(SoxException::new(msg))
    }

    /// `new DaspException(msg)`
    pub fn dasp(msg: impl Into<String>) -> Error {
        Error::Dasp(DaspException::new(msg))
    }

    /// `new DaspException(msg, errorCode)`
    pub fn dasp_code(msg: impl Into<String>, error_code: i32) -> Error {
        Error::Dasp(DaspException::with_code(msg, error_code))
    }
}

impl fmt::Display for Error {
    /// `getMessage()`
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message())
    }
}

impl std::error::Error for Error {}

impl From<Exception> for Error {
    fn from(e: Exception) -> Self {
        Error::Java(e)
    }
}

impl From<std::io::Error> for Error {
    /// A JDK `IOException` (or `EOFException` / `FileNotFoundException`, see
    /// `sedona::util::Exception::from`).  A read timeout is not converted here: the socket
    /// code checks for it first (it is the original's `SocketTimeoutException`).
    fn from(e: std::io::Error) -> Self {
        Error::Java(Exception::from(e))
    }
}

impl From<SchemaError> for Error {
    fn from(e: SchemaError) -> Self {
        Error::Schema(e)
    }
}

impl From<DaspException> for Error {
    fn from(e: DaspException) -> Self {
        Error::Dasp(e)
    }
}

impl From<SoxException> for Error {
    fn from(e: SoxException) -> Self {
        Error::Sox(e)
    }
}
