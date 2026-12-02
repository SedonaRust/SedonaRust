//! `System.out.println` / `System.err.println` for the library paths.
//!
//! A Java `PrintStream` never throws: a write error (a closed pipe, `EPIPE`) only sets its
//! error flag.  Rust's `println!` / `eprintln!` panic on such an error (Rust ignores
//! `SIGPIPE`), which on a background thread (the `SoxReceiver`, the DASP receiver) would end
//! the thread where the original keeps running.  These write through the locked stream and
//! drop the error, as `PrintStream` does.  Use them through the crate's `jprintln!` /
//! `jeprintln!` macros.

use std::fmt;
use std::io::Write;

/// `System.out.println(..)`: the formatted text and `\n` on stdout, errors ignored.
pub(crate) fn out_println(args: fmt::Arguments<'_>) {
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    let _ = out.write_fmt(args);
    let _ = out.write_all(b"\n");
}

/// `System.err.println(..)`: the formatted text and `\n` on stderr, errors ignored.
pub(crate) fn err_println(args: fmt::Arguments<'_>) {
    let stderr = std::io::stderr();
    let mut err = stderr.lock();
    let _ = err.write_fmt(args);
    let _ = err.write_all(b"\n");
}

#[cfg(test)]
mod tests {
    #[test]
    fn macros_format_like_println() {
        // only checks that the macros expand and accept the println! forms
        jprintln!();
        jprintln!("plain");
        jprintln!("{} {}", 1, "two");
        jeprintln!("{}", "err");
    }
}
