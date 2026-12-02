//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   15 Feb 07  Brian Frank  Creation
//

//! Port of `sedonac.CompilerLog` (with the parts of `sedona.util.Log` it inherits).

use crate::compiler_exception::CompilerException;
use std::cell::{Cell, RefCell};
use std::io::Write;

/// ComplerLog is responsible for outputing compiler messages.
///
/// Unlike `sedona.util.Log` it prints the bare message (no severity, timestamp or name).
/// One instance is shared (`Rc`) by a compiler and the compilers it spawns, like the Java
/// reference; hence the interior mutability.
pub struct CompilerLog {
    /// `None` is `System.out`.
    out: Option<RefCell<Box<dyn Write>>>,
    /// Messages below this severity are dropped (`Log.severity`, default `INFO`).
    pub severity: Cell<i32>,
}

impl CompilerLog {
    pub const ERROR: i32 = 4;
    pub const WARN: i32 = 3;
    pub const INFO: i32 = 2;
    pub const DEBUG: i32 = 1;
    pub const SILENT: i32 = 0;

    /// `new CompilerLog()`: logs to standard output.
    pub fn new() -> CompilerLog {
        CompilerLog { out: None, severity: Cell::new(CompilerLog::INFO) }
    }

    /// `new CompilerLog(PrintStream out)`
    pub fn with_out(out: Box<dyn Write>) -> CompilerLog {
        CompilerLog { out: Some(RefCell::new(out)), severity: Cell::new(CompilerLog::INFO) }
    }

    // Log.isXxx compare `severity >= LEVEL` (so isDebug() is true at the default INFO level)
    pub fn is_error(&self) -> bool {
        self.severity.get() >= CompilerLog::ERROR
    }
    pub fn is_warn(&self) -> bool {
        self.severity.get() >= CompilerLog::WARN
    }
    pub fn is_info(&self) -> bool {
        self.severity.get() >= CompilerLog::INFO
    }
    pub fn is_debug(&self) -> bool {
        self.severity.get() >= CompilerLog::DEBUG
    }

    /// `error(CompilerException e)`: logs `e.toLogString()` and the cause.
    pub fn error_exception(&self, e: &CompilerException) {
        self.log(CompilerLog::ERROR, &e.to_log_string(), e.cause.as_deref());
    }

    pub fn error(&self, msg: &str) {
        self.log(CompilerLog::ERROR, msg, None);
    }
    /// `error(String msg, Throwable ex)`; `ex` is the throwable's `toString()`.
    pub fn error_ex(&self, msg: &str, ex: &str) {
        self.log(CompilerLog::ERROR, msg, Some(ex));
    }
    pub fn warn(&self, msg: &str) {
        self.log(CompilerLog::WARN, msg, None);
    }
    pub fn info(&self, msg: &str) {
        self.log(CompilerLog::INFO, msg, None);
    }
    pub fn debug(&self, msg: &str) {
        self.log(CompilerLog::DEBUG, msg, None);
    }

    /// `log(int severity, String msg, Throwable ex)`: skips severity/timestamp/name.
    ///
    /// `ex.printStackTrace(out)` prints the throwable's `toString()` followed by its stack
    /// frames; only the first line can be reproduced.
    pub fn log(&self, severity: i32, msg: &str, ex: Option<&str>) {
        if severity < self.severity.get() {
            return;
        }
        self.println(msg);
        if let Some(ex) = ex {
            self.println(ex);
        }
    }

    /// `out.println(s)`
    pub fn println(&self, s: &str) {
        match &self.out {
            None => {
                let stdout = std::io::stdout();
                let mut lock = stdout.lock();
                let _ = writeln!(lock, "{}", s);
                let _ = lock.flush();
            }
            Some(out) => {
                let mut out = out.borrow_mut();
                let _ = writeln!(out, "{}", s);
            }
        }
    }
}

impl Default for CompilerLog {
    fn default() -> Self {
        CompilerLog::new()
    }
}

impl std::fmt::Debug for CompilerLog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CompilerLog").field("severity", &self.severity.get()).finish()
    }
}
