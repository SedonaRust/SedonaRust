//! The part of `java.io.InputStream` the web classes use.  Owner: track (b).
//!
//! `read()` returns a byte (0..=255) or -1 at the end; `available()` is what can be read
//! without blocking (`WebReq.readText` sizes the body with it).  Implemented for an
//! in-memory stream and for a buffered socket reader (`BufferedInputStream`: the buffered
//! bytes plus what the socket has ready, see [`SocketIo::available`]).

use super::socket::SocketIo;
use std::io::{self, BufRead, Read};
use std::mem::MaybeUninit;

/// See the module documentation.
pub trait InputStream {
    /// `read()`: the next byte, or -1 at the end of the stream.
    fn read(&mut self) -> io::Result<i32>;

    /// `read(byte[])`: up to `b.len()` bytes; the count, or -1 at the end.
    fn read_buf(&mut self, b: &mut [u8]) -> io::Result<i32>;

    /// `available()`
    fn available(&mut self) -> io::Result<usize>;
}

/// `java.io.ByteArrayInputStream`
#[derive(Debug, Clone)]
pub struct ByteArrayInputStream {
    pub(crate) buf: Vec<u8>,
    pub(crate) pos: usize,
}

impl ByteArrayInputStream {
    pub fn new(buf: Vec<u8>) -> ByteArrayInputStream {
        ByteArrayInputStream { buf, pos: 0 }
    }
}

impl InputStream for ByteArrayInputStream {
    fn read(&mut self) -> io::Result<i32> {
        match self.buf.get(self.pos) {
            Some(&b) => {
                self.pos += 1;
                Ok(b as i32)
            }
            None => Ok(-1),
        }
    }

    fn read_buf(&mut self, b: &mut [u8]) -> io::Result<i32> {
        if self.pos >= self.buf.len() {
            return Ok(-1);
        }
        let n = b.len().min(self.buf.len() - self.pos);
        b[..n].copy_from_slice(&self.buf[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n as i32)
    }

    fn available(&mut self) -> io::Result<usize> {
        Ok(self.buf.len() - self.pos)
    }
}

/// `new BufferedInputStream(socket.getInputStream())`
#[derive(Debug)]
pub struct BufferedInputStream<'a> {
    pub(crate) inner: io::BufReader<SocketIo<'a>>,
    /// scratch space of [`SocketIo::available`], kept between calls
    peek: Vec<MaybeUninit<u8>>,
}

impl<'a> BufferedInputStream<'a> {
    pub fn new(stream: SocketIo<'a>) -> BufferedInputStream<'a> {
        // BufferedInputStream's default buffer is 8192 bytes, as is BufReader's
        BufferedInputStream { inner: io::BufReader::with_capacity(8192, stream), peek: Vec::new() }
    }

    /// `SocketInputStream.available()`
    fn socket_available(&mut self) -> usize {
        self.inner.get_ref().available(&mut self.peek)
    }
}

impl InputStream for BufferedInputStream<'_> {
    fn read(&mut self) -> io::Result<i32> {
        let buf = self.inner.fill_buf()?;
        match buf.first() {
            Some(&b) => {
                self.inner.consume(1);
                Ok(b as i32)
            }
            None => Ok(-1),
        }
    }

    /// `BufferedInputStream.read(byte[], 0, len)`: read once (blocking), then keep reading
    /// while the underlying stream has bytes available.
    fn read_buf(&mut self, b: &mut [u8]) -> io::Result<i32> {
        if b.is_empty() {
            return Ok(0);
        }
        let mut n = 0;
        loop {
            let nread = self.inner.read(&mut b[n..])?;
            if nread == 0 {
                return Ok(if n == 0 { -1 } else { n as i32 });
            }
            n += nread;
            if n >= b.len() {
                return Ok(n as i32);
            }
            if self.inner.buffer().is_empty() && self.socket_available() == 0 {
                return Ok(n as i32);
            }
        }
    }

    fn available(&mut self) -> io::Result<usize> {
        let buffered = self.inner.buffer().len();
        // Java: (count - pos) + in.available(), an int sum
        Ok(buffered.saturating_add(self.socket_available()).min(i32::MAX as usize))
    }
}
