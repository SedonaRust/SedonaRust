//! Port of `sedona.Buf`.
//!
//! Java overloads every primitive name for reading and writing (`u2()` reads, `u2(int)`
//! writes, `u2(int pos, int v)` writes at a position).  Rust has no overloading, so:
//!
//! | Java                         | Rust                         |
//! |------------------------------|------------------------------|
//! | `u2(v)` (write at `pos`)     | [`Buf::u2`]                  |
//! | `u2(pos, v)` (write at index)| [`Buf::u2_at`]               |
//! | `u2()` (read)                | [`Buf::read_u2`]             |
//! | `read()` / `read(byte[])`    | [`Buf::read`] / [`Buf::read_bytes`] |
//! | `getInputStream()` / `getOutputStream()` | `impl std::io::Read` / `impl std::io::Write` |
//! | `new Buf(byte[])`            | [`Buf::from_bytes`]          |
//! | `Buf.readFrom(File)`         | [`Buf::read_file`]           |
//!
//! `Buf extends Value` in the original; the `Value` side (`typeId`, `encodeString`,
//! `decodeString`, `encodeBinary`, `decodeBinary`) is provided here as inherent methods.

use crate::util::crc32::crc32;
use crate::util::{base64, text_util, Exception};
use std::cmp::Ordering;
use std::fmt;
use std::io::{self, Read, Write};
use std::path::Path;

/// Buf is a dynamically growable byte array which is designed to provide the same semantics
/// as Buf.sedona, InStream.sedona and OutStream.sedona.
///
/// NOTE: if the Buf is being used as a Property value, then you you should treat it as
/// immutable.
#[derive(Debug, Clone)]
pub struct Buf {
    /// Actual number of bytes in the bytes array.
    pub size: usize,
    /// Internal byte array buffer.  Like the Java array, it is usually longer than `size`;
    /// only `bytes[..size]` is content (see [`Buf::as_slice`], [`Buf::trim`]).
    pub bytes: Vec<u8>,
    /// Pos is index for next read or write.
    pub pos: usize,
    /// Flag for big or little endian byte ordering.  Defaults to big endian.
    pub big_endian: bool,
    /// Flag to assert that multi-byte values are aligned.  Defaults to false.
    pub check_alignment: bool,
}

fn eof() -> io::Error {
    io::Error::new(io::ErrorKind::UnexpectedEof, "EOF")
}

impl Default for Buf {
    fn default() -> Self {
        Buf::new()
    }
}

impl Buf {
    ////////////////////////////////////////////////////////////////
    // Constructors
    ////////////////////////////////////////////////////////////////

    /// Create a buffer with an inital capacity of 256 bytes.
    pub fn new() -> Buf {
        Buf::with_capacity(256)
    }

    /// Create a buffer with the specified inital capacity.
    pub fn with_capacity(initial_capacity: usize) -> Buf {
        Buf { size: 0, bytes: vec![0; initial_capacity], pos: 0, big_endian: true, check_alignment: false }
    }

    /// Create a Buf of size `buf.len()` using the specified byte array for the internal
    /// buffer.  The position is set to 0 (the beginning of the Buf).
    pub fn from_bytes(buf: Vec<u8>) -> Buf {
        Buf { size: buf.len(), bytes: buf, pos: 0, big_endian: true, check_alignment: false }
    }

    /// Create a Buf of size `len` using the specified byte array for the internal buffer.
    /// The position is set to 0 (the beginning of the Buf).
    pub fn from_bytes_len(buf: Vec<u8>, len: usize) -> Buf {
        Buf { size: len, bytes: buf, pos: 0, big_endian: true, check_alignment: false }
    }

    ////////////////////////////////////////////////////////////////
    // Value
    ////////////////////////////////////////////////////////////////

    /// `Buf.hashCode()`: derived from the CRC-32 of the content and the size.
    pub fn hash_code(&self) -> i32 {
        let prime: i32 = 31;
        let x = crc32(self.as_slice()) as i64;
        let result = prime.wrapping_mul((x ^ (x >> 32)) as i32);
        prime.wrapping_mul(result).wrapping_add(self.size as i32)
    }

    /// `Buf.compareTo`: compares the `0x[..]` string forms.
    pub fn compare_to(&self, other: &Buf) -> Ordering {
        self.to_string().cmp(&other.to_string())
    }

    /// Get a Base64 encoding of Buf.
    pub fn encode_string(&self) -> String {
        base64::encode(self.as_slice())
    }

    /// Decode a Buf from its String encoding.  The read/write position will be set to 0 in
    /// the resulting Buf.
    pub fn decode_string(s: &str) -> Result<Buf, Exception> {
        Ok(Buf::from_bytes(base64::decode(s)?))
    }

    /// Encode this buffer's content into the binary format expected by Sedona, and write it
    /// to `out`.
    /// ```text
    /// u2  : size
    /// u1[]: bytes
    /// ```
    pub fn encode_binary(&self, out: &mut Buf) {
        out.u2(self.size as i32);
        out.write(self.as_slice());
    }

    /// Decode a binary-encoded Sedona Buf that was encoded in the format used by
    /// [`Buf::encode_binary`].  The `input` Buf is assumed to be positioned at the beginning
    /// of the encoding.
    pub fn decode_binary(input: &mut Buf) -> io::Result<Buf> {
        let size = input.read_u2()? as usize;
        let mut buf = vec![0u8; size];
        if input.read_bytes(&mut buf) != size as i32 {
            return Err(io::Error::new(io::ErrorKind::Other, format!("unexpected end of file {}", size)));
        }
        Ok(Buf::from_bytes(buf))
    }

    /// Decodes a String representation of a Sedona Buf: `0x[<bytes>]` and returns the
    /// equivalent Buf representation.  Whitespace between bytes is allowed.  The position
    /// will be set to 0 in the resulting Buf.
    pub fn from_string(s: &str) -> Result<Buf, Exception> {
        if !s.starts_with("0x[") || !s.ends_with(']') {
            return Err(Exception::illegal_argument(format!("Not a Buf literal: {}", s)));
        }
        let chars: Vec<char> = s.chars().collect();
        let mut buf = Buf::new();
        let mut i = 3;
        while i + 1 < chars.len() {
            let c = chars[i];
            if c == ' ' || c == '\t' || c == '\r' || c == '\n' {
                i += 1;
                continue;
            }
            let hi = text_util::hex_char_to_int(c)?;
            i += 1;
            let lo = text_util::hex_char_to_int(chars[i])?;
            buf.u1((hi << 4) | lo);
            i += 1;
        }
        buf.seek(0);
        Ok(buf)
    }

    ////////////////////////////////////////////////////////////////
    // Access
    ////////////////////////////////////////////////////////////////

    /// Get the size of the Buf.  This is the actual number of bytes of content.
    pub fn size(&self) -> usize {
        self.size
    }

    /// Get the current read/write position.  This is the byte offset at which the next read
    /// or write will occur.
    pub fn pos(&self) -> usize {
        self.pos
    }

    /// Set the size and pos back to 0.
    pub fn clear(&mut self) {
        self.pos = 0;
        self.size = 0;
        self.bytes = vec![0; self.bytes.len() / 2];
    }

    /// Move `pos` to the given index for the next read or write.  The pos may be set beyond
    /// the end of the buffer.  Setting the offset beyond the end of the buffer does not
    /// change the buffer size.  The buffer size will change only by writing after the pos
    /// has been set beyond the end of the buffer.
    pub fn seek(&mut self, pos: usize) {
        self.pos = pos;
    }

    /// Truncate the buffer so that it has the given size.  If `new_size` is not smaller
    /// than the current size, this is a no-op.
    ///
    /// The read/write position is never changed as a result of this operation.
    pub fn truncate(&mut self, new_size: usize) {
        if new_size >= self.size {
            return;
        }
        self.bytes.truncate(new_size);
        self.size = new_size;
    }

    /// Get the byte at the specified index.  Panics if `index >= size()` (the original
    /// throws `ArrayIndexOutOfBoundsException`).
    pub fn get(&self, index: usize) -> i32 {
        if index >= self.size {
            panic!("Index {} out of bounds for length {}", index, self.size);
        }
        self.bytes[index] as i32
    }

    /// Flip is used to transition a buf from write mode to read mode.  It sets pos = 0 and
    /// leaves size alone.  This is equivalent to `seek(0)`.
    pub fn flip(&mut self) {
        self.pos = 0;
    }

    /// Obtain direct access to the internal byte array.  The length of the array is not
    /// guaranteed to be equal to `size()`.
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// The content: the first `size()` bytes of the internal array.
    pub fn as_slice(&self) -> &[u8] {
        &self.bytes[..self.size]
    }

    /// Get a copy of the byte array sized to actual size.
    pub fn trim(&self) -> Vec<u8> {
        self.as_slice().to_vec()
    }

    ////////////////////////////////////////////////////////////////
    // Write
    ////////////////////////////////////////////////////////////////

    /// Writes the bytes to the internal buffer starting at the current position.
    pub fn write(&mut self, buf: &[u8]) {
        self.grow(self.pos, buf.len());
        self.bytes[self.pos..self.pos + buf.len()].copy_from_slice(buf);
        self.pos += buf.len();
    }

    /// Append the buffer's bytes to to my owner buffer.  The position will be moved to the
    /// end of the buffer after this operation.
    pub fn append(&mut self, that: &Buf) {
        self.pos = self.size;
        self.grow(self.size, that.size);
        self.bytes[self.pos..self.pos + that.size].copy_from_slice(that.as_slice());
        self.pos += that.size;
    }

    /// Pad the **end of the buffer** to achieve the specified alignment.  The position will
    /// be moved to the end of the buffer after this operation (if any padding was needed).
    pub fn align(&mut self, a: usize) {
        let rem = self.size % a;
        if rem == 0 {
            return;
        }
        self.pad(a - rem);
    }

    /// Pad the **end of the buffer** with the specified number of zeros.  The position will
    /// be moved to the end of the buffer after this operation.
    pub fn pad(&mut self, num: usize) {
        self.pos = self.size;
        self.grow(self.size, num);
        for _ in 0..num {
            self.bytes[self.pos] = 0;
            self.pos += 1;
        }
    }

    /// Grow the internal bytes array to have room to write `bytes_needed` at the given
    /// position.  The buffer size will be set to `max(size, (pos + bytes_needed))`.
    /// Thefore, this method should only be called immediately before a write to the buffer.
    fn grow(&mut self, pos: usize, bytes_needed: usize) {
        let after_write = pos + bytes_needed;
        if self.bytes.len() < after_write {
            let new_len = after_write.max(self.bytes.len() * 2);
            self.bytes.resize(new_len, 0);
        }
        if self.size < after_write {
            self.size = after_write;
        }
    }

    /// Write a bool 1 or 0 byte at the current position.
    pub fn bool(&mut self, b: bool) {
        self.u1(if b { 1 } else { 0 });
    }

    /// Write an unsigned byte (the low 8 bits of `v`) to the current position.
    pub fn u1(&mut self, v: i32) {
        self.grow(self.pos, 1);
        self.bytes[self.pos] = v as u8;
        self.pos += 1;
    }

    /// Write an unsigned byte at the specified position.
    pub fn u1_at(&mut self, pos: usize, v: i32) {
        self.grow(pos, 1);
        self.bytes[pos] = v as u8;
    }

    /// Write a signed byte at the current position.
    pub fn s1(&mut self, v: i32) {
        self.u1(v); // same difference on writes
    }

    /// Write a signed byte at the specified position.
    pub fn s1_at(&mut self, pos: usize, v: i32) {
        self.u1_at(pos, v); // same difference on writes
    }

    /// Write an unsigned short (the low 16 bits of `v`) at the current position, checking
    /// alignment if `check_alignment` is set.
    pub fn u2(&mut self, v: i32) {
        self.u2_check(v, self.check_alignment);
    }

    /// Write an unsigned short at the current position.  Check alignment if requested.
    pub fn u2_check(&mut self, v: i32, check_align: bool) {
        self.u2_at_check(self.pos, v, check_align);
        self.pos += 2;
    }

    /// Write an unsigned short at the specified position, checking alignment if
    /// `check_alignment` is set.
    pub fn u2_at(&mut self, pos: usize, v: i32) {
        self.u2_at_check(pos, v, self.check_alignment);
    }

    /// Write an unsigned short at the specified position.  Check alignment if requested.
    ///
    /// Panics with `java.lang.RuntimeException: u2 not aligned (<pos>)` on a failed alignment check (the original
    /// throws a `RuntimeException`); the check is an opt-in assertion.
    pub fn u2_at_check(&mut self, pos: usize, v: i32, check_align: bool) {
        if check_align && (pos % 2) != 0 {
            panic!("java.lang.RuntimeException: u2 not aligned ({})", pos);
        }
        self.grow(pos, 2);
        let b = if self.big_endian { (v as u16).to_be_bytes() } else { (v as u16).to_le_bytes() };
        self.bytes[pos..pos + 2].copy_from_slice(&b);
    }

    /// Write a signed short to the current position.
    pub fn s2(&mut self, v: i32) {
        self.u2(v); // same difference on writes
    }

    /// Write a signed short at the specified position.
    pub fn s2_at(&mut self, pos: usize, v: i32) {
        self.u2_at(pos, v); // same difference on writes
    }

    /// Write a signed int to the current position.
    pub fn i4(&mut self, v: i32) {
        self.i4_at(self.pos, v);
        self.pos += 4;
    }

    /// Write a signed int at the specified position.  Panics with `java.lang.RuntimeException: i4 not aligned (<pos>)`
    /// if `check_alignment` is set and `pos` is not a multiple of 4.
    pub fn i4_at(&mut self, pos: usize, v: i32) {
        if self.check_alignment && (pos % 4) != 0 {
            panic!("java.lang.RuntimeException: i4 not aligned ({})", pos);
        }
        self.grow(pos, 4);
        let b = if self.big_endian { v.to_be_bytes() } else { v.to_le_bytes() };
        self.bytes[pos..pos + 4].copy_from_slice(&b);
    }

    /// Write a signed long to the current position.
    pub fn i8(&mut self, v: i64) {
        self.i8_at(self.pos, v);
        self.pos += 8;
    }

    /// Write a signed long to specified position.  Panics with `java.lang.RuntimeException: i8 not aligned (<pos>)` if
    /// `check_alignment` is set and the buffer **size** (sic) is not a multiple of 8.
    pub fn i8_at(&mut self, pos: usize, v: i64) {
        if self.check_alignment && (self.size % 8) != 0 {
            panic!("java.lang.RuntimeException: i8 not aligned ({})", pos);
        }
        self.grow(pos, 8);
        let b = if self.big_endian { v.to_be_bytes() } else { v.to_le_bytes() };
        self.bytes[pos..pos + 8].copy_from_slice(&b);
    }

    /// Write a 32-bit float to the current position.  As with `Float.floatToIntBits`, every
    /// NaN is written as the canonical `0x7fc00000`.
    pub fn f4(&mut self, v: f32) {
        self.f4_at(self.pos, v);
        self.pos += 4;
    }

    /// Write a 32-bit float to the specified position.
    pub fn f4_at(&mut self, pos: usize, v: f32) {
        let bits = if v.is_nan() { 0x7fc0_0000u32 } else { v.to_bits() };
        self.i4_at(pos, bits as i32);
    }

    /// Write a 64-bit double to the current position.  As with `Double.doubleToLongBits`,
    /// every NaN is written as the canonical `0x7ff8000000000000`.
    pub fn f8(&mut self, v: f64) {
        self.f8_at(self.pos, v);
        self.pos += 8;
    }

    /// Write a 64-bit double to the specified position.
    pub fn f8_at(&mut self, pos: usize, v: f64) {
        let bits = if v.is_nan() { 0x7ff8_0000_0000_0000u64 } else { v.to_bits() };
        self.i8_at(pos, bits as i64);
    }

    /// Writes an ASCII null-terminated string.  Fails with
    /// `IllegalStateException: Not ASCII string: <s>` at the first char above 0x7f (the
    /// chars before it have been written by then, as in the original).
    pub fn str(&mut self, s: &str) -> Result<(), Exception> {
        for c in s.chars() {
            if c as u32 > 0x7f {
                return Err(Exception::illegal_state(format!("Not ASCII string: {}", s)));
            }
            self.u1(c as i32);
        }
        self.u1(0);
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // Read
    ////////////////////////////////////////////////////////////////

    /// Return the number of bytes available based on the current read position and the the
    /// buffer length (negative if the position is beyond the end).
    pub fn available(&self) -> i64 {
        self.size as i64 - self.pos as i64
    }

    /// Peek at the next byte to read without actually changing the read position.
    pub fn peek(&self) -> io::Result<i32> {
        if self.pos >= self.size {
            return Err(eof());
        }
        Ok(self.bytes[self.pos] as i32)
    }

    /// Read the byte at the current position.  Return -1 if no more bytes.
    pub fn read(&mut self) -> i32 {
        if self.pos >= self.size {
            return -1;
        }
        let b = self.bytes[self.pos];
        self.pos += 1;
        b as i32
    }

    /// Read up to `buf.len()` bytes starting at the current position in the internal buffer
    /// into the specified byte array.
    ///
    /// Returns the actual number of bytes read, or -1 if no more bytes (0 if `buf` is
    /// empty).
    pub fn read_bytes(&mut self, buf: &mut [u8]) -> i32 {
        if buf.is_empty() {
            return 0;
        }
        if self.pos >= self.size {
            return -1;
        }
        let actual = buf.len().min(self.size - self.pos);
        buf[..actual].copy_from_slice(&self.bytes[self.pos..self.pos + actual]);
        self.pos += actual;
        actual as i32
    }

    /// Skip `n` bytes in the internal buffer.  No error checking is done.  This is
    /// equivalent to `seek(pos + n)`.  Returns the number of bytes skipped.
    pub fn skip_bytes(&mut self, n: usize) -> usize {
        // (the original's int position wraps rather than failing)
        self.pos = self.pos.wrapping_add(n);
        n
    }

    /// Read a bool byte starting at the current position in the internal buffer.
    pub fn read_bool(&mut self) -> io::Result<bool> {
        Ok(self.read_u1()? != 0)
    }

    /// Read a 8-bit unsigned byte value starting at the current position in the internal
    /// buffer.
    pub fn read_u1(&mut self) -> io::Result<i32> {
        if self.pos >= self.size {
            return Err(eof());
        }
        let b = self.bytes[self.pos];
        self.pos += 1;
        Ok(b as i32)
    }

    /// Read a 8-bit signed byte value starting at the current position in the internal
    /// buffer.
    pub fn read_s1(&mut self) -> io::Result<i32> {
        Ok(self.read_u1()? as i8 as i32)
    }

    /// Read a 16-bit unsigned value starting at the current position in the internal
    /// buffer.
    pub fn read_u2(&mut self) -> io::Result<i32> {
        let a = self.read_u1()?;
        let b = self.read_u1()?;
        Ok(if self.big_endian { (a << 8) + b } else { a + (b << 8) })
    }

    /// Read a 16-bit signed value starting at the current position in the internal buffer.
    pub fn read_s2(&mut self) -> io::Result<i32> {
        Ok(self.read_u2()? as i16 as i32)
    }

    /// Read a 32-bit signed integer value starting at the current posistion in the internal
    /// buffer.
    pub fn read_i4(&mut self) -> io::Result<i32> {
        let a = self.read_u1()?;
        let b = self.read_u1()?;
        let c = self.read_u1()?;
        let d = self.read_u1()?;
        Ok(if self.big_endian {
            (a << 24).wrapping_add(b << 16).wrapping_add(c << 8).wrapping_add(d)
        } else {
            a.wrapping_add(b << 8).wrapping_add(c << 16).wrapping_add(d << 24)
        })
    }

    /// Read a 64-bit long value starting at the current position in the internal buffer.
    pub fn read_i8(&mut self) -> io::Result<i64> {
        let a = self.read_i4()?;
        let b = self.read_i4()?;
        Ok(if self.big_endian {
            ((a as i64) << 32).wrapping_add(b as i64 & 0xFFFF_FFFF)
        } else {
            (a as i64 & 0xFFFF_FFFF).wrapping_add((b as i64) << 32)
        })
    }

    /// Read a 32-bit float value starting at the current position in the internal buffer.
    pub fn read_f4(&mut self) -> io::Result<f32> {
        Ok(f32::from_bits(self.read_i4()? as u32))
    }

    /// Read a 64-bit float value starting at the current positiong in the internal buffer.
    pub fn read_f8(&mut self) -> io::Result<f64> {
        Ok(f64::from_bits(self.read_i8()? as u64))
    }

    /// Read a null terminated string starting at the current position in the internal
    /// buffer.  Each byte becomes the char with that code (ISO-8859-1).
    pub fn read_str(&mut self) -> io::Result<String> {
        let mut s = String::new();
        loop {
            let c = self.read_u1()?;
            if c == 0 {
                break;
            }
            s.push(c as u8 as char);
        }
        Ok(s)
    }

    ////////////////////////////////////////////////////////////////
    // IO
    ////////////////////////////////////////////////////////////////

    /// Read up to `len` bytes from the input stream into the internal buffer starting at
    /// the current position.
    ///
    /// If necessary, the size of the buffer will be increased to accommodate reading the
    /// specified number of bytes.  Therefore, the size of the buffer after the read is
    /// **not dependent** on the actual number of bytes read: after
    /// `Buf::new().read_from(input, 10)` the size is 10 no matter how many bytes were
    /// actually read.
    ///
    /// Returns the number of bytes actually read.
    pub fn read_from(&mut self, input: &mut dyn Read, len: usize) -> io::Result<usize> {
        self.check_len(len)?;
        self.grow(self.pos, len);
        let mut n = 0;
        while n < len {
            let count = read_retry(input, &mut self.bytes[self.pos..self.pos + (len - n)])?;
            if count == 0 {
                break;
            }
            self.pos += count;
            n += count;
        }
        Ok(n)
    }

    /// The original takes an `int` length: anything that does not fit in a Java array
    /// (`pos + len` beyond `Integer.MAX_VALUE`) fails before any allocation.
    fn check_len(&self, len: usize) -> io::Result<()> {
        match self.pos.checked_add(len) {
            Some(end) if end <= i32::MAX as usize => Ok(()),
            _ => Err(io::Error::new(io::ErrorKind::InvalidInput, format!("length {} at position {} too large for a Buf", len, self.pos))),
        }
    }

    /// Read exactly `len` bytes into the buffer at the current position, growing it as the
    /// bytes arrive (at most 64 KiB ahead of them) rather than reserving `len` up front.
    fn read_exactly(&mut self, input: &mut dyn Read, len: usize) -> io::Result<()> {
        self.check_len(len)?;
        let mut n = 0;
        while n < len {
            let want = (len - n).min(64 * 1024);
            let size_before = self.size;
            self.grow(self.pos, want);
            let count = read_retry(input, &mut self.bytes[self.pos..self.pos + want])?;
            if count == 0 {
                // (the original has already grown the size to pos + len; here it ends at
                // the bytes actually read)
                self.size = size_before.max(self.pos);
                return Err(eof());
            }
            self.pos += count;
            n += count;
        }
        Ok(())
    }

    /// Read the specified number of bytes from the input stream into the internal buffer
    /// starting at the current position.  If the len passed is less than zero, then this
    /// method routes to [`Buf::read_to_end`].
    ///
    /// Fails with an `UnexpectedEof` error if the end of the stream is reached before `len`
    /// bytes are read.
    pub fn read_fully_from(&mut self, input: &mut dyn Read, len: i64) -> io::Result<()> {
        if len < 0 {
            return self.read_to_end(input);
        }
        self.read_exactly(input, len as usize)
    }

    /// Read from the specified input stream into the internal buffer starting at the
    /// current position.  The stream is read until its end.
    pub fn read_to_end(&mut self, input: &mut dyn Read) -> io::Result<()> {
        let mut buf = [0u8; 1024];
        loop {
            let n = read_retry(input, &mut buf)?;
            if n == 0 {
                return Ok(());
            }
            self.write(&buf[..n]);
        }
    }

    /// Write the internal buffer in its entirety to the specified output stream.  This
    /// method does not change the read/write position.
    pub fn write_to(&self, out: &mut dyn Write) -> io::Result<()> {
        out.write_all(self.as_slice())
    }

    /// Write `len` bytes of the internal buffer starting at `offset` to the specified
    /// output stream.
    pub fn write_range_to(&self, out: &mut dyn Write, offset: usize, len: usize) -> io::Result<()> {
        if len > self.size {
            return Err(io::Error::new(io::ErrorKind::Other, "len > internal buffer"));
        }
        match self.bytes.get(offset..offset + len) {
            Some(s) => out.write_all(s),
            None => Err(io::Error::new(io::ErrorKind::InvalidInput, "offset + len > internal buffer")),
        }
    }

    /// Read the given file into a Buf.  The read/write position will be set to 0 in the
    /// resulting Buf.
    pub fn read_file(file: &Path) -> io::Result<Buf> {
        Ok(Buf::from_bytes(std::fs::read(file)?))
    }

    /// Read exactly `n` bytes from the given file (the original's `RandomAccessFile`) and
    /// write them to this Buf starting at the current position.
    pub fn read_exact_from(&mut self, fp: &mut dyn Read, n: usize) -> io::Result<()> {
        self.read_exactly(fp, n)
    }

    /// Write the internal buffer in its entirety to the given file.  This method does not
    /// change the read/write position.
    pub fn write_file(&self, file: &Path) -> io::Result<()> {
        std::fs::write(file, self.as_slice())
    }

    /// Write `n` bytes starting at the current position in the Buf to the given file (the
    /// original's `RandomAccessFile`).  There must be `n` available bytes in the Buf.
    pub fn write_n_to(&mut self, fp: &mut dyn Write, n: usize) -> io::Result<()> {
        if self.pos + n > self.size {
            return Err(io::Error::new(
                io::ErrorKind::Other,
                format!("Unexpected end of buf. pos={} size={} n={}", self.pos, self.size, n),
            ));
        }
        fp.write_all(&self.bytes[self.pos..self.pos + n])?;
        self.pos += n;
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // Debug
    ////////////////////////////////////////////////////////////////

    /// Dump the byte buffer to standard output.
    pub fn dump(&self) {
        print!("{}", self.dump_to_string());
    }

    /// Dump the byte buffer to a String.
    pub fn dump_to_string(&self) -> String {
        Buf::hex_dump(&self.bytes, 0, self.size)
    }

    /// Dump a byte array: 16 bytes per line as offset, hex in groups of four, and
    /// printable ASCII.
    pub fn hex_dump(b: &[u8], offset: usize, length: usize) -> String {
        let mut out = String::new();
        let mut i = 0;
        while i < length {
            let row_len = 16.min(length - i);
            let row = &b[offset + i..offset + i + row_len];

            let off = format!("{:x}", i + offset);
            out.push_str(&text_util::pad_left(&off, 3));
            out.push(':');

            for j in 0..16 {
                if j % 4 == 0 {
                    out.push(' ');
                }
                if j >= row_len {
                    out.push_str("  ");
                } else {
                    out.push_str(&text_util::byte_to_hex_string(row[j] as i32));
                }
            }

            out.push_str("  ");
            for &x in row {
                out.push(text_util::byte_to_char(x as i32, '.'));
            }

            out.push('\n');
            i += row_len;
        }
        out
    }
}

fn read_retry(input: &mut dyn Read, buf: &mut [u8]) -> io::Result<usize> {
    loop {
        match input.read(buf) {
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            other => return other,
        }
    }
}

impl PartialEq for Buf {
    /// Two Bufs are equal if they have the same size and content; position, capacity and
    /// flags do not matter.
    fn eq(&self, other: &Buf) -> bool {
        self.as_slice() == other.as_slice()
    }
}

impl Eq for Buf {}

impl fmt::Display for Buf {
    /// Get a Sedona Buf string reprsentation of this Buf: `0x[<bytes>]`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("0x[")?;
        for b in self.as_slice() {
            write!(f, "{:02x}", b)?;
        }
        f.write_str("]")
    }
}

/// The original's `getInputStream()`: reads from the current position.
impl Read for Buf {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        Ok(self.read_bytes(buf).max(0) as usize)
    }
}

/// The original's `getOutputStream()`: writes at the current position.
impl Write for Buf {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        Buf::write(self, buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_read_big_endian() {
        let mut b = Buf::new();
        b.bool(true);
        b.u1(0x1ff);
        b.s1(-1);
        b.u2(0xabcd);
        b.s2(-2);
        b.i4(0x12345678);
        b.i8(0x0102030405060708);
        b.f4(1.5);
        b.f8(-2.25);
        b.str("hi").unwrap();
        assert_eq!(b.size(), 1 + 1 + 1 + 2 + 2 + 4 + 8 + 4 + 8 + 3);
        assert_eq!(b.pos(), b.size());
        assert_eq!(&b.as_slice()[..11], &[1, 0xff, 0xff, 0xab, 0xcd, 0xff, 0xfe, 0x12, 0x34, 0x56, 0x78]);
        b.flip();
        assert!(b.read_bool().unwrap());
        assert_eq!(b.read_u1().unwrap(), 0xff);
        assert_eq!(b.read_s1().unwrap(), -1);
        assert_eq!(b.read_u2().unwrap(), 0xabcd);
        assert_eq!(b.read_s2().unwrap(), -2);
        assert_eq!(b.read_i4().unwrap(), 0x12345678);
        assert_eq!(b.read_i8().unwrap(), 0x0102030405060708);
        assert_eq!(b.read_f4().unwrap(), 1.5);
        assert_eq!(b.read_f8().unwrap(), -2.25);
        assert_eq!(b.read_str().unwrap(), "hi");
        assert_eq!(b.available(), 0);
        assert_eq!(b.read(), -1);
        assert_eq!(b.read_u1().unwrap_err().kind(), io::ErrorKind::UnexpectedEof);
        assert_eq!(b.peek().unwrap_err().kind(), io::ErrorKind::UnexpectedEof);
    }

    #[test]
    fn little_endian() {
        let mut b = Buf::new();
        b.big_endian = false;
        b.u2(0xabcd);
        b.i4(0x12345678);
        b.i8(-2);
        assert_eq!(&b.as_slice()[..6], &[0xcd, 0xab, 0x78, 0x56, 0x34, 0x12]);
        b.seek(0);
        assert_eq!(b.read_u2().unwrap(), 0xabcd);
        assert_eq!(b.read_i4().unwrap(), 0x12345678);
        assert_eq!(b.read_i8().unwrap(), -2);
        b.seek(0);
        assert_eq!(b.read_s2().unwrap(), 0xabcdu16 as i16 as i32);
    }

    #[test]
    fn positions_and_growth() {
        let mut b = Buf::with_capacity(2);
        b.u1_at(5, 7);
        assert_eq!(b.size(), 6);
        assert_eq!(b.pos(), 0);
        assert_eq!(b.as_slice(), &[0, 0, 0, 0, 0, 7]);
        b.u2_at(0, 0x0102);
        b.i4_at(2, -1);
        assert_eq!(b.as_slice(), &[1, 2, 0xff, 0xff, 0xff, 0xff]);
        assert_eq!(b.get(1), 2);
        b.seek(10);
        assert_eq!(b.size(), 6);
        assert_eq!(b.available(), -4);
        b.u1(9);
        assert_eq!(b.size(), 11);
        b.truncate(3);
        assert_eq!(b.as_slice(), &[1, 2, 0xff]);
        assert_eq!(b.pos(), 11);
        b.truncate(100);
        assert_eq!(b.size(), 3);
        b.align(4);
        assert_eq!(b.as_slice(), &[1, 2, 0xff, 0]);
        assert_eq!(b.pos(), 4);
        b.align(4);
        assert_eq!(b.size(), 4);
        b.pad(2);
        assert_eq!(b.size(), 6);
        let mut c = Buf::new();
        c.u1(0xee);
        b.seek(0);
        b.append(&c);
        assert_eq!(b.as_slice(), &[1, 2, 0xff, 0, 0, 0, 0xee]);
        assert_eq!(b.skip_bytes(3), 3);
        assert_eq!(b.pos(), 10);
        b.clear();
        assert_eq!((b.size(), b.pos()), (0, 0));
    }

    #[test]
    fn strings_and_values() {
        let b = Buf::from_bytes(vec![0x00, 0xab, 0xff]);
        assert_eq!(b.to_string(), "0x[00abff]");
        assert_eq!(Buf::from_string("0x[00 ab\n\tff]").unwrap(), b);
        assert_eq!(Buf::from_string("0x[]").unwrap().size(), 0);
        assert_eq!(Buf::from_string("00abff").unwrap_err().to_java_string(), "java.lang.IllegalArgumentException: Not a Buf literal: 00abff");
        assert_eq!(Buf::from_string("0x[a]").unwrap_err().message(), "']'");
        assert_eq!(Buf::from_string("0x[zz]").unwrap_err().message(), "'z'");
        assert_eq!(b.encode_string(), "AKv/");
        assert_eq!(Buf::decode_string("AKv/").unwrap(), b);
        let mut out = Buf::new();
        b.encode_binary(&mut out);
        assert_eq!(out.as_slice(), &[0, 3, 0, 0xab, 0xff]);
        out.flip();
        assert_eq!(Buf::decode_binary(&mut out).unwrap(), b);
        let mut short = Buf::from_bytes(vec![0, 3, 1]);
        assert_eq!(Buf::decode_binary(&mut short).unwrap_err().to_string(), "unexpected end of file 3");
        assert_ne!(b, Buf::from_bytes(vec![0, 0xab]));
        assert_eq!(Buf::from_bytes_len(vec![1, 2, 3], 2), Buf::from_bytes(vec![1, 2]));
        assert_eq!(b.compare_to(&Buf::from_bytes(vec![0x01])), Ordering::Less);
        let mut s = Buf::new();
        assert_eq!(s.str("caf\u{e9}").unwrap_err().to_java_string(), "java.lang.IllegalStateException: Not ASCII string: caf\u{e9}");
        assert_eq!(s.size(), 3);
        let mut l = Buf::from_bytes(vec![0xe9, 0x41, 0]);
        assert_eq!(l.read_str().unwrap(), "\u{e9}A");
    }

    #[test]
    fn nan_is_canonical() {
        let mut b = Buf::new();
        b.f4(f32::from_bits(0xffc1_2345));
        b.f8(f64::from_bits(0x7ff0_0000_0000_0001));
        assert_eq!(b.as_slice(), &[0x7f, 0xc0, 0, 0, 0x7f, 0xf8, 0, 0, 0, 0, 0, 0]);
        // reads keep the bits
        let mut r = Buf::from_bytes(vec![0xff, 0xc1, 0x23, 0x45]);
        assert_eq!(r.read_f4().unwrap().to_bits(), 0xffc1_2345);
    }

    #[test]
    #[should_panic(expected = "u2 not aligned (1)")]
    fn alignment_check() {
        let mut b = Buf::new();
        b.check_alignment = true;
        b.u1(0);
        b.u2(1);
    }

    #[test]
    fn io() {
        let mut b = Buf::new();
        let mut src: &[u8] = b"hello";
        assert_eq!(b.read_from(&mut src, 10).unwrap(), 5);
        assert_eq!(b.size(), 10);
        assert_eq!(b.pos(), 5);

        let mut b = Buf::new();
        let mut src: &[u8] = b"hello";
        b.read_fully_from(&mut src, 3).unwrap();
        assert_eq!(b.as_slice(), b"hel");
        assert_eq!(b.read_fully_from(&mut src, 3).unwrap_err().kind(), io::ErrorKind::UnexpectedEof);
        let mut b = Buf::new();
        let data = vec![5u8; 3000];
        b.read_fully_from(&mut &data[..], -1).unwrap();
        assert_eq!(b.as_slice(), &data[..]);

        let mut out = Vec::new();
        b.write_to(&mut out).unwrap();
        assert_eq!(out, data);
        let mut out = Vec::new();
        Buf::from_bytes(b"abcdef".to_vec()).write_range_to(&mut out, 2, 3).unwrap();
        assert_eq!(out, b"cde");
        assert_eq!(Buf::from_bytes(b"ab".to_vec()).write_range_to(&mut out, 0, 3).unwrap_err().to_string(), "len > internal buffer");

        let mut b = Buf::from_bytes(b"abcdef".to_vec());
        b.seek(4);
        let mut out = Vec::new();
        b.write_n_to(&mut out, 2).unwrap();
        assert_eq!(out, b"ef");
        assert_eq!(b.write_n_to(&mut out, 1).unwrap_err().to_string(), "Unexpected end of buf. pos=6 size=6 n=1");

        let mut b = Buf::new();
        b.read_exact_from(&mut &b"xyz"[..], 2).unwrap();
        assert_eq!(b.as_slice(), b"xy");

        // std::io traits
        let mut b = Buf::new();
        write!(b, "abc{}", 1).unwrap();
        b.flip();
        let mut s = String::new();
        b.read_to_string(&mut s).unwrap();
        assert_eq!(s, "abc1");

        let path = std::env::temp_dir().join(format!("sedona-buf-test-{}.bin", std::process::id()));
        Buf::from_bytes(vec![1, 2, 3]).write_file(&path).unwrap();
        let r = Buf::read_file(&path).unwrap();
        assert_eq!((r.as_slice(), r.pos()), (&[1u8, 2, 3][..], 0));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn hex_dump_format() {
        let data: Vec<u8> = (0..20).map(|i| 0x3e + i as u8).collect();
        let b = Buf::from_bytes(data);
        assert_eq!(
            b.dump_to_string(),
            "  0: 3e3f4041 42434445 46474849 4a4b4c4d  >?@ABCDEFGHIJKLM\n 10: 4e4f5051                             NOPQ\n"
        );
        assert_eq!(Buf::new().dump_to_string(), "");
    }
}
