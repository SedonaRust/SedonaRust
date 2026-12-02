//! The stand-in for a thrown Java exception (no Java counterpart).
//!
//! The harness only ever reports an exception by printing it (`log.error(msg, e)`,
//! `e.printStackTrace()`), so a [`Throwable`] is its `Throwable.toString()`:
//! `<class>` or `<class>: <message>`.  The places where the original catches a specific
//! class (`catch (DaspException e)`, `catch (SoxException e)`) inspect the
//! [`sedona_sox::Error`] before it is converted.

use std::fmt;
use std::sync::Arc;

/// A thrown Java exception, as its `toString()`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Throwable(String);

impl Throwable {
    /// An exception of the given class with an optional message.
    pub fn new(class: &str, msg: Option<&str>) -> Throwable {
        match msg {
            Some(m) => Throwable(format!("{}: {}", class, m)),
            None => Throwable(class.to_string()),
        }
    }

    /// `new TestException(msg)` (`sedonac.test.TestException`, what a failed verify throws).
    pub fn test_exception(msg: &str) -> Throwable {
        Throwable::new("sedonac.test.TestException", Some(msg))
    }

    /// Dereferencing `null`.
    pub fn npe() -> Throwable {
        Throwable::new("java.lang.NullPointerException", None)
    }

    /// A JDK 21 "helpful" `NullPointerException` for `<receiver>.<method>(...)` with a `null`
    /// receiver: `Cannot invoke "<method>" because "<receiver>" is null` (`method` is the
    /// JVM's rendering of the callee, e.g. `sedona.sox.SoxClient.close()`).
    pub fn npe_invoke(method: &str, receiver: &str) -> Throwable {
        Throwable::new(
            "java.lang.NullPointerException",
            Some(&format!("Cannot invoke \"{}\" because \"{}\" is null", method, receiver)),
        )
    }

    /// `new IllegalStateException(msg)`
    pub fn illegal_state(msg: &str) -> Throwable {
        Throwable::new("java.lang.IllegalStateException", Some(msg))
    }

    /// `array[index]` out of bounds (the JDK 21 message).
    pub fn array_index(index: usize, len: usize) -> Throwable {
        Throwable::new(
            "java.lang.ArrayIndexOutOfBoundsException",
            Some(&format!("Index {} out of bounds for length {}", index, len)),
        )
    }

    /// What a `catch (Throwable e)` makes of a Rust panic (a bug of the port: the original
    /// has no such path).  The payload's text, as a `java.lang.Error`.
    pub fn from_panic(payload: Box<dyn std::any::Any + Send>) -> Throwable {
        let msg = match payload.downcast::<String>() {
            Ok(s) => *s,
            Err(p) => match p.downcast::<&'static str>() {
                Ok(s) => s.to_string(),
                Err(_) => "panic".to_string(),
            },
        };
        Throwable::new("java.lang.Error", Some(&msg))
    }

    /// `Throwable.toString()`
    pub fn to_java_string(&self) -> &str {
        &self.0
    }

    /// `e.printStackTrace()`: `toString()` on standard error (no frames).
    pub fn print_stack_trace(&self) {
        crate::cli::write_err(&format!("{}\n", self.0));
    }
}

impl fmt::Display for Throwable {
    /// `toString()`: what `Log.log` prints for the exception.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<sedona_sox::Error> for Throwable {
    fn from(e: sedona_sox::Error) -> Throwable {
        Throwable(e.to_java_string())
    }
}

impl From<sedona::util::Exception> for Throwable {
    fn from(e: sedona::util::Exception) -> Throwable {
        Throwable(e.to_java_string())
    }
}

impl From<sedona::SchemaError> for Throwable {
    fn from(e: sedona::SchemaError) -> Throwable {
        Throwable(e.to_java_string())
    }
}

impl From<sedona::xml::XException> for Throwable {
    fn from(e: sedona::xml::XException) -> Throwable {
        Throwable(e.to_java_string())
    }
}

impl From<sedona::offline::OfflineError> for Throwable {
    fn from(e: sedona::offline::OfflineError) -> Throwable {
        Throwable(e.to_java_string())
    }
}

impl From<sedonac::compiler_exception::CompilerError> for Throwable {
    fn from(e: sedonac::compiler_exception::CompilerError) -> Throwable {
        Throwable(e.to_java_string())
    }
}

/// The result of anything that can throw.
pub type Result<T> = std::result::Result<T, Throwable>;

/// A reference that must not be `null` (else `NullPointerException`).
pub fn non_null<T>(o: Option<T>) -> Result<T> {
    o.ok_or_else(Throwable::npe)
}

/// `array[index]`
pub fn index<T: Clone>(array: &[T], i: usize) -> Result<T> {
    array.get(i).cloned().ok_or_else(|| Throwable::array_index(i, array.len()))
}

/// Shorthand for a component handle.
pub type Comp = Arc<sedona_sox::sox::SoxComponent>;
