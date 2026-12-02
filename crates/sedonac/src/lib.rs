//! Rust port of the Sedona compiler `sedonac.jar` (package `sedonac` and its sub-packages).
//!
//! Read `crates/sedonac/DESIGN.md` first: it explains the data model (one arena per object
//! graph, typed ids instead of Java references), the module map (Java class -> Rust item),
//! how errors map, how steps are structured, and the test plan.
//!
//! # Layout
//!
//! One module per Java package, one file per Java class (snake case), as in the original:
//!
//! | Java package          | Rust module      |
//! |-----------------------|------------------|
//! | `sedonac`             | crate root: [`compiler`], [`compiler_step`], [`compiler_log`], [`compiler_exception`], [`location`], [`source_file`], [`cli`] (`Main`) |
//! | `sedonac.ast`         | [`ast`]          |
//! | `sedonac.namespace`   | [`namespace`]    |
//! | `sedonac.ir`          | [`ir`]           |
//! | `sedonac.parser`      | [`parser`]       |
//! | `sedonac.scode`       | [`scode`]        |
//! | `sedonac.steps`       | [`steps`]        |
//! | `sedonac.asm`         | [`asm`]          |
//! | `sedonac.gen`         | [`gen`]          |
//! | `sedonac.analysis`    | [`analysis`]     |
//! | `sedonac.platform`    | [`platform`]     |
//! | `sedonac.translate`   | [`translate`]    |
//! | `sedonac.util`        | [`util`]         |
//! | `sedonac.test`        | [`test`] (the `-test` suite; more in `tests/`) |


/// `System.out.println(...)`: like `println!`, but a write error (for example a closed pipe,
/// EPIPE) is ignored, as Java's `PrintStream` does (it only sets `checkError`).  `println!`
/// would panic, and `cli::catch_java` would turn that into "Internal compiler error".
macro_rules! out_println {
    () => {{
        use std::io::Write as _;
        let _ = writeln!(std::io::stdout().lock());
    }};
    ($($arg:tt)*) => {{
        use std::io::Write as _;
        let _ = writeln!(std::io::stdout().lock(), $($arg)*);
    }};
}

/// `System.out.print(...)`: like `print!`, ignoring write errors (see `out_println!`).
macro_rules! out_print {
    ($($arg:tt)*) => {{
        use std::io::Write as _;
        let _ = write!(std::io::stdout().lock(), $($arg)*);
    }};
}

/// Defines a typed index into one of the arenas (`Copy`, compared by value: two ids are
/// equal exactly when the Java references would be `==`).
macro_rules! define_id {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name(pub u32);

        impl $name {
            /// The position in the arena.
            pub fn index(self) -> usize {
                self.0 as usize
            }
        }
    };
}

pub mod analysis;
pub mod asm;
pub mod ast;
pub mod cli;
pub mod compiler;
pub mod compiler_exception;
pub mod compiler_log;
pub mod compiler_step;
pub mod gen;
pub mod ir;
pub mod java_stack;
pub mod location;
pub mod namespace;
pub mod parser;
pub mod platform;
pub mod scode;
pub mod source_file;
pub mod steps;
pub mod test;
pub mod translate;
pub mod util;

pub use compiler::Compiler;
pub use compiler_exception::{CResult, CompilerError, CompilerException};
pub use compiler_log::CompilerLog;
pub use compiler_step::{CompilerStep, StepState};
pub use location::Location;
pub use namespace::{KitRef, Namespace, SlotRef, TypeRef};
