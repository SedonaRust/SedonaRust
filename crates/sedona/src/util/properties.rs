//! The subset of `java.util.Properties` the Sedona tools use: `load(InputStream)` and
//! `getProperty`.
//!
//! `lib/sedona.properties` (and the `version.txt` inside the original jars) are read with
//! `Properties.load`, whose line format is the JDK's own: ISO-8859-1 bytes, `#`/`!` comment
//! lines, `=`/`:`/whitespace separators, backslash line continuation and `\t \n \r \f
//! \uXXXX` escapes.  That grammar is implemented here; no crate reproduces it exactly.
//!
//! Unlike `java.util.Properties` (a hash table with unspecified iteration order) this type
//! iterates in insertion order.  Nothing in the original depends on the iteration order.

use super::{Exception, Result};
use std::io::Read;

/// An ordered `key = value` table with `java.util.Properties` parsing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Properties {
    entries: Vec<(String, String)>,
}

impl Properties {
    pub fn new() -> Self {
        Properties { entries: Vec::new() }
    }

    /// `Properties.load(InputStream)`: read the whole stream and add its entries.
    pub fn load(&mut self, mut input: impl Read) -> Result<()> {
        let mut bytes = Vec::new();
        input.read_to_end(&mut bytes)?;
        self.load_bytes(&bytes)
    }

    /// `Properties.load` on an in-memory file.  Bytes are ISO-8859-1.
    pub fn load_bytes(&mut self, bytes: &[u8]) -> Result<()> {
        let chars: Vec<char> = bytes.iter().map(|&b| b as char).collect();
        let mut off = 0;
        let mut line: Vec<char> = Vec::new();
        while read_line(&chars, &mut off, &mut line) {
            self.load_line(&line)?;
        }
        Ok(())
    }

    fn load_line(&mut self, line: &[char]) -> Result<()> {
        let is_ws = |c: char| c == ' ' || c == '\t' || c == '\x0c';
        let limit = line.len();
        let mut key_len = 0;
        let mut value_start = limit;
        let mut has_sep = false;
        let mut preceding_backslash = false;
        while key_len < limit {
            let c = line[key_len];
            if (c == '=' || c == ':') && !preceding_backslash {
                value_start = key_len + 1;
                has_sep = true;
                break;
            } else if is_ws(c) && !preceding_backslash {
                value_start = key_len + 1;
                break;
            }
            preceding_backslash = if c == '\\' { !preceding_backslash } else { false };
            key_len += 1;
        }
        while value_start < limit {
            let c = line[value_start];
            if !is_ws(c) {
                if !has_sep && (c == '=' || c == ':') {
                    has_sep = true;
                } else {
                    break;
                }
            }
            value_start += 1;
        }
        let key = load_convert(&line[..key_len])?;
        let value = load_convert(&line[value_start..])?;
        self.set_property(&key, &value);
        Ok(())
    }

    /// `Properties.getProperty(key)`
    pub fn get_property(&self, key: &str) -> Option<&str> {
        self.entries.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }

    /// `Properties.getProperty(key, defaultValue)`
    pub fn get_property_or<'a>(&'a self, key: &str, def: &'a str) -> &'a str {
        self.get_property(key).unwrap_or(def)
    }

    /// `Properties.setProperty(key, value)`; returns the previous value.
    pub fn set_property(&mut self, key: &str, value: &str) -> Option<String> {
        if let Some(e) = self.entries.iter_mut().find(|(k, _)| k == key) {
            return Some(std::mem::replace(&mut e.1, value.to_string()));
        }
        self.entries.push((key.to_string(), value.to_string()));
        None
    }

    /// Remove a key; returns its value.
    pub fn remove(&mut self, key: &str) -> Option<String> {
        let i = self.entries.iter().position(|(k, _)| k == key)?;
        Some(self.entries.remove(i).1)
    }

    /// The keys, in insertion order.
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().map(|(k, _)| k.as_str())
    }

    /// The entries, in insertion order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.entries.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Apply `String.trim()` to every value (what `sedona.Env` does after loading).
    pub fn trim_values(&mut self) {
        for e in self.entries.iter_mut() {
            let t = super::java::trim(&e.1);
            if t.len() != e.1.len() {
                e.1 = t.to_string();
            }
        }
    }
}

/// `Properties.LineReader.readLine` (JDK 21), state for state: read the next logical line
/// into `line`, skipping blank and comment lines and joining continuation lines.  Returns
/// false at the end of the input.
///
/// Its corners are kept: a `#` or `!` starts a comment whenever the logical line is still
/// empty (even right after a continuation), and a lone backslash at the very end of the
/// input yields an empty logical line (hence an entry with an empty key).
fn read_line(chars: &[char], off: &mut usize, line: &mut Vec<char>) -> bool {
    line.clear();
    let n = chars.len();
    let mut skip_white_space = true;
    let mut appended_line_begin = false;
    let mut preceding_backslash = false;

    loop {
        if *off >= n {
            if line.is_empty() {
                return false;
            }
            if preceding_backslash {
                line.pop();
            }
            return true;
        }

        let c = chars[*off];
        *off += 1;

        if skip_white_space {
            if c == ' ' || c == '\t' || c == '\x0c' {
                continue;
            }
            if !appended_line_begin && (c == '\r' || c == '\n') {
                continue;
            }
            skip_white_space = false;
            appended_line_begin = false;
        }
        if line.is_empty() && (c == '#' || c == '!') {
            // Comment, consume the rest of the line
            loop {
                if *off >= n {
                    return false;
                }
                let b = chars[*off];
                *off += 1;
                if b == '\r' || b == '\n' {
                    break;
                }
            }
            skip_white_space = true;
            continue;
        }

        if c != '\n' && c != '\r' {
            line.push(c);
            // flip the preceding backslash flag
            preceding_backslash = if c == '\\' { !preceding_backslash } else { false };
        } else {
            // reached EOL
            if line.is_empty() {
                skip_white_space = true;
                continue;
            }
            if *off >= n {
                // EOF
                if preceding_backslash {
                    line.pop();
                }
                return true;
            }
            if preceding_backslash {
                // backslash at EOL is not part of the line
                line.pop();
                // skip leading whitespace characters in the following line
                skip_white_space = true;
                appended_line_begin = true;
                preceding_backslash = false;
                // take care not to include any subsequent \n
                if c == '\r' && chars[*off] == '\n' {
                    *off += 1;
                }
            } else {
                return true;
            }
        }
    }
}

/// `Properties.loadConvert`: resolve backslash escapes.
fn load_convert(chars: &[char]) -> Result<String> {
    // built as UTF-16 like the original, so that an escaped surrogate pair
    // (`\ud83d\ude00`) becomes one code point; only a lone surrogate is lost (U+FFFD)
    let mut out: Vec<u16> = Vec::with_capacity(chars.len());
    let push = |out: &mut Vec<u16>, c: char| {
        let mut buf = [0u16; 2];
        out.extend_from_slice(c.encode_utf16(&mut buf));
    };
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        i += 1;
        if c != '\\' {
            push(&mut out, c);
            continue;
        }
        if i >= chars.len() {
            // cannot happen for lines produced by read_line (it removes a trailing
            // backslash)
            break;
        }
        let c = chars[i];
        i += 1;
        match c {
            'u' => {
                let mut value: u32 = 0;
                for _ in 0..4 {
                    let d = chars.get(i).and_then(|c| if c.is_ascii() { c.to_digit(16) } else { None });
                    match d {
                        Some(d) => value = (value << 4) + d,
                        None => return Err(Exception::illegal_argument("Malformed \\uxxxx encoding.")),
                    }
                    i += 1;
                }
                out.push(value as u16);
            }
            't' => push(&mut out, '\t'),
            'r' => push(&mut out, '\r'),
            'n' => push(&mut out, '\n'),
            'f' => push(&mut out, '\x0c'),
            other => push(&mut out, other),
        }
    }
    Ok(String::from_utf16_lossy(&out))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load(s: &str) -> Vec<(String, String)> {
        let mut p = Properties::new();
        p.load_bytes(s.as_bytes()).unwrap();
        p.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    fn kv(k: &str, v: &str) -> (String, String) {
        (k.to_string(), v.to_string())
    }

    #[test]
    fn basics() {
        assert_eq!(load("a=b\n"), vec![kv("a", "b")]);
        assert_eq!(load("a=b"), vec![kv("a", "b")]);
        assert_eq!(load("a = b  \r\nc:d\re f\n"), vec![kv("a", "b  "), kv("c", "d"), kv("e", "f")]);
        assert_eq!(load("# comment\n! other\n\n   \n  a=1\n"), vec![kv("a", "1")]);
        assert_eq!(load("key"), vec![kv("key", "")]);
        assert_eq!(load("key="), vec![kv("key", "")]);
        assert_eq!(load("key   value with spaces"), vec![kv("key", "value with spaces")]);
        assert_eq!(load("key = = x"), vec![kv("key", "= x")]);
        assert_eq!(load("key : :x"), vec![kv("key", ":x")]);
        assert_eq!(load("a=1\na=2\n"), vec![kv("a", "2")]);
        assert_eq!(load("=v"), vec![kv("", "v")]);
    }

    #[test]
    fn escapes_and_continuation() {
        assert_eq!(load("a\\=b=c\\td\\u0041\\q\\\\"), vec![kv("a=b", "c\tdAq\\")]);
        assert_eq!(load("a\\ b = c"), vec![kv("a b", "c")]);
        // an escaped surrogate pair is one code point (Java appends UTF-16 units)
        assert_eq!(load("k=\\ud83d\\ude00\\u00e9"), vec![kv("k", "\u{1F600}\u{e9}")]);
        assert_eq!(load("k=\\ud83dx"), vec![kv("k", "\u{FFFD}x")]);
        assert_eq!(load("a = one \\\n     two\\\n\tthree\nb=2"), vec![kv("a", "one twothree"), kv("b", "2")]);
        assert_eq!(load("a = x\\\\\nb = y"), vec![kv("a", "x\\"), kv("b", "y")]);
        assert_eq!(load("a = x\\\n#not a comment"), vec![kv("a", "x#not a comment")]);
        // ... but a comment sign is a comment whenever nothing has been collected yet
        assert_eq!(load("\\\n#c\na=b"), vec![kv("a", "b")]);
        // a lone backslash at the very end is an empty line, hence an empty key
        assert_eq!(load("\\"), vec![kv("", "")]);
        assert_eq!(load("\\\n\\\n"), vec![kv("", "")]);
        assert_eq!(load("a = x\\"), vec![kv("a", "x")]);
        assert_eq!(load("a = x\\\n\nb=1"), vec![kv("a", "x"), kv("b", "1")]);
        let mut p = Properties::new();
        assert_eq!(p.load_bytes(b"a=\\u00zz").unwrap_err().to_java_string(), "java.lang.IllegalArgumentException: Malformed \\uxxxx encoding.");
        assert_eq!(load("a=\u{e9}"), vec![kv("a", "\u{c3}\u{a9}")]); // ISO-8859-1, not UTF-8
    }

    #[test]
    fn accessors() {
        let mut p = Properties::new();
        p.load("x = 1 \ny=true".as_bytes()).unwrap();
        assert_eq!(p.get_property("x"), Some("1 "));
        p.trim_values();
        assert_eq!(p.get_property("x"), Some("1"));
        assert_eq!(p.get_property("nope"), None);
        assert_eq!(p.get_property_or("nope", "d"), "d");
        assert_eq!(p.set_property("x", "2"), Some("1".to_string()));
        assert_eq!(p.keys().collect::<Vec<_>>(), vec!["x", "y"]);
        assert_eq!(p.len(), 2);
        assert_eq!(p.remove("x"), Some("2".to_string()));
        assert!(!p.is_empty());
    }
}
