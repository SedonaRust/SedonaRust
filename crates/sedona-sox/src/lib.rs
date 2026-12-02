//! Rust port of `sedona.dasp`, `sedona.sox` and `sedona.web` (the client half of the
//! Sedona device protocols; the server half is Sedona code running in the VM).
//!
//! | Java package   | Rust     | track |
//! |----------------|----------|-------|
//! | `sedona.dasp`  | [`dasp`] | (a)   |
//! | `sedona.web`   | [`web`]  | (b)   |
//! | `sedona.sox`   | [`sox`]  | (c), after (a) |
//!
//! [`error`] (shared, complete) maps the exceptions; [`java`] holds the JDK stand-ins.
//! The design — threads, locks, ownership, the class table, the split between tracks — is
//! in `DESIGN.md` next to `Cargo.toml`.

// All three tracks (dasp, web, sox) are done: no dead-code allowance any more (DESIGN.md §7).

/// `System.out.println(..)` with `println!` syntax; a write error (closed pipe) is ignored
/// as a Java `PrintStream` does, instead of panicking (see [`java::system`]).
macro_rules! jprintln {
    () => {
        $crate::java::system::out_println(format_args!(""))
    };
    ($($arg:tt)*) => {
        $crate::java::system::out_println(format_args!($($arg)*))
    };
}

/// `System.err.println(..)` with `eprintln!` syntax; a write error is ignored (see
/// [`java::system`]).
macro_rules! jeprintln {
    () => {
        $crate::java::system::err_println(format_args!(""))
    };
    ($($arg:tt)*) => {
        $crate::java::system::err_println(format_args!($($arg)*))
    };
}

pub mod dasp;
pub mod error;
pub mod java;
pub mod sox;
pub mod web;

pub use error::{Error, Result};
