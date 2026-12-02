//! Port of `sedona.web.WebMsg`.  Owner: track (b).
//!
//! Headers are a `TreeMap` with `TextUtil.caseInsensitiveComparator` in Java: sorted
//! case-insensitively, and `put` with a key that differs only in case keeps the *first*
//! key's spelling and replaces the value.  A `BTreeMap` keyed by [`HeaderName`] (whose
//! `Ord` is `sedona::util::text_util::case_insensitive_compare`) behaves the same way.

use super::{web_util, InputStream};
use sedona::util::java;
use sedona::util::{Exception, Result};
use std::collections::BTreeMap;
use std::io::Write;

/// A header name ordered and compared case-insensitively; keeps its original spelling.
#[derive(Debug, Clone)]
pub struct HeaderName(pub String);

impl PartialEq for HeaderName {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == std::cmp::Ordering::Equal
    }
}

impl Eq for HeaderName {}

impl PartialOrd for HeaderName {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for HeaderName {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        sedona::util::text_util::case_insensitive_compare(&self.0, &other.0)
    }
}

/// WebMsg is the common base class for WebReq and WebRes.  It handles HTTP headers and
/// provides IO utility methods.
#[derive(Debug, Clone, Default)]
pub struct WebMsg {
    pub(crate) headers: BTreeMap<HeaderName, String>,
}

/// `new StringIndexOutOfBoundsException` as `String.substring` throws it (JDK 21 text).
pub(crate) fn sioobe(begin: i64, end: i64, length: usize) -> Exception {
    Exception::new(
        "java.lang.StringIndexOutOfBoundsException",
        format!("Range [{}, {}) out of bounds for length {}", begin, end, length),
    )
}

/// `s.substring(begin, end)` over UTF-16 code units, with the JDK's bounds check.
pub(crate) fn substring(s: &str, begin: i64, end: i64) -> Result<String> {
    let len = java::string_length(s);
    if begin < 0 || end > len as i64 || begin > end {
        return Err(sioobe(begin, end, len));
    }
    Ok(java::substring(s, begin as usize, end as usize))
}

/// `s.substring(begin)`
pub(crate) fn substring_from(s: &str, begin: i64) -> Result<String> {
    substring(s, begin, java::string_length(s) as i64)
}

/// `s.indexOf(c)` in UTF-16 code units, -1 if absent.
pub(crate) fn index_of(s: &str, c: char) -> i64 {
    match s.find(c) {
        Some(b) => java::string_length(&s[..b]) as i64,
        None => -1,
    }
}

/// The `NullPointerException` of `TreeMap.put(null, ..)` (the comparator's
/// `a.toString()`), as the JDK 21 helpful message words it.
pub(crate) fn null_key() -> Exception {
    Exception::new("java.lang.NullPointerException", "Cannot invoke \"Object.toString()\" because \"<parameter1>\" is null")
}

impl WebMsg {
    pub fn new() -> WebMsg {
        WebMsg::default()
    }

    /// List the set of header names.
    pub fn list(&self) -> Vec<String> {
        self.headers.keys().map(|k| k.0.clone()).collect()
    }

    /// Get a header by case-insensitive name or return `None` if not mapped.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.headers.get(&HeaderName(name.to_string())).map(|s| s.as_str())
    }

    /// Get a header by case-insensitive name or return `def` if not mapped.
    pub fn get_or<'a>(&'a self, name: &str, def: &'a str) -> &'a str {
        self.get(name).unwrap_or(def)
    }

    /// Set a header by its case-insensitive name.  Return this.
    pub fn set(&mut self, name: &str, val: &str) -> &mut WebMsg {
        // TreeMap.put keeps the key already mapped and replaces its value (so does insert)
        self.headers.insert(HeaderName(name.to_string()), val.to_string());
        self
    }

    /// Read the headers in HTTP text format (a line without a colon is the
    /// `StringIndexOutOfBoundsException` of `substring(0, -1)`).
    pub fn read_headers_text(&mut self, input: &mut dyn InputStream) -> Result<()> {
        self.headers.clear();
        loop {
            let raw = WebMsg::read_line(input)?;
            let line = java::trim(&raw);
            if line.is_empty() {
                break;
            }
            let colon = index_of(line, ':');
            let key = substring(line, 0, colon)?;
            let val = substring_from(line, colon + 1)?;
            self.set(java::trim(&key), java::trim(&val));
        }
        Ok(())
    }

    /// Write the headers in HTTP text format.
    pub fn write_headers_text(&self, out: &mut dyn Write) -> Result<()> {
        for (k, v) in &self.headers {
            WebMsg::write_line(out, &format!("{}: {}", k.0, v))?;
        }
        WebMsg::write_line(out, "")
    }

    /// Read the headers in UDP binary format.
    pub fn read_headers_binary(&mut self, input: &mut dyn InputStream) -> Result<()> {
        self.headers.clear();
        let mut hcode = input.read()?;
        while hcode > 0 {
            let name = web_util::decompress_header_name(hcode);
            let value = web_util::read_header(hcode, input)?;
            match name {
                Some(name) => self.set(name, &value),
                None => return Err(null_key()),
            };
            hcode = input.read()?;
        }
        Ok(())
    }

    /// Write the headers in UDP binary format.
    pub fn write_headers_binary(&self, out: &mut dyn Write) -> Result<()> {
        for (k, v) in &self.headers {
            web_util::write_header(&k.0, v, out)?;
        }
        out.write_all(&[0])?;
        Ok(())
    }

    /// Read an HTTP line terminated by CR LF (`EOFException` at the end of the stream).
    /// Each byte becomes one `char` (ISO-8859-1).
    pub fn read_line(input: &mut dyn InputStream) -> Result<String> {
        let mut s = String::new();
        let mut last = 0;
        loop {
            let c = input.read()?;
            if c < 0 {
                return Err(Exception::eof());
            }
            if last == '\r' as i32 && c == '\n' as i32 {
                break;
            }
            s.push(c as u8 as char);
            last = c;
        }
        // s.setLength(s.length()-1): drop the CR
        s.pop();
        Ok(s)
    }

    /// Write an HTTP line terminated by CR LF (each `char` written as its low byte).
    pub fn write_line(out: &mut dyn Write, line: &str) -> Result<()> {
        let mut b: Vec<u8> = line.encode_utf16().map(|u| (u & 0xFF) as u8).collect();
        b.extend_from_slice(b"\r\n");
        out.write_all(&b)?;
        Ok(())
    }
}
