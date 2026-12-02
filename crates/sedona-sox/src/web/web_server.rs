//! Port of `sedona.web.WebServer`.  Owner: track (b).
//!
//! NOTE (from the original): this code uses a simplistic I/O and threading modeling which
//! is not suitable for production systems.  This class is intended for simple
//! "out-of-the-box" testing and development.
//!
//! One accept-loop thread plus one thread per connection, as in Java.  `stop` clears the
//! alive flag; like `Thread.interrupt()` in the original it does not unblock a pending
//! `accept`, so the loop ends after the next connection.  The JDK's socket behaviour
//! (`new ServerSocket(port)`, the streams' exceptions, `available()`) is in
//! [`super::socket`].

use super::input_stream::BufferedInputStream;
use super::socket::{accept_exception, open_server_socket, SocketIo, SocketState};
use super::{out_println, WebMsg, WebReq, WebRes};
use sedona::util::{Exception, Result};
use std::io::BufWriter;
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// WebServer implements a simple HTTP server.
#[derive(Debug)]
pub struct WebServer {
    /// Well-known HTTP port (default 80).
    pub port: i32,
    pub(crate) alive: Arc<AtomicBool>,
    pub(crate) thread: Option<JoinHandle<()>>,
}

impl Default for WebServer {
    fn default() -> Self {
        WebServer::new()
    }
}

/// The `OutOfMemoryError` of a failed `Thread.start()` (HotSpot's text).
fn thread_start_error() -> Exception {
    Exception::new(
        "java.lang.OutOfMemoryError",
        "unable to create native thread: possibly out of memory or process/resource limits reached",
    )
}

impl WebServer {
    pub fn new() -> WebServer {
        WebServer { port: 80, alive: Arc::new(AtomicBool::new(true)), thread: None }
    }

    /// Start the web server on its well-known port (`OutOfMemoryError` when the thread
    /// cannot be created, as `Thread.start()` throws).
    pub fn start(&mut self) -> Result<()> {
        self.alive.store(true, Ordering::SeqCst);
        let (port, alive) = (self.port, self.alive.clone());
        let t = thread::Builder::new()
            .spawn(move || WebServer::run_loop(port, alive))
            .map_err(|_| thread_start_error())?;
        self.thread = Some(t);
        Ok(())
    }

    /// Stop the web server on its well-known port.  As in the original
    /// (`thread.interrupt()` on a null `thread`), stopping a server that is not running
    /// fails with a `NullPointerException`, after the alive flag is cleared.
    pub fn stop(&mut self) -> Result<()> {
        self.alive.store(false, Ordering::SeqCst);
        // thread.interrupt() does not end a blocked accept(); the thread is let go
        match self.thread.take() {
            Some(_) => Ok(()),
            None => Err(Exception::new(
                "java.lang.NullPointerException",
                "Cannot invoke \"java.lang.Thread.interrupt()\" because \"this.thread\" is null",
            )),
        }
    }

    /// Main loop: `WebServer: cannot open port <port>: <exception>` or
    /// `WebServer: opened on port <port>`, then accept forever.
    pub(crate) fn run_loop(port: i32, alive: Arc<AtomicBool>) {
        let ss = match open_server_socket(port) {
            Ok(ss) => ss,
            Err(e) => {
                out_println(&format!("WebServer: cannot open port {}: {}", port, e.to_java_string()));
                return;
            }
        };
        out_println(&format!("WebServer: opened on port {}", port));

        while alive.load(Ordering::SeqCst) {
            // catch (Throwable e): a failed accept or thread start is printed and the loop
            // goes on
            let r = ss.accept().map_err(|e| accept_exception(&e)).and_then(|(s, _)| {
                let alive = alive.clone();
                thread::Builder::new()
                    .spawn(move || WebServer::process(s, &alive))
                    .map(|_| ())
                    .map_err(|_| thread_start_error())
            });
            if let Err(e) = r {
                if alive.load(Ordering::SeqCst) {
                    jeprintln!("{}", e.to_java_string());
                }
            }
        }
    }

    /// Process a server request: echo it back as `text/plain`.
    pub(crate) fn process(s: TcpStream, alive: &AtomicBool) {
        let state = SocketState::new();
        let r = (|| -> Result<()> {
            // wrap raw socket streams with buffers for performance
            let mut input = BufferedInputStream::new(SocketIo::new(&s, &state));
            let mut out = BufWriter::with_capacity(8192, SocketIo::new(&s, &state));

            // read request
            let mut req = WebReq::new();
            let read = req.read_text(&mut input);
            let r = read.and_then(|()| {
                // write response
                let mut res = WebRes::new();
                res.set("Content-Type", "text/plain");
                res.write_text(&mut out)?;
                WebMsg::write_line(&mut out, "Here was original request:")?;
                req.write_text(&mut out) // use request as content body
            });
            // the original closes the socket before the buffered stream, so whatever is
            // left unflushed after an error is lost: drop the buffer without flushing
            let _ = out.into_parts();
            r
        })();
        if let Err(e) = r {
            if alive.load(Ordering::SeqCst) {
                // a failed socket read or write reports the JDK's exception for it
                let e = state.take_error().unwrap_or(e);
                jeprintln!("{}", e.to_java_string());
            }
        }
        // finally s.close(): a plain close, no shutdown, so input left unread makes the
        // kernel reset the connection, as it does for the original
        drop(s);
    }
}

/// `WebServer.main`: start on port 80 and sleep forever.
pub fn main(args: &[String]) {
    let _ = args;
    let mut ws = WebServer::new();
    if let Err(e) = ws.start() {
        // main() throws Exception: the JVM reports the uncaught exception and exits with 1
        jeprintln!("Exception in thread \"main\" {}", e.to_java_string());
        std::process::exit(1);
    }
    // Thread.sleep(Long.MAX_VALUE)
    loop {
        thread::sleep(Duration::from_secs(u32::MAX as u64));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stop_without_start_is_npe() {
        let mut ws = WebServer::new();
        let e = ws.stop().unwrap_err();
        assert_eq!(
            e.to_java_string(),
            "java.lang.NullPointerException: Cannot invoke \"java.lang.Thread.interrupt()\" because \"this.thread\" is null"
        );
        assert!(!ws.alive.load(Ordering::SeqCst));
    }

    #[test]
    fn stop_twice_is_npe() {
        let mut ws = WebServer::new();
        ws.port = 0;
        ws.start().unwrap();
        ws.stop().unwrap();
        assert!(ws.stop().is_err());
    }
}
