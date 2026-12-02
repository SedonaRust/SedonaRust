//! Port of package `sedona.offline`: the app model behind `.sax` (XML) and `.sab` (binary)
//! application files.
//!
//! | Java                              | Rust                                   |
//! |-----------------------------------|----------------------------------------|
//! | `sedona.offline.OfflineApp`       | [`offline_app`]: [`OfflineApp`]        |
//! | `sedona.offline.OfflineComponent` | [`offline_component`]: [`OfflineComponent`], [`CompRef`] |
//! | `sedona.offline.OfflineLink`      | [`offline_link`]: [`OfflineLink`]      |
//!
//! # Object graph
//!
//! In the original every component points at its app, its parent and its children, links
//! point at components, and `OfflineApp` is itself the root `OfflineComponent`.  Here the
//! [`OfflineApp`] owns all mounted components in an arena and hands out [`CompRef`]
//! handles; everything that needs the tree is a method of the app taking a handle:
//!
//! ```text
//! OfflineComponent kid = app.add(parent, new OfflineComponent(type, "x"));   // Java
//! kid.setInt("in", 3);  kid.path();  kid.children();  app.remove(kid);
//!
//! let kid = app.add(parent, OfflineComponent::with_name(type, "x")?)?;        // Rust
//! app.comp_mut(kid).set_int_named("in", 3)?;  app.path(kid)?;  app.children(kid);  app.remove(kid)?;
//! ```
//!
//! * A component that is not mounted is a plain owned [`OfflineComponent`] value;
//!   [`OfflineApp::add`] moves it into the app and [`OfflineApp::remove`] gives it back.
//! * The app's own component (id 0, type `sys::App`) is [`OfflineApp::root`];
//!   `OfflineApp` also implements [`Component`](crate::Component) itself by delegating to
//!   it, so `app.set_str_named("appName", ..)` reads as in the original.
//! * A handle is not the component id: ids are unassigned (-1) while an XML file is being
//!   decoded, and a corrupt binary file can describe trees whose ids are inconsistent.
//!
//! # Databases
//!
//! Decoding resolves the schema against the manifest database.  As elsewhere in the crate
//! the functions named as in the original use the process-wide one
//! ([`ManifestDb::global`](crate::manifest::ManifestDb::global), rooted at
//! [`env::home`](crate::env::home)), and each has a `_from` variant taking a database.
//!
//! # Errors
//!
//! [`OfflineError`] keeps the original's distinction between an `XException` (which has
//! the location of the offending element; the compiler reports it as an error at that
//! location) and every other exception (which the compiler reports as "Cannot load app
//! file" / "Cannot save app file").

pub mod offline_app;
pub mod offline_component;
pub mod offline_link;

pub use offline_app::OfflineApp;
pub use offline_component::{CompRef, OfflineComponent};
pub use offline_link::OfflineLink;

use crate::schema::SchemaError;
use crate::util::Exception;
use crate::xml::{XException, XLocation};
use std::fmt;

/// What decoding or encoding an app can fail with.
#[derive(Debug, Clone, PartialEq)]
pub enum OfflineError {
    /// A `sedona.xml.XException`.
    Xml(XException),
    /// Any other exception (`IOException`, `IllegalStateException`, a missing kit
    /// manifest, ...).
    Other(Exception),
}

/// Result alias of this package.
pub type Result<T> = std::result::Result<T, OfflineError>;

impl OfflineError {
    /// `getMessage()` (without the location), with `null` rendered as the empty string.
    pub fn message(&self) -> String {
        match self {
            OfflineError::Xml(e) => e.msg.clone(),
            OfflineError::Other(e) => e.message().to_string(),
        }
    }

    /// `Throwable.toString()`
    pub fn to_java_string(&self) -> String {
        match self {
            OfflineError::Xml(e) => e.to_java_string(),
            OfflineError::Other(e) => e.to_java_string(),
        }
    }

    /// The Java class of the exception.
    pub fn class(&self) -> &'static str {
        match self {
            OfflineError::Xml(e) => e.class,
            OfflineError::Other(e) => e.class,
        }
    }

    /// The location of an `XException`.
    pub fn location(&self) -> Option<&XLocation> {
        match self {
            OfflineError::Xml(e) => e.location.as_ref(),
            OfflineError::Other(_) => None,
        }
    }

    /// Is this the original's `XException` (as opposed to any other exception).
    pub fn is_xml(&self) -> bool {
        matches!(self, OfflineError::Xml(_))
    }
}

impl fmt::Display for OfflineError {
    /// The message; an `XException` is followed by ` [<location>]`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OfflineError::Xml(e) => e.fmt(f),
            OfflineError::Other(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for OfflineError {}

impl From<XException> for OfflineError {
    /// The XML code reports exceptions of other classes (`EOFException`, ...) through
    /// `XException` too; only a real `sedona.xml.XException` stays one.
    fn from(e: XException) -> OfflineError {
        if e.class == "sedona.xml.XException" {
            OfflineError::Xml(e)
        } else {
            OfflineError::Other(e.into())
        }
    }
}

impl From<Exception> for OfflineError {
    fn from(e: Exception) -> OfflineError {
        OfflineError::Other(e)
    }
}

impl From<SchemaError> for OfflineError {
    fn from(e: SchemaError) -> OfflineError {
        match e {
            SchemaError::Xml(e) => OfflineError::Xml(e),
            other => OfflineError::Other(other.into()),
        }
    }
}

impl From<std::io::Error> for OfflineError {
    fn from(e: std::io::Error) -> OfflineError {
        OfflineError::Other(crate::value::io_ex(e))
    }
}

impl From<OfflineError> for Exception {
    fn from(e: OfflineError) -> Exception {
        match e {
            OfflineError::Xml(e) => e.into(),
            OfflineError::Other(e) => e,
        }
    }
}

pub(crate) fn null_pointer() -> Exception {
    Exception::bare("java.lang.NullPointerException")
}

pub(crate) fn null_pointer_msg(msg: &str) -> Exception {
    Exception::new("java.lang.NullPointerException", msg)
}

/// What the original does on a cyclic tree read from a corrupt binary file is loop until
/// the JVM is out of memory; the port stops with this instead.
pub(crate) fn out_of_memory() -> Exception {
    Exception::new("java.lang.OutOfMemoryError", "Java heap space")
}
