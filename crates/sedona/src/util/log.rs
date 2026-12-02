//! Port of `sedona.util.Log`.

use super::abstime::Abstime;
use std::fmt::Display;
use std::io::Write;
use std::sync::Mutex;

/// Log is responsible for outputting messages.
///
/// A line looks like `[12:34:56 29-Feb-00 UTC] [info] [name] message`.
pub struct Log {
    pub name: String,
    /// Where the lines go: `None` is standard output (the default), otherwise the given
    /// writer.
    pub out: Option<Mutex<Box<dyn Write + Send>>>,
    /// Messages below this severity are dropped.  Defaults to [`Log::INFO`].
    pub severity: i32,
}

impl Log {
    pub const ERROR: i32 = 4;
    pub const WARN: i32 = 3;
    pub const INFO: i32 = 2;
    pub const DEBUG: i32 = 1;
    pub const SILENT: i32 = 0;

    /// A log writing to standard output.
    pub fn new(name: &str) -> Log {
        Log { name: name.to_string(), out: None, severity: Log::INFO }
    }

    /// A log writing to the given writer.
    pub fn with_out(name: &str, out: Box<dyn Write + Send>) -> Log {
        Log { name: name.to_string(), out: Some(Mutex::new(out)), severity: Log::INFO }
    }

    pub fn severity_to_string(severity: i32) -> String {
        match severity {
            Log::ERROR => "error".to_string(),
            Log::WARN => "warn".to_string(),
            Log::INFO => "info".to_string(),
            Log::DEBUG => "debug".to_string(),
            _ => format!("Unknown({})", severity),
        }
    }

    pub fn is_error(&self) -> bool {
        self.severity >= Log::ERROR
    }

    pub fn is_warn(&self) -> bool {
        self.severity >= Log::WARN
    }

    pub fn is_info(&self) -> bool {
        self.severity >= Log::INFO
    }

    pub fn is_debug(&self) -> bool {
        self.severity >= Log::DEBUG
    }

    pub fn error(&self, msg: &str) {
        self.log(Log::ERROR, msg, None);
    }

    pub fn error_ex(&self, msg: &str, ex: &dyn Display) {
        self.log(Log::ERROR, msg, Some(ex));
    }

    pub fn warn(&self, msg: &str) {
        self.log(Log::WARN, msg, None);
    }

    pub fn warn_ex(&self, msg: &str, ex: &dyn Display) {
        self.log(Log::WARN, msg, Some(ex));
    }

    pub fn info(&self, msg: &str) {
        self.log(Log::INFO, msg, None);
    }

    pub fn info_ex(&self, msg: &str, ex: &dyn Display) {
        self.log(Log::INFO, msg, Some(ex));
    }

    pub fn debug(&self, msg: &str) {
        self.log(Log::DEBUG, msg, None);
    }

    pub fn debug_ex(&self, msg: &str, ex: &dyn Display) {
        self.log(Log::DEBUG, msg, Some(ex));
    }

    /// Write one line if `severity` is at least this log's severity.  Where the original
    /// prints the exception's stack trace, the error's `Display` text is printed on its own
    /// line.
    pub fn log(&self, severity: i32, msg: &str, ex: Option<&dyn Display>) {
        if severity < self.severity {
            return;
        }
        let mut text = format!("[{}] [{}] [{}] {}\n", Abstime::now(), Log::severity_to_string(severity), self.name, msg);
        if let Some(ex) = ex {
            text.push_str(&format!("{}\n", ex));
        }
        // like PrintStream, output errors are swallowed
        match &self.out {
            None => {
                let stdout = std::io::stdout();
                let mut lock = stdout.lock();
                let _ = lock.write_all(text.as_bytes());
                let _ = lock.flush();
            }
            Some(out) => {
                if let Ok(mut w) = out.lock() {
                    let _ = w.write_all(text.as_bytes());
                    let _ = w.flush();
                }
            }
        }
    }
}

impl std::fmt::Debug for Log {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Log").field("name", &self.name).field("severity", &self.severity).finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[derive(Clone, Default)]
    struct Shared(Arc<Mutex<Vec<u8>>>);

    impl Write for Shared {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn severities() {
        assert_eq!(Log::severity_to_string(Log::ERROR), "error");
        assert_eq!(Log::severity_to_string(Log::WARN), "warn");
        assert_eq!(Log::severity_to_string(Log::INFO), "info");
        assert_eq!(Log::severity_to_string(Log::DEBUG), "debug");
        assert_eq!(Log::severity_to_string(0), "Unknown(0)");
        assert_eq!(Log::severity_to_string(9), "Unknown(9)");
        let log = Log::new("x");
        assert!(log.is_info() && log.is_debug() && !log.is_warn() && !log.is_error());
    }

    #[test]
    fn output() {
        let sink = Shared::default();
        let mut log = Log::with_out("test", Box::new(sink.clone()));
        log.debug("dropped");
        log.info("hello");
        log.warn_ex("careful", &"boom");
        log.severity = Log::ERROR;
        log.warn("dropped too");
        log.error("bad");
        let text = String::from_utf8(sink.0.lock().unwrap().clone()).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 4, "{}", text);
        assert!(lines[0].starts_with('[') && lines[0].ends_with("] [info] [test] hello"), "{}", lines[0]);
        assert!(lines[1].ends_with("] [warn] [test] careful"));
        assert_eq!(lines[2], "boom");
        assert!(lines[3].ends_with("] [error] [test] bad"));
    }
}
