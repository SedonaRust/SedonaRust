//! Port of `sedona.dasp.DaspMsg`.  Owner: track (a).
//!
//! The Java fields are `protected` and read directly by `SendWindow`, `ReceiveWindow`,
//! `DaspSession` and `DaspSocket`; here they are `pub(crate)` with the public getters and
//! setters of the original.  `-1` / `None` mean "header not set", as in Java.
//!
//! Decoding follows the Java code byte for byte, including its failure modes: a truncated
//! packet is the `ArrayIndexOutOfBoundsException` the Java array access throws (the
//! receiver thread prints it and drops the packet), the field id is a *signed* byte
//! (`Unknown field id: -3`), a `Str` header is decoded as UTF-8 with replacement
//! (`new String(buf, s, n, "UTF-8")` never fails on malformed input).  Encoding a non-ASCII
//! string header is the `RuntimeException("String must be ASCII " + val)`.
//!
//! Like the Java code, decoding reads header bytes from the whole buffer, not just its
//! first `length` bytes (the receiver's buffer is `ABS_MAX_VAL` long); only the payload is
//! bounded by `length`.

use super::dasp_const::*;
use super::DatagramPacket;
use crate::error::{Error, Result};
use sedona::util::text_util::byte_to_hex_string;
use sedona::util::Exception;
use std::io::Write;

/// `ArrayIndexOutOfBoundsException` as the JVM words it for an array access.
pub(crate) fn index_out_of_bounds(index: i64, length: usize) -> Error {
    Error::Java(Exception::new(
        "java.lang.ArrayIndexOutOfBoundsException",
        format!("Index {} out of bounds for length {}", index, length),
    ))
}

/// The `ArrayIndexOutOfBoundsException` of `System.arraycopy` reading past the source.
pub(crate) fn arraycopy_src_out_of_bounds(last: usize, length: usize) -> Error {
    Error::Java(Exception::new(
        "java.lang.ArrayIndexOutOfBoundsException",
        format!("arraycopy: last source index {} out of bounds for byte[{}]", last, length),
    ))
}

/// The `ArrayIndexOutOfBoundsException` of `System.arraycopy` writing past the destination.
pub(crate) fn arraycopy_dst_out_of_bounds(last: usize, length: usize) -> Error {
    Error::Java(Exception::new(
        "java.lang.ArrayIndexOutOfBoundsException",
        format!("arraycopy: last destination index {} out of bounds for byte[{}]", last, length),
    ))
}

/// Models a DASP message.
///
/// See the DASP specification for details on message format and explanations of the
/// various header fields and message types.
#[derive(Debug, Clone, PartialEq)]
pub struct DaspMsg {
    pub(crate) session_id: i32,
    pub(crate) msg_type: i32,
    pub(crate) seq_num: i32,

    // headers
    pub(crate) version: i32,
    pub(crate) remote_id: i32,
    pub(crate) digest_algorithm: Option<String>,
    pub(crate) nonce: Option<Vec<u8>>,
    pub(crate) username: Option<String>,
    pub(crate) digest: Option<Vec<u8>>,
    pub(crate) ideal_max: i32,
    pub(crate) abs_max: i32,
    pub(crate) ack: i32,
    pub(crate) ack_more: Option<Vec<u8>>,
    pub(crate) receive_max: i32,
    pub(crate) receive_timeout: i64,
    pub(crate) error_code: i32,
    pub(crate) platform_id: Option<String>,

    /// payload bytes (never null; empty when there is no payload)
    pub(crate) payload: Vec<u8>,
}

impl Default for DaspMsg {
    fn default() -> Self {
        DaspMsg::new()
    }
}

/// Bounds-checked reads of the Java `byte[]` (`buf[i]` throws past the array's end).
struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl Reader<'_> {
    fn u1(&mut self) -> Result<u8> {
        let b = *self.buf.get(self.pos).ok_or_else(|| index_out_of_bounds(self.pos as i64, self.buf.len()))?;
        self.pos += 1;
        Ok(b)
    }
}

/// Bounds-checked writes into the Java `byte[]`.
struct Writer<'a> {
    buf: &'a mut [u8],
    pos: usize,
}

impl Writer<'_> {
    fn u1(&mut self, b: u8) -> Result<()> {
        let len = self.buf.len();
        let slot = self.buf.get_mut(self.pos).ok_or_else(|| index_out_of_bounds(self.pos as i64, len))?;
        *slot = b;
        self.pos += 1;
        Ok(())
    }

    fn u2(&mut self, val: i32) -> Result<()> {
        self.u1((val >> 8) as u8)?;
        self.u1(val as u8)
    }

    fn copy(&mut self, val: &[u8]) -> Result<()> {
        let end = self.pos + val.len();
        if end > self.buf.len() {
            return Err(arraycopy_dst_out_of_bounds(end, self.buf.len()));
        }
        self.buf[self.pos..end].copy_from_slice(val);
        self.pos = end;
        Ok(())
    }

    fn bytes(&mut self, val: &[u8]) -> Result<()> {
        self.u1(val.len() as u8)?;
        self.copy(val)
    }

    fn str(&mut self, val: &str) -> Result<()> {
        for c in val.chars() {
            if c as u32 > 0x7f {
                return Err(Error::Java(Exception::runtime(format!("String must be ASCII {}", val))));
            }
            self.u1(c as u8)?;
        }
        self.u1(0)
    }
}

impl DaspMsg {
    /// Decodes the datagram packet into a DaspMsg.
    pub fn decode_packet(p: &DatagramPacket) -> Result<DaspMsg> {
        DaspMsg::decode(&p.data, p.length)
    }

    /// Decodes the given buffer into a DaspMsg.  `length` must be less than or equal to the
    /// length of `buf` (`IllegalArgumentException("length parameter is larger than buf")`).
    pub fn decode(buf: &[u8], length: usize) -> Result<DaspMsg> {
        if length > buf.len() {
            return Err(Error::illegal_argument("length parameter is larger than buf"));
        }
        let mut m = DaspMsg::new();
        m.do_decode(buf, length)?;
        Ok(m)
    }

    /// Create an empty DASP message (every header unset).  This constructor should be used
    /// when you want to explicitly build up a DASP message from scratch.
    pub fn new() -> DaspMsg {
        DaspMsg {
            session_id: -1,
            msg_type: -1,
            seq_num: -1,
            version: -1,
            remote_id: -1,
            digest_algorithm: None,
            nonce: None,
            username: None,
            digest: None,
            ideal_max: -1,
            abs_max: -1,
            ack: -1,
            ack_more: None,
            receive_max: -1,
            receive_timeout: -1,
            error_code: -1,
            platform_id: None,
            payload: Vec::new(),
        }
    }

    /// `doDecode(buf, length)`
    pub(crate) fn do_decode(&mut self, buf: &[u8], length: usize) -> Result<()> {
        let mut r = Reader { buf, pos: 0 };

        // header
        let b0 = r.u1()? as i32;
        let b1 = r.u1()? as i32;
        self.session_id = (b0 << 8) | b1;
        let b2 = r.u1()? as i32;
        let b3 = r.u1()? as i32;
        self.seq_num = (b2 << 8) | b3;
        let b4 = r.u1()? as i32;
        self.msg_type = b4 >> 4;
        let num_fields = b4 & 0xf;

        for _ in 0..num_fields {
            let id = r.u1()? as i8 as i32;
            let mut u2 = 0;
            let mut str: Option<String> = None;
            let mut bytes: Option<Vec<u8>> = None;
            match id & 0x3 {
                0 => {}
                1 => {
                    let hi = r.u1()? as i32;
                    let lo = r.u1()? as i32;
                    u2 = (hi << 8) | lo;
                }
                2 => {
                    let s = r.pos;
                    while r.u1()? != 0 {}
                    str = Some(String::from_utf8_lossy(&buf[s..r.pos - 1]).into_owned());
                }
                _ => {
                    let blen = r.u1()? as usize;
                    let end = r.pos + blen;
                    if end > buf.len() {
                        return Err(arraycopy_src_out_of_bounds(end, buf.len()));
                    }
                    bytes = Some(buf[r.pos..end].to_vec());
                    r.pos = end;
                }
            }
            match id {
                VERSION => self.version = u2,
                REMOTE_ID => self.remote_id = u2,
                DIGEST_ALGORITHM => self.digest_algorithm = str,
                NONCE => self.nonce = bytes,
                USERNAME => self.username = str,
                DIGEST => self.digest = bytes,
                IDEAL_MAX => self.ideal_max = u2,
                ABS_MAX => self.abs_max = u2,
                ACK => self.ack = u2,
                ACK_MORE => self.ack_more = bytes,
                RECEIVE_MAX => self.receive_max = u2,
                RECEIVE_TIMEOUT => self.receive_timeout = u2 as i64 * 1000,
                ERROR_CODE => self.error_code = u2,
                PLATFORM_ID => self.platform_id = str,
                _ => return Err(Error::illegal_state(format!("Unknown field id: {}", id))),
            }
        }

        // payload is whatever is left
        let pos = r.pos;
        let len = length as i64 - pos as i64;
        if len < 0 {
            return Err(Error::Java(Exception::new("java.lang.NegativeArraySizeException", len.to_string())));
        }
        self.payload = buf[pos..length].to_vec();
        Ok(())
    }

    /// Encode this DASP message into the given buffer and return the encoded length.  The
    /// default encoding does not do any message validation.  If a header is set and has a
    /// non-default value, then it will be encoded regardless of the msgType.
    pub fn encode(&self, buf: &mut [u8]) -> Result<usize> {
        let mut w = Writer { buf, pos: 0 };
        w.u2(self.session_id)?;
        w.u2(self.seq_num)?;
        w.pos += 1; // skip msgType|numFields byte. Will backpatch.

        let has_ideal_max = self.ideal_max > -1 && self.ideal_max != IDEAL_MAX_DEF;
        let has_abs_max = self.abs_max > -1 && self.abs_max != ABS_MAX_DEF;
        let has_receive_max = self.receive_max > -1 && self.receive_max != RECEIVE_MAX_DEF;
        let has_receive_timeout = self.receive_timeout > -1 && self.receive_timeout != RECEIVE_TIMEOUT_DEF;

        let mut num = 0;
        if self.version > -1 {
            num += 1;
            w.u1(VERSION as u8)?;
            w.u2(self.version)?;
        }
        if self.remote_id > -1 {
            num += 1;
            w.u1(REMOTE_ID as u8)?;
            w.u2(self.remote_id)?;
        }
        if let Some(s) = &self.digest_algorithm {
            num += 1;
            w.u1(DIGEST_ALGORITHM as u8)?;
            w.str(s)?;
        }
        if let Some(b) = &self.nonce {
            num += 1;
            w.u1(NONCE as u8)?;
            w.bytes(b)?;
        }
        if let Some(s) = &self.username {
            num += 1;
            w.u1(USERNAME as u8)?;
            w.str(s)?;
        }
        if let Some(b) = &self.digest {
            num += 1;
            w.u1(DIGEST as u8)?;
            w.bytes(b)?;
        }
        if has_ideal_max {
            num += 1;
            w.u1(IDEAL_MAX as u8)?;
            w.u2(self.ideal_max)?;
        }
        if has_abs_max {
            num += 1;
            w.u1(ABS_MAX as u8)?;
            w.u2(self.abs_max)?;
        }
        if self.ack > -1 {
            num += 1;
            w.u1(ACK as u8)?;
            w.u2(self.ack)?;
        }
        if let Some(b) = &self.ack_more {
            num += 1;
            w.u1(ACK_MORE as u8)?;
            w.bytes(b)?;
        }
        if has_receive_max {
            num += 1;
            w.u1(RECEIVE_MAX as u8)?;
            w.u2(self.receive_max)?;
        }
        if has_receive_timeout {
            num += 1;
            w.u1(RECEIVE_TIMEOUT as u8)?;
            w.u2((self.receive_timeout / 1000) as i32)?;
        }
        if self.error_code > -1 {
            num += 1;
            w.u1(ERROR_CODE as u8)?;
            w.u2(self.error_code)?;
        }
        if let Some(s) = &self.platform_id {
            num += 1;
            w.u1(PLATFORM_ID as u8)?;
            w.str(s)?;
        }

        // backpatch msgType and numFields
        let patch = ((self.msg_type << 4) | num) as u8;
        let len = w.buf.len();
        *w.buf.get_mut(4).ok_or_else(|| index_out_of_bounds(4, len))? = patch;

        w.copy(&self.payload)?;
        Ok(w.pos)
    }

    ////// accessors (names as in the original) //////

    pub fn session_id(&self) -> i32 {
        self.session_id
    }
    pub fn set_session_id(&mut self, session_id: i32) {
        self.session_id = session_id;
    }
    pub fn seq_num(&self) -> i32 {
        self.seq_num
    }
    pub fn set_seq_num(&mut self, seq_num: i32) {
        self.seq_num = seq_num;
    }
    pub fn msg_type(&self) -> i32 {
        self.msg_type
    }
    pub fn set_msg_type(&mut self, msg_type: i32) {
        self.msg_type = msg_type;
    }
    /// The payload; empty if the message has none.
    pub fn payload(&self) -> &[u8] {
        &self.payload
    }
    /// Set (a copy of) the payload; `None` or empty clears it.
    pub fn set_payload(&mut self, payload: Option<&[u8]>) {
        self.payload = payload.map(|p| p.to_vec()).unwrap_or_default();
    }
    /// The DASP version, or -1 if this header is not set.
    pub fn version(&self) -> i32 {
        self.version.max(-1)
    }
    /// A negative value clears this header.
    pub fn set_version(&mut self, version: i32) {
        self.version = version.max(-1);
    }
    /// The remoteId header, or -1 if the header is not set.
    pub fn remote_id(&self) -> i32 {
        self.remote_id.max(-1)
    }
    pub fn set_remote_id(&mut self, remote_id: i32) {
        self.remote_id = remote_id.max(-1);
    }
    /// The digest algorithm: `"SHA-1"` when the header is not set.
    ///
    /// The original compares the result with `!=` (`algorithm != "SHA-1"` in
    /// `DaspSession.authenticate`): only the interned literal returned for an *absent*
    /// header passes; a decoded `"SHA-1"` header is a different `String` object and fails.
    /// [`DaspMsg::digest_algorithm_is_default`] reproduces that test.
    pub fn digest_algorithm(&self) -> String {
        self.digest_algorithm.clone().unwrap_or_else(|| "SHA-1".to_string())
    }
    /// True when the header is absent (the identity test described above).
    pub(crate) fn digest_algorithm_is_default(&self) -> bool {
        self.digest_algorithm.is_none()
    }
    /// `"SHA-1"` clears the header.
    pub fn set_digest_algorithm(&mut self, digest_algorithm: Option<&str>) {
        self.digest_algorithm = match digest_algorithm {
            Some("SHA-1") => None,
            other => other.map(|s| s.to_string()),
        };
    }
    pub fn nonce(&self) -> Option<&[u8]> {
        self.nonce.as_deref()
    }
    pub fn set_nonce(&mut self, nonce: Option<&[u8]>) {
        self.nonce = nonce.map(|b| b.to_vec());
    }
    pub fn username(&self) -> Option<&str> {
        self.username.as_deref()
    }
    pub fn set_username(&mut self, username: Option<&str>) {
        self.username = username.map(|s| s.to_string());
    }
    pub fn digest(&self) -> Option<&[u8]> {
        self.digest.as_deref()
    }
    pub fn set_digest(&mut self, digest: Option<&[u8]>) {
        self.digest = digest.map(|b| b.to_vec());
    }
    /// The ideal max header, `IDEAL_MAX_DEF` when not set.
    pub fn ideal_max(&self) -> i32 {
        if self.ideal_max < 0 {
            IDEAL_MAX_DEF
        } else {
            self.ideal_max
        }
    }
    pub fn set_ideal_max(&mut self, ideal_max: i32) {
        self.ideal_max = ideal_max.max(-1);
    }
    /// The abs max header, `ABS_MAX_DEF` when not set.
    pub fn abs_max(&self) -> i32 {
        if self.abs_max < 0 {
            ABS_MAX_DEF
        } else {
            self.abs_max
        }
    }
    pub fn set_abs_max(&mut self, abs_max: i32) {
        self.abs_max = abs_max.max(-1);
    }
    /// The receive max header, `RECEIVE_MAX_DEF` when not set.
    pub fn receive_max(&self) -> i32 {
        if self.receive_max < 0 {
            RECEIVE_MAX_DEF
        } else {
            self.receive_max
        }
    }
    pub fn set_receive_max(&mut self, receive_max: i32) {
        self.receive_max = receive_max.max(-1);
    }
    /// The receive timeout header in ms, `RECEIVE_TIMEOUT_DEF` when not set.
    pub fn receive_timeout(&self) -> i64 {
        if self.receive_timeout < 0 {
            RECEIVE_TIMEOUT_DEF
        } else {
            self.receive_timeout
        }
    }
    /// In ms; encoded in seconds (per the DASP specification).
    pub fn set_receive_timeout(&mut self, receive_timeout: i64) {
        self.receive_timeout = receive_timeout.max(-1);
    }
    /// The ack header, or -1 if not set.
    pub fn ack(&self) -> i32 {
        self.ack.max(-1)
    }
    pub fn set_ack(&mut self, ack: i32) {
        self.ack = ack.max(-1);
    }
    pub fn ack_more(&self) -> Option<&[u8]> {
        self.ack_more.as_deref()
    }
    pub fn set_ack_more(&mut self, ack_more: Option<&[u8]>) {
        self.ack_more = ack_more.map(|b| b.to_vec());
    }
    /// The error code, or -1 if not set.
    pub fn error_code(&self) -> i32 {
        self.error_code.max(-1)
    }
    pub fn set_error_code(&mut self, error_code: i32) {
        self.error_code = error_code.max(-1);
    }
    pub fn platform_id(&self) -> Option<&str> {
        self.platform_id.as_deref()
    }
    pub fn set_platform_id(&mut self, platform_id: Option<&str>) {
        self.platform_id = platform_id.map(|s| s.to_string());
    }

    ////// debug //////

    /// `dump()` to stdout.
    pub fn dump(&self) {
        let mut out = std::io::stdout().lock();
        let _ = self.dump_to(&mut out);
    }

    /// `dump(PrintWriter)`
    pub fn dump_to(&self, out: &mut dyn Write) -> std::io::Result<()> {
        writeln!(out, "sessionId={} msgType={} seqNum={}", self.session_id, self.msg_type, self.seq_num)?;
        if self.version > -1 {
            writeln!(out, "  version         = {}", self.version)?;
        }
        if self.remote_id > -1 {
            writeln!(out, "  remoteId        = {}", self.remote_id)?;
        }
        if let Some(s) = &self.digest_algorithm {
            writeln!(out, "  digestAlgorithm = {}", s)?;
        }
        if let Some(b) = &self.nonce {
            writeln!(out, "  nonce           = {}", DaspMsg::bytes_to_string(b))?;
        }
        if let Some(s) = &self.username {
            writeln!(out, "  username        = {}", s)?;
        }
        if let Some(b) = &self.digest {
            writeln!(out, "  digest          = {}", DaspMsg::bytes_to_string(b))?;
        }
        if self.ideal_max > -1 {
            writeln!(out, "  idealMax        = {}", self.ideal_max)?;
        }
        if self.abs_max > -1 {
            writeln!(out, "  absMax          = {}", self.abs_max)?;
        }
        if self.ack > -1 {
            writeln!(out, "  ack             = {}", self.ack)?;
        }
        if let Some(b) = &self.ack_more {
            writeln!(out, "  ackMore         = {}", DaspMsg::bytes_to_string(b))?;
        }
        if self.receive_max > -1 {
            writeln!(out, "  receiveMax      = {}", self.receive_max)?;
        }
        if self.receive_timeout > -1 {
            writeln!(out, "  receiveTimeout  = {}", self.receive_timeout)?;
        }
        if self.error_code > -1 {
            writeln!(out, "  errorCode       = {}", self.error_code)?;
        }
        if let Some(s) = &self.platform_id {
            writeln!(out, "  platformId      = {}", s)?;
        }
        out.flush()
    }

    /// `DaspMsg.toString(byte[])`: `0x[` + hex bytes + `]`.
    pub(crate) fn bytes_to_string(buf: &[u8]) -> String {
        let mut s = String::from("0x[");
        for &b in buf {
            s.push_str(&byte_to_hex_string(b as i32));
        }
        s.push(']');
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_all_headers() {
        let mut m = DaspMsg::new();
        m.msg_type = HELLO;
        m.session_id = 0xffff;
        m.seq_num = 0x1234;
        m.version = VERSION_VAL;
        m.remote_id = 0xbeef;
        m.digest_algorithm = Some("MD5".into());
        m.nonce = Some(vec![1, 2, 3]);
        m.username = Some("bob".into());
        m.digest = Some(vec![9; 20]);
        m.ideal_max = 100;
        m.abs_max = 500;
        m.ack = 7;
        m.ack_more = Some(vec![0x05]);
        m.receive_max = 16;
        m.receive_timeout = 45000;
        m.error_code = 0xe4;
        m.platform_id = Some("tridium-generic-unix".into());
        m.payload = b"hi there".to_vec();
        let mut buf = vec![0u8; ABS_MAX_VAL as usize];
        let n = m.encode(&mut buf).unwrap();
        assert_eq!(buf[4], (HELLO << 4 | 14) as u8);
        let d = DaspMsg::decode(&buf, n).unwrap();
        assert_eq!(d, m);
    }

    #[test]
    fn defaults_are_not_encoded() {
        let mut m = DaspMsg::new();
        m.msg_type = WELCOME;
        m.session_id = 1;
        m.seq_num = 2;
        m.ideal_max = IDEAL_MAX_DEF;
        m.abs_max = ABS_MAX_DEF;
        m.receive_max = RECEIVE_MAX_DEF;
        m.receive_timeout = RECEIVE_TIMEOUT_DEF;
        let mut buf = [0u8; 64];
        assert_eq!(m.encode(&mut buf).unwrap(), 5);
        assert_eq!(&buf[..5], &[0, 1, 0, 2, 0x40]);
    }

    #[test]
    fn decode_errors_like_java() {
        let e = DaspMsg::decode(&[0, 0, 0, 0, 0x11, 0xfd, 0, 0], 8).unwrap_err();
        assert_eq!(e.to_java_string(), "java.lang.IllegalStateException: Unknown field id: -3");
        let e = DaspMsg::decode(&[0, 0, 0], 3).unwrap_err();
        assert_eq!(e.to_java_string(), "java.lang.ArrayIndexOutOfBoundsException: Index 3 out of bounds for length 3");
        let e = DaspMsg::decode(&[0, 0], 3).unwrap_err();
        assert_eq!(e.to_java_string(), "java.lang.IllegalArgumentException: length parameter is larger than buf");
        let mut m = DaspMsg::new();
        m.username = Some("b\u{e9}".into());
        let e = m.encode(&mut [0u8; 64]).unwrap_err();
        assert_eq!(e.to_java_string(), "java.lang.RuntimeException: String must be ASCII b\u{e9}");
    }
}
