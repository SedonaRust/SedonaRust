//! Port of `sedona.web.WebUtil` and its nested `Compressor` classes.  Owner: track (b).
//!
//! The static lookup tables are `java.util.HashMap`s; `main` prints `hdrCodesByName` in
//! iteration order, so the tables are `sedona::util::java_hash_map::JavaHashMap`s (built
//! once, in the original's insertion order, in a `OnceLock`).  The code-keyed tables are
//! plain lookups.
//!
//! The `Compressor` class hierarchy (base, `AvoidCompressor`, `IntCompressor`,
//! `MaxAgeCompressor`, `MimeTypeCompressor`, `UnsupportedCompressor`, each a singleton
//! `INST`) is the enum [`Compressor`].

use super::{out_println, InputStream};
use sedona::util::java;
use sedona::util::java_hash_map::JavaHashMap;
use sedona::util::{Exception, Result};
use std::collections::HashMap;
use std::io::Write;
use std::sync::OnceLock;

/// Header code flag: the value follows as a string.
pub(crate) const HDR_STR: i32 = 0x80;
/// Header code of an uncompressed header (name and value as strings).
pub(crate) const HDR_STR_UNC: i32 = 0xFF;

/// The nested compressor classes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Compressor {
    /// `Compressor.INST`: `compress` gives -1, `decompress` is `String.valueOf` / identity.
    Base,
    /// `AvoidCompressor.INST`: prints `Warning: use max-age directive instead!`.
    Avoid,
    /// `IntCompressor.INST`: `Integer.decode`, -1 outside 0..=0xFFFF.
    Int,
    /// `MaxAgeCompressor.INST`: the number after `max-age=`.
    MaxAge,
    /// `MimeTypeCompressor.INST`: the mime type table (up to the first comma).
    MimeType,
    /// `UnsupportedCompressor.INST`: `IOException("Unsupported Header")` everywhere.
    Unsupported,
}

fn unsupported() -> Exception {
    Exception::io("Unsupported Header")
}

impl Compressor {
    /// `compress(String)`; a malformed number is an `IOException` with the
    /// `NumberFormatException`'s message.
    pub fn compress(self, val: &str) -> Result<i32> {
        match self {
            Compressor::Base => Ok(-1),
            Compressor::Avoid => {
                out_println("Warning: use max-age directive instead!");
                Ok(-1)
            }
            Compressor::Int => {
                let i = java::decode_int(val).map_err(|e| Exception::io(e.message()))?;
                Ok(if !(0..=0xFFFF).contains(&i) { -1 } else { i })
            }
            Compressor::MaxAge => match val.find("max-age=") {
                // indexOf/substring: the byte offset of the match is the same cut
                Some(ndx) => java::parse_int(&val[ndx + 8..]).map_err(|e| Exception::io(e.message())),
                None => Ok(-1),
            },
            Compressor::MimeType => {
                let name = match val.find(',') {
                    Some(ndx) => &val[..ndx],
                    None => val,
                };
                Ok(tables().mime_types_by_name.get(name).copied().unwrap_or(-1))
            }
            Compressor::Unsupported => Err(unsupported()),
        }
    }

    /// `decompress(int)`
    pub fn decompress_int(self, i: i32) -> Result<String> {
        match self {
            Compressor::Base | Compressor::Avoid | Compressor::Int => Ok(i.to_string()),
            Compressor::MaxAge => Ok(format!("max-age={}", i)),
            Compressor::MimeType => Ok(tables().mime_types_by_code.get(&i).copied().unwrap_or("").to_string()),
            Compressor::Unsupported => Err(unsupported()),
        }
    }

    /// `decompress(String)`
    pub fn decompress_str(self, s: &str) -> Result<String> {
        match self {
            Compressor::Unsupported => Err(unsupported()),
            _ => Ok(s.to_string()),
        }
    }

    /// The Java class's simple name (`MimeTypeCompressor`, ...).
    #[cfg(test)]
    pub(crate) fn class_name(self) -> &'static str {
        match self {
            Compressor::Base => "Compressor",
            Compressor::Avoid => "AvoidCompressor",
            Compressor::Int => "IntCompressor",
            Compressor::MaxAge => "MaxAgeCompressor",
            Compressor::MimeType => "MimeTypeCompressor",
            Compressor::Unsupported => "UnsupportedCompressor",
        }
    }
}

/// The static tables.
pub(crate) struct Tables {
    pub(crate) hdr_codes_by_name: JavaHashMap<i32>,
    pub(crate) hdr_names_by_code: HashMap<i32, &'static str>,
    pub(crate) mime_types_by_name: JavaHashMap<i32>,
    pub(crate) mime_types_by_code: HashMap<i32, &'static str>,
    pub(crate) comps_by_name: JavaHashMap<Compressor>,
    pub(crate) comps_by_code: HashMap<i32, Compressor>,
    pub(crate) m_names_by_code: HashMap<i32, &'static str>,
    pub(crate) m_codes_by_name: JavaHashMap<i32>,
    pub(crate) http_reasons_by_code: HashMap<i32, &'static str>,
}

// The static initializer's tables, in its insertion order.  (`hdrNamesByCode` holds the
// same pairs as `hdrCodesByName`; the commented-out compressor entries are left out.)
const HDR_CODES: [(&str, i32); 51] = [
    ("Accept", 0x01),
    ("Accept-Charset", 0x02),
    ("Accept-Encoding", 0x03),
    ("Accept-Language", 0x04),
    ("Accept-Ranges", 0x05),
    ("Age", 0x06),
    ("Allow", 0x07),
    ("Authorization", 0x08),
    ("Awake-Time", 0x09),
    ("Cache-Control", 0x0A),
    ("Connection", 0x0B),
    ("Content-Encoding", 0x0C),
    ("Content-Language", 0x0D),
    ("Content-Length", 0x0E),
    ("Content-Location", 0x0F),
    ("Content-MD5", 0x10),
    ("Content-Type", 0x11),
    ("Cookie", 0x12),
    ("Date", 0x13),
    ("ETag", 0x14),
    ("Expect", 0x15),
    ("Expires", 0x16),
    ("From", 0x17),
    ("Host", 0x18),
    ("If-Match", 0x19),
    ("If-Modified-Since", 0x1A),
    ("If-None-Match", 0x1B),
    ("If-Range", 0x1C),
    ("If-Unmodified-Since", 0x1D),
    ("Last-Modified", 0x1E),
    ("Location", 0x1F),
    ("Max-Forwards", 0x20),
    ("Pragma", 0x21),
    ("Proxy-Authenticate", 0x22),
    ("Proxy-Authorization", 0x23),
    ("Range", 0x24),
    ("Referer", 0x25),
    ("Retry-After", 0x26),
    ("Server", 0x27),
    ("Set-Cookie", 0x28),
    ("Sleep-Time", 0x29),
    ("TE", 0x2A),
    ("Transaction-Id", 0x2B),
    ("Trailer", 0x2C),
    ("Transfer-Encoding", 0x2D),
    ("Upgrade", 0x2E),
    ("User-Agent", 0x2F),
    ("Vary", 0x30),
    ("Via", 0x31),
    ("Warning", 0x32),
    ("WWW-Authenticate", 0x33),
];
const COMPS_BY_NAME: [(&str, Compressor); 15] = [
    ("Accept", Compressor::MimeType),
    ("Age", Compressor::Int),
    ("Awake-Time", Compressor::Int),
    ("Cache-Control", Compressor::MaxAge),
    ("Content-Length", Compressor::Int),
    ("Content-Type", Compressor::MimeType),
    ("ETag", Compressor::Int),
    ("Expect", Compressor::Int),
    ("If-Match", Compressor::Int),
    ("If-None-Match", Compressor::Int),
    ("Max-Forwards", Compressor::Int),
    ("Retry-After", Compressor::Int),
    ("Sleep-Time", Compressor::Int),
    ("Transaction-Id", Compressor::Int),
    ("Warning", Compressor::Int),
];
const COMPS_BY_CODE: [(i32, Compressor); 15] = [
    (0x01, Compressor::MimeType),
    (0x06, Compressor::Int),
    (0x09, Compressor::Int),
    (0x0A, Compressor::MaxAge),
    (0x0E, Compressor::Int),
    (0x11, Compressor::MimeType),
    (0x14, Compressor::Int),
    (0x15, Compressor::Int),
    (0x19, Compressor::Int),
    (0x1B, Compressor::Int),
    (0x20, Compressor::Int),
    (0x26, Compressor::Int),
    (0x29, Compressor::Int),
    (0x2B, Compressor::Int),
    (0x32, Compressor::Int),
];
const MIME_TYPES: [(&str, i32); 5] = [
    ("text/plain", 0xB001),
    ("text/html", 0xB002),
    ("text/xml", 0xB003),
    ("text/csv", 0xB004),
    ("application/octet-stream", 0xA001),
];
const METHODS: [(&str, i32); 7] =
    [("DELETE", 0x44), ("GET", 0x47), ("HEAD", 0x48), ("OPTIONS", 0x4F), ("POST", 0x50), ("PUT", 0x55), ("TRACE", 0x54)];
const HTTP_REASONS: [(i32, &str); 14] = [
    (200, "OK"),
    (202, "Accepted"),
    (204, "No Content"),
    (301, "Moved Permanently"),
    (304, "Not Modified"),
    (307, "Temporary Redirect"),
    (400, "Bad Request"),
    (401, "Unauthorized"),
    (404, "Not Found"),
    (408, "Request Timeout"),
    (500, "Internal Server Error"),
    (501, "Not Implemented"),
    (502, "Bad Gateway"),
    (504, "Gateway Timeout"),
];

/// The tables, built on first use.
pub(crate) fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(|| {
        fn by_name<V: Copy>(pairs: &[(&str, V)]) -> JavaHashMap<V> {
            let mut m = JavaHashMap::default();
            for &(k, v) in pairs {
                m.put(k, v);
            }
            m
        }
        Tables {
            hdr_codes_by_name: by_name(&HDR_CODES),
            hdr_names_by_code: HDR_CODES.iter().map(|&(n, c)| (c, n)).collect(),
            mime_types_by_name: by_name(&MIME_TYPES),
            mime_types_by_code: MIME_TYPES.iter().map(|&(n, c)| (c, n)).collect(),
            comps_by_name: by_name(&COMPS_BY_NAME),
            comps_by_code: COMPS_BY_CODE.iter().copied().collect(),
            m_names_by_code: METHODS.iter().map(|&(n, c)| (c, n)).collect(),
            m_codes_by_name: by_name(&METHODS),
            http_reasons_by_code: HTTP_REASONS.iter().copied().collect(),
        }
    })
}

////////////////////////////////////////////////////////////////
// I/O
////////////////////////////////////////////////////////////////

/// Read a null-terminated string from the input stream (`IOException("invalid char:" + c)`
/// above 0x7F, which includes end of stream: `(char)-1` is U+FFFF).
pub fn read_str(input: &mut dyn InputStream) -> Result<String> {
    let mut sb = String::new();
    loop {
        // (char)in.read()
        let c = (input.read()? as u32) & 0xFFFF;
        if c > 0x7F {
            let ch = char::from_u32(c).unwrap_or('\u{FFFD}');
            return Err(Exception::io(format!("invalid char:{}", ch)));
        }
        if c == 0 {
            return Ok(sb);
        }
        sb.push(c as u8 as char);
    }
}

/// Read a two-byte unsigned integer from the input stream (`(in.read() << 8) | in.read()`,
/// end of stream included).
pub fn read_u2(input: &mut dyn InputStream) -> Result<i32> {
    let hi = input.read()?;
    let lo = input.read()?;
    Ok((hi << 8) | lo)
}

/// Write a null-terminated string (UTF-8) to the output stream.
pub fn write_str(s: &str, out: &mut dyn Write) -> Result<()> {
    out.write_all(s.as_bytes())?;
    out.write_all(&[0])?;
    Ok(())
}

/// Write a two-byte unsigned integer to the output stream.
pub fn write_u2(i: i32, out: &mut dyn Write) -> Result<()> {
    out.write_all(&[((i >> 8) & 0xFF) as u8, (i & 0xFF) as u8])?;
    Ok(())
}

////////////////////////////////////////////////////////////////
// Public API
////////////////////////////////////////////////////////////////

/// Read a compressed header from the input stream and decompress it to the HTTP/1.1
/// header value.
pub fn read_header(hcode: i32, input: &mut dyn InputStream) -> Result<String> {
    match get_compressor_by_code(hcode & !HDR_STR) {
        Some(comp) => {
            if (hcode & HDR_STR) != 0 {
                comp.decompress_str(&read_str(input)?)
            } else {
                comp.decompress_int(read_u2(input)?)
            }
        }
        None => read_str(input),
    }
}

/// Write an HTTP/1.1 header to the output stream by first compressing it to binary format
/// and using the compressed code if possible.  Headers without a compressor are silently
/// dropped; a value that fails to compress prints `Cannot compress header: ..` and is
/// dropped.  (Note: doesn't handle uncompressed u2 headers yet...)
pub fn write_header(name: &str, value: &str, out: &mut dyn Write) -> Result<()> {
    // if no compressor, strip the header
    let comp = match get_compressor_by_name(name) {
        Some(c) => c,
        None => return Ok(()),
    };

    let hc = compress_header_name(name);
    let ival = match comp.compress(value) {
        Ok(i) => i,
        Err(e) => {
            out_println(&format!("Cannot compress header: {}: {} >>>{}", name, value, e.to_java_string()));
            return Ok(());
        }
    };

    if hc < 0 {
        out.write_all(&[HDR_STR_UNC as u8])?;
        write_str(name, out)?;
        write_str(value, out)?;
    }
    if ival >= 0 {
        out.write_all(&[hc as u8])?;
        write_u2(ival, out)?;
    } else {
        out.write_all(&[(hc | HDR_STR) as u8])?;
        write_str(value, out)?;
    }
    Ok(())
}

/// Compress an HTTP/1.1 header name to the binary code (-1 if unknown).
pub fn compress_header_name(header_name: &str) -> i32 {
    tables().hdr_codes_by_name.get(header_name).copied().unwrap_or(-1)
}

/// Decompress a binary coded header to HTTP/1.1 (`None`: the Java `null`).
pub fn decompress_header_name(hcode: i32) -> Option<&'static str> {
    tables().hdr_names_by_code.get(&(hcode & !HDR_STR)).copied()
}

/// Compress an HTTP/1.1 method name to the binary code (-1 if unknown).
pub fn compress_method(mname: &str) -> i32 {
    tables().m_codes_by_name.get(mname).copied().unwrap_or(-1)
}

/// Decompress a binary coded method name to HTTP/1.1.
pub fn decompress_method(mcode: i32) -> Option<&'static str> {
    tables().m_names_by_code.get(&mcode).copied()
}

/// Compress an HTTP/1.1 status code to one byte.
pub fn compress_status_code(scode: i32) -> i32 {
    ((scode / 100).wrapping_shl(5)) | ((scode % 100) & 0x1F)
}

/// Decompress a one-byte status code to HTTP/1.1.
pub fn decompress_status_code(sc: i32) -> i32 {
    let sc = sc & 0xFF;
    ((sc >> 5) * 100) + (sc & 0x1F)
}

/// Convert an HTTP code to the corresponding reason text (`-` if unknown).
pub fn http_code_to_reason(code: i32) -> &'static str {
    tables().http_reasons_by_code.get(&code).copied().unwrap_or("-")
}

////////////////////////////////////////////////////////////////
// Convenience
////////////////////////////////////////////////////////////////

/// `MaxAgeCompressor.INST.compress(cacheControl) * 1000L`
pub fn compress_max_age(cache_control: &str) -> Result<i64> {
    Ok(Compressor::MaxAge.compress(cache_control)? as i64 * 1000)
}

/// `IntCompressor.INST.compress(val)`
pub fn compress_int(val: &str) -> Result<i32> {
    Compressor::Int.compress(val)
}

/// `getCompressor(String headerName)`
pub(crate) fn get_compressor_by_name(header_name: &str) -> Option<Compressor> {
    tables().comps_by_name.get(header_name).copied()
}

/// `getCompressor(int headerCode)`
pub(crate) fn get_compressor_by_code(header_code: i32) -> Option<Compressor> {
    tables().comps_by_code.get(&header_code).copied()
}

////////////////////////////////////////////////////////////////
// Test
////////////////////////////////////////////////////////////////

struct Verifier {
    count: i32,
}

impl Verifier {
    fn verify_int(&mut self, i1: i32, i2: i32) -> Result<()> {
        if i1 != i2 {
            return Err(Exception::runtime(format!("{} != {}", i1, i2)));
        }
        self.count += 1;
        Ok(())
    }

    /// `verify(Object, Object)` with `o1.equals(o2)`; a `null` first argument is the
    /// original's `NullPointerException`.
    fn verify_str(&mut self, s1: Option<&str>, s2: &str) -> Result<()> {
        match s1 {
            None => Err(Exception::new(
                "java.lang.NullPointerException",
                "Cannot invoke \"Object.equals(Object)\" because \"o1\" is null",
            )),
            Some(s1) if s1 != s2 => Err(Exception::runtime(format!("{} != {}", s1, s2))),
            Some(_) => {
                self.count += 1;
                Ok(())
            }
        }
    }
}

/// `WebUtil.main`: print `hdrCodesByName` (HashMap order), run the self checks, print
/// `total verifies: <n>`.  A failed check is the original's `RuntimeException`.
pub fn main(args: &[String]) -> Result<()> {
    let _ = args;
    out_println("hdrCodesByName:");
    for (k, v) in tables().hdr_codes_by_name.iter() {
        out_println(&format!("{} --> {}", k, v));
    }

    let mut v = Verifier { count: 0 };

    // method
    for &(name, code) in &[
        ("DELETE", 0x44),
        ("GET", 0x47),
        ("HEAD", 0x48),
        ("OPTIONS", 0x4F),
        ("POST", 0x50),
        ("PUT", 0x55),
        ("TRACE", 0x54),
    ] {
        v.verify_int(compress_method(name), code)?;
    }
    for &(code, name) in &[
        (0x44, "DELETE"),
        (0x47, "GET"),
        (0x48, "HEAD"),
        (0x4F, "OPTIONS"),
        (0x50, "POST"),
        (0x55, "PUT"),
        (0x54, "TRACE"),
    ] {
        v.verify_str(decompress_method(code), name)?;
    }

    // status code
    for &(scode, sc) in &[(200, 0x40), (400, 0x80), (404, 0x84), (202, 0x42), (100, 0x20), (500, 0xA0)] {
        v.verify_int(compress_status_code(scode), sc)?;
        v.verify_int(decompress_status_code(sc), scode)?;
    }

    // mime type
    let r: Result<()> = (|| {
        let chn = compress_header_name("Accept");
        out_println(&format!("chn={}", chn));
        v.verify_int(chn, 0x01)?;
        let comp = get_compressor_by_name("Accept")
            .ok_or_else(|| Exception::new("java.lang.NullPointerException", "getCompressor(\"Accept\") is null"))?;
        let c = comp.compress("application/octet-stream,text/plain,text/html")?;
        out_println(&format!("c={}", c));
        v.verify_int(c, 0xA001)?;
        Ok(())
    })();
    if let Err(e) = r {
        jeprintln!("{}", e.to_java_string());
    }

    out_println(&format!("total verifies: {}", v.count));
    Ok(())
}
