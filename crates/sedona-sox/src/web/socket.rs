//! The JDK socket behaviour `WebServer` relies on (`java.net.ServerSocket`, `Socket`
//! streams as implemented by `sun.nio.ch.NioSocketImpl` and `sun.nio.ch.Net`).  Owner:
//! track (b).
//!
//! Not a Java class of the original: the parts of the JDK the toy server sees, so that it
//! opens, reads, writes and fails as the original does:
//!
//! - [`open_server_socket`]: `new ServerSocket(port)` — an IPv6 socket when the host has
//!   IPv6 (`IPV6_V6ONLY` off), `SO_REUSEADDR`, bound to the wildcard address, backlog 50.
//! - [`SocketIo`]: the socket's input and output streams.  I/O errors become the JDK's
//!   exceptions (`java.net.SocketException: Connection reset`, `... Broken pipe`, ...);
//!   after a reset every further read fails with `Connection reset`, as in `NioSocketImpl`.
//! - [`SocketIo::available`]: `Net.available` (`FIONREAD`): what the kernel has queued.

use sedona::util::Exception;
use socket2::{Domain, SockRef, Socket, Type};
use std::cell::{Cell, RefCell};
use std::io::{self, Read, Write};
use std::mem::MaybeUninit;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream};

/// The OS text of an error without Rust's ` (os error N)` suffix (the JDK's `strerror`).
pub(crate) fn os_message(e: &io::Error) -> String {
    let s = e.to_string();
    match s.rfind(" (os error ") {
        Some(i) if e.raw_os_error().is_some() && s.ends_with(')') => s[..i].to_string(),
        _ => s,
    }
}

/// `handleSocketError` of the JDK's `Net.c`: the exception class for an `errno` of
/// `socket`, `bind` or `listen`, with the `strerror` text.
pub(crate) fn net_exception(e: &io::Error) -> Exception {
    let class = match e.raw_os_error() {
        Some(libc::EPROTO) => "java.net.ProtocolException",
        Some(libc::ECONNREFUSED | libc::ETIMEDOUT | libc::ENOTCONN) => "java.net.ConnectException",
        Some(libc::EHOSTUNREACH) => "java.net.NoRouteToHostException",
        Some(libc::EADDRINUSE | libc::EADDRNOTAVAIL | libc::EACCES) => "java.net.BindException",
        _ => "java.net.SocketException",
    };
    Exception::new(class, os_message(e))
}

/// `Net.isIPv6Available()`: an IPv6 stream socket can be created.
fn ipv6_available() -> bool {
    Socket::new(Domain::IPV6, Type::STREAM, None).is_ok()
}

/// `new ServerSocket(port)`; see the module documentation.
pub(crate) fn open_server_socket(port: i32) -> Result<TcpListener, Exception> {
    if !(0..=0xFFFF).contains(&port) {
        return Err(Exception::illegal_argument(format!("Port value out of range: {}", port)));
    }
    let port = port as u16;
    // Net.serverSocket(true): socket0(preferIPv6, stream, reuse=true)
    let v6 = ipv6_available();
    let (domain, addr) = if v6 {
        (Domain::IPV6, SocketAddr::from((Ipv6Addr::UNSPECIFIED, port)))
    } else {
        (Domain::IPV4, SocketAddr::from((Ipv4Addr::UNSPECIFIED, port)))
    };
    let s = Socket::new(domain, Type::STREAM, None).map_err(|e| net_exception(&e))?;
    if v6 {
        s.set_only_v6(false).map_err(|e| net_exception(&e))?;
    }
    s.set_reuse_address(true).map_err(|e| net_exception(&e))?;
    // ServerSocket.bind: impl.bind, then impl.listen(50)
    s.bind(&addr.into()).map_err(|e| net_exception(&e))?;
    s.listen(50).map_err(|e| net_exception(&e))?;
    Ok(s.into())
}

/// `ServerSocket.accept()` failures: `Net.accept` throws a plain `IOException` with the
/// `strerror` text (`NioSocketImpl.accept` does not convert it).
pub(crate) fn accept_exception(e: &io::Error) -> Exception {
    Exception::io(os_message(e))
}

/// The state the input and output streams of one connected socket share.
#[derive(Debug, Default)]
pub struct SocketState {
    /// `NioSocketImpl.connectionReset`
    reset: Cell<bool>,
    /// The JDK exception of the last failed read or write.  The streams report errors as
    /// `io::Error`s (whose conversion to [`Exception`] always yields `java.io.IOException`);
    /// whoever catches the error takes the real one from here.
    error: RefCell<Option<Exception>>,
}

impl SocketState {
    pub fn new() -> SocketState {
        SocketState::default()
    }

    /// The JDK exception of the last failed read or write, if any (cleared).
    pub fn take_error(&self) -> Option<Exception> {
        self.error.borrow_mut().take()
    }

    fn fail(&self, e: Exception) -> io::Error {
        let err = io::Error::other(e.to_java_string());
        *self.error.borrow_mut() = Some(e);
        err
    }
}

/// `socket.getInputStream()` / `socket.getOutputStream()` of one connected socket; see
/// the module documentation.  Both streams use the same descriptor, as in the JDK (no
/// `dup`).
#[derive(Debug, Clone, Copy)]
pub struct SocketIo<'a> {
    pub(crate) s: &'a TcpStream,
    pub(crate) state: &'a SocketState,
}

impl<'a> SocketIo<'a> {
    pub fn new(s: &'a TcpStream, state: &'a SocketState) -> SocketIo<'a> {
        SocketIo { s, state }
    }

    /// `NioSocketImpl.available()` (`Net.available`, i.e. `FIONREAD`): the bytes queued in
    /// the kernel.  Without `unsafe` this peeks (`MSG_PEEK | MSG_DONTWAIT`, so the
    /// descriptor's blocking mode is left alone) into `buf`, growing it until the peek
    /// comes back short of full, so the count is not capped.  End of stream, a pending
    /// error and "nothing yet" count as 0, as `FIONREAD` reports them.
    pub(crate) fn available(&self, buf: &mut Vec<MaybeUninit<u8>>) -> usize {
        if self.state.reset.get() {
            // a reset connection has nothing queued
            return 0;
        }
        if buf.is_empty() {
            buf.resize(64 * 1024, MaybeUninit::uninit());
        }
        let sock = SockRef::from(self.s);
        loop {
            match sock.recv_with_flags(buf, libc::MSG_PEEK | libc::MSG_DONTWAIT) {
                Ok(n) if n == buf.len() && n < i32::MAX as usize => {
                    let grown = (buf.len() * 2).min(i32::MAX as usize);
                    buf.resize(grown, MaybeUninit::uninit());
                }
                Ok(n) => return n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => return 0,
            }
        }
    }
}

impl Read for SocketIo<'_> {
    /// `NioSocketImpl.implRead`: `ECONNRESET`/`EPIPE` (the native code's
    /// `ConnectionResetException`) mark the connection reset and fail with
    /// `SocketException("Connection reset")`; other errors fail with a `SocketException`
    /// carrying the `strerror` text.
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.state.reset.get() {
            return Err(self.state.fail(Exception::new("java.net.SocketException", "Connection reset")));
        }
        loop {
            match (&*self.s).read(buf) {
                Ok(n) => return Ok(n),
                // the JDK retries EINTR
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => {
                    let exc = match e.raw_os_error() {
                        Some(libc::ECONNRESET | libc::EPIPE) => {
                            self.state.reset.set(true);
                            Exception::new("java.net.SocketException", "Connection reset")
                        }
                        _ => Exception::new("java.net.SocketException", os_message(&e)),
                    };
                    return Err(self.state.fail(exc));
                }
            }
        }
    }
}

impl Write for SocketIo<'_> {
    /// `NioSocketImpl.implWrite`: errors fail with a `SocketException` carrying the
    /// `strerror` text (`Broken pipe`, `Connection reset by peer`, ...).
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        loop {
            match (&*self.s).write(buf) {
                Ok(n) => return Ok(n),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(self.state.fail(Exception::new("java.net.SocketException", os_message(&e)))),
            }
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errno_to_jdk_exception() {
        let e = io::Error::from_raw_os_error(libc::EADDRINUSE);
        assert_eq!(net_exception(&e).to_java_string(), "java.net.BindException: Address already in use");
        let e = io::Error::from_raw_os_error(libc::EINVAL);
        assert_eq!(net_exception(&e).to_java_string(), "java.net.SocketException: Invalid argument");
        let e = io::Error::from_raw_os_error(libc::EMFILE);
        assert_eq!(accept_exception(&e).to_java_string(), "java.io.IOException: Too many open files");
    }

    #[test]
    fn bind_in_use_is_bind_exception() {
        let a = open_server_socket(0).unwrap();
        let port = a.local_addr().unwrap().port() as i32;
        let e = open_server_socket(port).unwrap_err();
        assert_eq!(e.to_java_string(), "java.net.BindException: Address already in use");
        assert_eq!(open_server_socket(70000).unwrap_err().to_java_string(), "java.lang.IllegalArgumentException: Port value out of range: 70000");
    }

    /// A pair of connected sockets whose receiving end buffers several megabytes.
    fn pair() -> (TcpStream, TcpStream) {
        let l = Socket::new(Domain::IPV4, Type::STREAM, None).unwrap();
        l.set_recv_buffer_size(4 * 1024 * 1024).unwrap();
        l.bind(&SocketAddr::from((Ipv4Addr::LOCALHOST, 0)).into()).unwrap();
        l.listen(1).unwrap();
        let l: TcpListener = l.into();
        let c = TcpStream::connect(l.local_addr().unwrap()).unwrap();
        let (s, _) = l.accept().unwrap();
        (c, s)
    }

    #[test]
    fn available_is_not_capped() {
        let (c, s) = pair();
        let st = SocketState::new();
        let io = SocketIo::new(&s, &st);
        let mut buf = Vec::new();
        assert_eq!(io.available(&mut buf), 0);
        let n = 1_000_000;
        let w = std::thread::spawn(move || {
            let mut c = c;
            c.write_all(&vec![b'x'; n]).unwrap();
            c
        });
        // wait until everything is queued at the receiver
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        let mut got = 0;
        while std::time::Instant::now() < deadline {
            got = io.available(&mut buf);
            if got == n {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(got, n);
        // nothing was consumed, and the socket is still blocking
        let mut b = [0u8; 4];
        assert_eq!((&s).read(&mut b).unwrap(), 4);
        let _c = w.join().unwrap();
    }

    #[test]
    fn reset_by_peer_is_connection_reset() {
        let (c, s) = pair();
        SockRef::from(&c).set_linger(Some(std::time::Duration::ZERO)).unwrap();
        drop(c); // RST
        std::thread::sleep(std::time::Duration::from_millis(100));
        let st = SocketState::new();
        let mut io = SocketIo::new(&s, &st);
        let mut b = [0u8; 4];
        assert!(io.read(&mut b).is_err());
        assert_eq!(st.take_error().unwrap().to_java_string(), "java.net.SocketException: Connection reset");
        // sticky, as NioSocketImpl.connectionReset
        assert!(io.read(&mut b).is_err());
        assert_eq!(st.take_error().unwrap().to_java_string(), "java.net.SocketException: Connection reset");
        // writing to a reset connection: the strerror text
        let mut failed = false;
        for _ in 0..10 {
            if io.write(b"x").is_err() {
                failed = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(failed);
        let e = st.take_error().unwrap().to_java_string();
        assert!(e == "java.net.SocketException: Broken pipe" || e == "java.net.SocketException: Connection reset by peer", "{}", e);
    }
}
