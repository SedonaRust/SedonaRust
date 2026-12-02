//! Port of package `sedona.util` (plus a few JDK semantics the rest of the port needs).
//!
//! | Java                         | Rust                                   |
//! |------------------------------|----------------------------------------|
//! | `sedona.util.Abstime`        | [`abstime::Abstime`]                   |
//! | `sedona.util.ArrayUtil`      | [`array_util`]                         |
//! | `sedona.util.Base64`         | [`base64`]                             |
//! | `sedona.util.FileUtil`       | [`file_util`]                          |
//! | `sedona.util.Log`            | [`log::Log`]                           |
//! | `sedona.util.TextUtil`       | [`text_util`]                          |
//! | `sedona.util.UserUtil`       | [`user_util`]                          |
//! | `sedona.util.VendorUtil`     | [`vendor_util`]                        |
//! | `sedona.util.Version`        | [`version::Version`]                   |
//! | `sedona.util.sedonadev.*`    | [`sedonadev`]                          |
//!
//! JDK stand-ins, each implemented here because the port must reproduce the JDK's exact
//! behaviour and no small mainstream crate does:
//!
//! * [`java`]: `Float.toString`, `Double.toString`, `Float.parseFloat`, `Double.parseDouble`,
//!   `Integer.toHexString`, `String.hashCode`, `String.trim`, `Character.isWhitespace`,
//!   UTF-16 string helpers.
//! * [`properties`]: `java.util.Properties.load`.
//! * [`time_zone`]: the subset of `java.util.TimeZone` / `GregorianCalendar` used by `Abstime`,
//!   with the zone names of `SimpleDateFormat` (generated tables in `time_zone_names`).
//! * [`locale`]: the JDK's default format locale, which selects those names.
//! * [`java_hash_map`]: the iteration order of `java.util.HashMap<String, V>`.
//! * [`zip`]: the subset of `java.util.zip` (`ZipFile`, `ZipInputStream`, `ZipOutputStream`).
//! * [`crc32`]: `java.util.zip.CRC32`.
//! * [`sha1`]: `MessageDigest.getInstance("SHA-1")`.

pub mod abstime;
pub mod array_util;
pub mod base64;
pub mod crc32;
pub mod file_util;
pub mod java;
pub mod java_hash_map;
pub mod locale;
pub mod locale_case;
pub mod log;
pub mod properties;
pub mod sedonadev;
pub mod sha1;
pub mod text_util;
pub mod time_zone;
mod time_zone_names;
mod time_zone_rules;
pub mod user_util;
pub mod vendor_util;
pub mod version;
pub mod zip;

pub use abstime::Abstime;
pub use log::Log;
pub use properties::Properties;
pub use time_zone::TimeZone;
pub use version::Version;

use std::fmt;

/// The Rust stand-in for a thrown Java exception.
///
/// The original code throws a handful of JDK exception classes with messages that end up in
/// tool output, sometimes via `getMessage()` and sometimes via `toString()` (which prefixes
/// the class name).  `Exception` keeps both pieces so either rendering can be reproduced:
/// `Display` is `getMessage()` (or the class name when there is no message) and
/// [`Exception::to_java_string`] is `Throwable.toString()`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exception {
    /// Fully qualified Java class name, e.g. `java.lang.IllegalArgumentException`.
    pub class: &'static str,
    /// `getMessage()`; `None` for exceptions constructed without a message.
    pub msg: Option<String>,
}

/// Result alias used throughout `sedona.util`.
pub type Result<T> = std::result::Result<T, Exception>;

impl Exception {
    pub fn new(class: &'static str, msg: impl Into<String>) -> Self {
        Exception { class, msg: Some(msg.into()) }
    }

    /// An exception without a message (`new Foo()`).
    pub fn bare(class: &'static str) -> Self {
        Exception { class, msg: None }
    }

    /// `new Exception(msg)`
    pub fn exception(msg: impl Into<String>) -> Self {
        Self::new("java.lang.Exception", msg)
    }

    /// `new RuntimeException(msg)`
    pub fn runtime(msg: impl Into<String>) -> Self {
        Self::new("java.lang.RuntimeException", msg)
    }

    /// `new IllegalArgumentException(msg)`
    pub fn illegal_argument(msg: impl Into<String>) -> Self {
        Self::new("java.lang.IllegalArgumentException", msg)
    }

    /// `new IllegalStateException(msg)`
    pub fn illegal_state(msg: impl Into<String>) -> Self {
        Self::new("java.lang.IllegalStateException", msg)
    }

    /// `new NumberFormatException(msg)`
    pub fn number_format(msg: impl Into<String>) -> Self {
        Self::new("java.lang.NumberFormatException", msg)
    }

    /// `new IOException(msg)`
    pub fn io(msg: impl Into<String>) -> Self {
        Self::new("java.io.IOException", msg)
    }

    /// `new EOFException()`
    pub fn eof() -> Self {
        Self::bare("java.io.EOFException")
    }

    /// `StringIndexOutOfBoundsException` / `ArrayIndexOutOfBoundsException` stand-in.
    pub fn index_out_of_bounds(msg: impl Into<String>) -> Self {
        Self::new("java.lang.IndexOutOfBoundsException", msg)
    }

    /// `Throwable.getMessage()`, with `null` rendered as the empty string.
    pub fn message(&self) -> &str {
        self.msg.as_deref().unwrap_or("")
    }

    /// `Throwable.toString()`: `<class>` or `<class>: <message>`.
    pub fn to_java_string(&self) -> String {
        match &self.msg {
            Some(m) => format!("{}: {}", self.class, m),
            None => self.class.to_string(),
        }
    }
}

impl fmt::Display for Exception {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.msg {
            Some(m) => f.write_str(m),
            None => f.write_str(self.class),
        }
    }
}

impl std::error::Error for Exception {}

/// The `java.io.FileNotFoundException` that `new FileInputStream(file)` /
/// `new FileOutputStream(file)` throw when the open fails: `<path> (<reason>)`, where the
/// reason is the OS error text without Rust's ` (os error N)` suffix.
pub fn file_not_found(file: &std::path::Path, e: &std::io::Error) -> Exception {
    let text = e.to_string();
    let reason = match text.rfind(" (os error ") {
        Some(i) if e.raw_os_error().is_some() => text[..i].to_string(),
        _ => text,
    };
    Exception::new("java.io.FileNotFoundException", format!("{} ({})", file.display(), reason))
}

/// `new FileInputStream(file)`: open a file for reading.  Unlike `File::open` on Unix, a
/// directory fails to open (`<path> (Is a directory)`), as it does in the JDK.
pub fn open_input(file: &std::path::Path) -> Result<std::fs::File> {
    let f = std::fs::File::open(file).map_err(|e| file_not_found(file, &e))?;
    if f.metadata().is_ok_and(|m| m.is_dir()) {
        return Err(Exception::new("java.io.FileNotFoundException", format!("{} (Is a directory)", file.display())));
    }
    Ok(f)
}

/// `new FileOutputStream(file)`: create or truncate a file for writing.
pub fn create_output(file: &std::path::Path) -> Result<std::fs::File> {
    std::fs::File::create(file).map_err(|e| file_not_found(file, &e))
}

impl From<std::io::Error> for Exception {
    fn from(e: std::io::Error) -> Self {
        let class = match e.kind() {
            std::io::ErrorKind::UnexpectedEof => "java.io.EOFException",
            std::io::ErrorKind::NotFound => "java.io.FileNotFoundException",
            _ => "java.io.IOException",
        };
        Exception { class, msg: Some(e.to_string()) }
    }
}

impl From<Exception> for std::io::Error {
    fn from(e: Exception) -> Self {
        let kind = match e.class {
            "java.io.EOFException" => std::io::ErrorKind::UnexpectedEof,
            "java.io.FileNotFoundException" => std::io::ErrorKind::NotFound,
            "java.io.IOException" => std::io::ErrorKind::Other,
            _ => std::io::ErrorKind::InvalidData,
        };
        std::io::Error::new(kind, e.to_string())
    }
}
