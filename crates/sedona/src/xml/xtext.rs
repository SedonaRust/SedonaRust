//! Port of `sedona.xml.XText`.

use super::XWriter;
use std::fmt;

/// XText is the XContent element child used to store character data.  XText is used to
/// model both CDATA sections and normal character data.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct XText {
    pub(crate) data: String,
    pub(crate) cdata: bool,
}

impl XText {
    /// Create text with specified String.
    pub fn new(string: &str) -> XText {
        XText { data: string.to_string(), cdata: false }
    }

    /// Create a CDATA section with specified String.
    pub fn new_cdata(string: &str) -> XText {
        XText { data: string.to_string(), cdata: true }
    }

    /// Return true if this XText models a CDATA section of data.
    pub fn is_cdata(&self) -> bool {
        self.cdata
    }

    /// Set the CDATA flag.
    pub fn set_cdata(&mut self, cdata: bool) {
        self.cdata = cdata;
    }

    /// Get the character data as a string.
    pub fn string(&self) -> &str {
        &self.data
    }

    /// Get the length of the character data in UTF-16 code units (Java's `length()`).
    pub fn length(&self) -> usize {
        crate::util::java::string_length(&self.data)
    }

    /// Append the specified character to the end of the character data.
    pub fn append_char(&mut self, c: char) {
        self.data.push(c);
    }

    /// Append the specified string to the end of the character data.
    pub fn append(&mut self, s: &str) {
        self.data.push_str(s);
    }

    /// Replace the character data.
    pub fn set_string(&mut self, s: &str) {
        self.data.clear();
        self.data.push_str(s);
    }

    /// Make a new cloned copy of this XText instance.
    pub fn copy(&self) -> XText {
        self.clone()
    }

    /// Write to the specified XWriter stream: a CDATA section verbatim, other text escaped
    /// with [`XWriter::safe`] leaving `\n`, `\r` and `\t` alone.
    pub fn write(&self, out: &mut XWriter<'_>) {
        if self.cdata {
            out.w("<![CDATA[");
            out.w(self.data.as_str());
            out.w("]]>");
        } else {
            out.safe(&self.data, false);
        }
    }
}

impl fmt::Display for XText {
    /// Return `string()`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basics() {
        let mut t = XText::new("ab");
        t.append_char('c');
        t.append("d\u{1F600}");
        assert_eq!(t.string(), "abcd\u{1F600}");
        assert_eq!(t.length(), 6);
        assert!(!t.is_cdata());
        t.set_cdata(true);
        assert!(t.copy().is_cdata());
        t.set_string("x");
        assert_eq!(t.to_string(), "x");
        assert!(XText::new_cdata("x").is_cdata());
    }

    #[test]
    fn write() {
        let render = |t: &XText| {
            let mut bytes = Vec::new();
            {
                let mut out = XWriter::new(&mut bytes);
                t.write(&mut out);
                out.close().unwrap();
            }
            String::from_utf8(bytes).unwrap()
        };
        assert_eq!(render(&XText::new("a<b>&\"'\n\t\r\u{1}\u{e9}")), "a&lt;b&gt;&amp;&#x22;&#x27;\n\t\r&#x1;&#xe9;");
        assert_eq!(render(&XText::new_cdata("a<b>&\"\u{e9}")), "<![CDATA[a<b>&\"\u{e9}]]>");
    }
}
