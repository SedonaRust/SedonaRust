//! Port of package `sedona.web`: HTTP header/message helpers, the binary (UDP) HTTP
//! encoding, and a toy HTTP server.  Owner: track (b).  Independent of `dasp` and `sox`.
//!
//! | Java          | Rust                                   |
//! |---------------|----------------------------------------|
//! | `ByteUtil`    | [`byte_util`] (free functions)         |
//! | `Cache`       | [`cache::Cache`]                       |
//! | `CacheItem`   | [`cache_item::CacheItem`]              |
//! | `WebMsg`      | [`web_msg::WebMsg`]                    |
//! | `WebReq`      | [`web_req::WebReq`] (derefs to `WebMsg`) |
//! | `WebRes`      | [`web_res::WebRes`] (derefs to `WebMsg`) |
//! | `WebServer`   | [`web_server::WebServer`], [`web_server::main`] |
//! | `WebUtil` (+ the `Compressor` classes) | [`web_util`] (free functions), [`web_util::Compressor`] |
//! | `java.io.InputStream` (`read()`, `read(byte[])`, `available()`) | trait [`input_stream::InputStream`] |
//!
//! Errors are the JDK's `IOException`s, so this module uses `sedona::util::Result`
//! (`sedona::util::Exception`), which converts into [`crate::Error`] where needed.

pub mod byte_util;
pub mod cache;
pub mod cache_item;
pub mod input_stream;
pub mod socket;
pub mod web_msg;
pub mod web_req;
pub mod web_res;
pub mod web_server;
pub mod web_util;

pub use cache::Cache;
pub use cache_item::CacheItem;
pub use input_stream::InputStream;
pub use web_msg::WebMsg;
pub use web_req::WebReq;
pub use web_res::WebRes;
pub use web_server::WebServer;

#[cfg(test)]
mod corpus_tests;

use std::cell::RefCell;
use std::io::Write;

thread_local! {
    /// When set, [`out_print`] appends here instead of writing to stdout (unit tests compare
    /// what the original prints on `System.out`).
    static CAPTURE: RefCell<Option<Vec<u8>>> = const { RefCell::new(None) };
}

/// `System.out.print(s)` for the web classes: stdout, or this thread's capture buffer.
pub(crate) fn out_print(s: &str) {
    let captured = CAPTURE.with(|c| match c.borrow_mut().as_mut() {
        Some(buf) => {
            buf.extend_from_slice(s.as_bytes());
            true
        }
        None => false,
    });
    if !captured {
        let stdout = std::io::stdout();
        let mut lock = stdout.lock();
        // System.out (a PrintStream) swallows I/O errors
        let _ = lock.write_all(s.as_bytes());
        let _ = lock.flush();
    }
}

/// `System.out.println(s)` (`line.separator` is `\n` on the hosts the port supports).
pub(crate) fn out_println(s: &str) {
    out_print(&format!("{}\n", s));
}

/// Run `f` with this thread's [`out_print`] output captured; returns `f`'s result and
/// the captured text.
#[cfg(test)]
pub(crate) fn capture_stdout<R>(f: impl FnOnce() -> R) -> (R, String) {
    let prev = CAPTURE.with(|c| c.borrow_mut().replace(Vec::new()));
    let r = f();
    let buf = CAPTURE.with(|c| std::mem::replace(&mut *c.borrow_mut(), prev)).unwrap_or_default();
    (r, String::from_utf8_lossy(&buf).into_owned())
}
