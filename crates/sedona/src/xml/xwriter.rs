//! Port of `sedona.xml.XWriter`.

use super::XException;
use crate::util::crc32::crc32;
use crate::util::java;
use crate::util::time_zone::TimeZone;
use std::io::Write;
use std::path::Path;

/// XWriter is a specialized Writer that provides support for generating an XML output
/// stream (UTF-8).
///
/// The original reports I/O failures as an unchecked `XException` thrown from whichever
/// call hit them, which is what makes its chained `out.w(..).w(..)` style possible.  Here
/// the first failure is remembered, later writes are dropped, and [`XWriter::flush`] /
/// [`XWriter::close`] return it.  Always finish with `close()` (or `flush()`): there is no
/// flush on drop.
pub struct XWriter<'a> {
    sink: Box<dyn Write + 'a>,
    /// are we generating a zip file
    zipped: bool,
    /// the XML text collected so far when zipped
    zbuf: Vec<u8>,
    /// number of chars written
    num_written: usize,
    error: Option<std::io::Error>,
    closed: bool,
}

/// Anything `XWriter::w` and `XWriter::attr` can print: what the original passes through
/// `String.valueOf`.  Floats print the way Java prints them (`1.0`, `1.0E10`).
pub trait XWritable {
    fn x_to_string(&self) -> std::borrow::Cow<'_, str>;
}

impl XWritable for str {
    fn x_to_string(&self) -> std::borrow::Cow<'_, str> {
        std::borrow::Cow::Borrowed(self)
    }
}

impl XWritable for String {
    fn x_to_string(&self) -> std::borrow::Cow<'_, str> {
        std::borrow::Cow::Borrowed(self.as_str())
    }
}

impl XWritable for f32 {
    fn x_to_string(&self) -> std::borrow::Cow<'_, str> {
        std::borrow::Cow::Owned(java::float_to_string(*self))
    }
}

impl XWritable for f64 {
    fn x_to_string(&self) -> std::borrow::Cow<'_, str> {
        std::borrow::Cow::Owned(java::double_to_string(*self))
    }
}

macro_rules! x_writable_display {
    ($($t:ty),*) => {
        $(impl XWritable for $t {
            fn x_to_string(&self) -> std::borrow::Cow<'_, str> {
                std::borrow::Cow::Owned(self.to_string())
            }
        })*
    };
}

x_writable_display!(
    char,
    bool,
    i8,
    i16,
    i32,
    i64,
    isize,
    u8,
    u16,
    u32,
    u64,
    usize,
    crate::util::Version,
    crate::util::Abstime,
    crate::buf::Buf
);

impl<T: XWritable + ?Sized> XWritable for &T {
    fn x_to_string(&self) -> std::borrow::Cow<'_, str> {
        (**self).x_to_string()
    }
}

impl<'a> XWriter<'a> {
    ////////////////////////////////////////////////////////////////
    // Constructors
    ////////////////////////////////////////////////////////////////

    /// Construct writer for specified output stream.  The stream is written to directly;
    /// wrap files and sockets in a `BufWriter`.
    pub fn new(out: impl Write + 'a) -> XWriter<'a> {
        XWriter { sink: Box::new(out), zipped: false, zbuf: Vec::new(), num_written: 0, error: None, closed: false }
    }

    /// Construct writer for specified file (created or truncated, buffered).
    pub fn to_file(file: &Path) -> Result<XWriter<'static>, XException> {
        // new FileOutputStream(file): open errors are FileNotFoundException "<path> (<reason>)"
        let f = crate::util::create_output(file)?;
        Ok(XWriter::new(std::io::BufWriter::new(f)))
    }

    ////////////////////////////////////////////////////////////////
    // Public
    ////////////////////////////////////////////////////////////////

    /// Write the specified value and return this.
    pub fn w<T: XWritable>(&mut self, x: T) -> &mut Self {
        let s = x.x_to_string();
        self.write_str(&s);
        self
    }

    /// Write a newline character and return this.
    pub fn nl(&mut self) -> &mut Self {
        self.write_str("\n");
        self
    }

    /// Write the specified number of spaces (none if negative).
    pub fn indent(&mut self, indent: i32) -> &mut Self {
        for _ in 0..indent.max(0) {
            self.write_str(" ");
        }
        self
    }

    /// Write an attribute pair `name="value"` where the value is written using safe().
    pub fn attr<T: XWritable>(&mut self, name: &str, value: T) -> &mut Self {
        let value = value.x_to_string();
        self.write_str(name);
        self.write_str("=\"");
        self.safe(&value, true);
        self.write_str("\"");
        self
    }

    /// This write the standard prolog `<?xml version="1.0" encoding="UTF-8"?>`.
    pub fn prolog(&mut self) -> &mut Self {
        self.write_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
        self
    }

    ////////////////////////////////////////////////////////////////
    // Safe
    ////////////////////////////////////////////////////////////////

    /// Write each character of the string "safely", see [`XWriter::safe_char`].  The
    /// original's one argument `safe(String)` is `safe(s, true)`.
    pub fn safe(&mut self, s: &str, escape_whitespace: bool) -> &mut Self {
        let escaped = XWriter::safe_string(s, escape_whitespace);
        // the original counts nothing for safe() output; keep numWritten untouched
        self.raw(escaped.as_bytes());
        self
    }

    /// Write a "safe" character.  This method will escape unsafe characters common in XML
    /// and HTML markup.
    ///
    /// * `<` -> `&lt;`
    /// * `>` -> `&gt;`
    /// * `&` -> `&amp;`
    /// * `'` -> `&#x27;`
    /// * `"` -> `&#x22;`
    /// * Below 0x20 -> `&#x{hex};`
    /// * Above 0x7E -> `&#x{hex};`
    ///
    /// With `escape_whitespace` false, `\n`, `\r` and `\t` are written as they are.
    ///
    /// `c` is a UTF-16 code unit as in the original: a character outside the basic
    /// multilingual plane is written as two escaped surrogates.
    pub fn safe_char(&mut self, c: u16, escape_whitespace: bool) -> &mut Self {
        let mut s = String::new();
        XWriter::safe_unit(&mut s, c, escape_whitespace);
        self.num_written += 1;
        self.raw(s.as_bytes());
        self
    }

    /// The escaped form of a string, as [`XWriter::safe`] writes it.
    pub fn safe_string(s: &str, escape_whitespace: bool) -> String {
        let mut out = String::with_capacity(s.len() + 8);
        if s.is_ascii() {
            for &b in s.as_bytes() {
                XWriter::safe_unit(&mut out, b as u16, escape_whitespace);
            }
        } else {
            for u in s.encode_utf16() {
                XWriter::safe_unit(&mut out, u, escape_whitespace);
            }
        }
        out
    }

    fn safe_unit(out: &mut String, c: u16, escape_whitespace: bool) {
        if c < 0x20 || c > 0x7e || c == '\'' as u16 || c == '"' as u16 {
            if !escape_whitespace && (c == '\n' as u16 || c == '\r' as u16 || c == '\t' as u16) {
                out.push(c as u8 as char);
                return;
            }
            out.push_str("&#x");
            out.push_str(&format!("{:x}", c));
            out.push(';');
        } else if c == '<' as u16 {
            out.push_str("&lt;");
        } else if c == '>' as u16 {
            out.push_str("&gt;");
        } else if c == '&' as u16 {
            out.push_str("&amp;");
        } else {
            out.push(c as u8 as char);
        }
    }

    ////////////////////////////////////////////////////////////////
    // Zip
    ////////////////////////////////////////////////////////////////

    /// Return if this XWriter is being used to generate a PKZIP file containing the XML
    /// document.  See `set_zipped()`.
    pub fn is_zipped(&self) -> bool {
        self.zipped
    }

    /// If set to true, then XWriter generates a compressed PKZIP file with one entry called
    /// "file.xml".  This method cannot be called once bytes have been written.  Zipped
    /// XWriters should only be used with stand alone files, it should not be used in
    /// streams mixed with other data.  This feature is used in conjunction with XParser,
    /// which automatically detects plain text XML versuse PKZIP documents.
    pub fn set_zipped(&mut self, zipped: bool) -> Result<(), XException> {
        if self.num_written != 0 {
            return Err(XException::of_class(
                "java.lang.IllegalStateException",
                "Cannot setZipped after data has been written",
            ));
        }
        self.zipped = zipped;
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // Writer
    ////////////////////////////////////////////////////////////////

    /// Write a single character.
    pub fn write_char(&mut self, c: char) {
        let mut buf = [0u8; 4];
        self.num_written += c.len_utf16();
        self.raw(c.encode_utf8(&mut buf).as_bytes());
    }

    /// Write a string.
    pub fn write_str(&mut self, s: &str) {
        self.num_written += java::string_length(s);
        self.raw(s.as_bytes());
    }

    fn raw(&mut self, bytes: &[u8]) {
        if self.error.is_some() || self.closed {
            return;
        }
        if self.zipped {
            self.zbuf.extend_from_slice(bytes);
        } else if let Err(e) = self.sink.write_all(bytes) {
            self.error = Some(e);
        }
    }

    /// The first I/O error hit so far, if any, as the original's
    /// `XException(e.toString())`.
    fn take_error(&mut self) -> Result<(), XException> {
        match self.error.take() {
            None => Ok(()),
            Some(e) => {
                let text = crate::util::Exception::from(e).to_java_string();
                // stay failed: later calls report the same problem
                self.error = Some(std::io::Error::new(std::io::ErrorKind::Other, text.clone()));
                Err(XException { class: super::xexception::XEXCEPTION, msg: text.clone(), location: None, cause: Some(text) })
            }
        }
    }

    /// Flush the underlying stream and report the first write error, if there was one.
    /// (A zipped writer produces its output on `close()`.)
    pub fn flush(&mut self) -> Result<(), XException> {
        if self.error.is_none() && !self.closed {
            if let Err(e) = self.sink.flush() {
                self.error = Some(e);
            }
        }
        self.take_error()
    }

    /// Finish the document: writes the zip container if zipped, flushes, and reports the
    /// first write error, if there was one.  Further writes are ignored.
    pub fn close(&mut self) -> Result<(), XException> {
        if !self.closed {
            if self.zipped && self.error.is_none() {
                let zip = zip_single_entry("file.xml", &self.zbuf);
                self.zbuf.clear();
                match zip {
                    Ok(bytes) => {
                        if let Err(e) = self.sink.write_all(&bytes) {
                            self.error = Some(e);
                        }
                    }
                    Err(e) => self.error = Some(e),
                }
            }
            if self.error.is_none() {
                if let Err(e) = self.sink.flush() {
                    self.error = Some(e);
                }
            }
            self.closed = true;
        }
        self.take_error()
    }
}

/// A PKZIP file with one deflated entry, laid out the way `java.util.zip.ZipOutputStream`
/// writes a streamed entry: local header with the data descriptor and UTF-8 flags, the
/// deflated data, the data descriptor, the central directory and its end record.  (The
/// deflate bytes themselves depend on the compressor and are not the JDK's.)
fn zip_single_entry(name: &str, data: &[u8]) -> std::io::Result<Vec<u8>> {
    let mut enc = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
    enc.write_all(data)?;
    let deflated = enc.finish()?;
    let crc = crc32(data);
    let (dos_time, dos_date) = dos_now();
    let flags: u16 = 0x0808;

    let mut z = Vec::with_capacity(deflated.len() + 128);
    // local file header
    z.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
    z.extend_from_slice(&20u16.to_le_bytes());
    z.extend_from_slice(&flags.to_le_bytes());
    z.extend_from_slice(&8u16.to_le_bytes());
    z.extend_from_slice(&dos_time.to_le_bytes());
    z.extend_from_slice(&dos_date.to_le_bytes());
    z.extend_from_slice(&0u32.to_le_bytes());
    z.extend_from_slice(&0u32.to_le_bytes());
    z.extend_from_slice(&0u32.to_le_bytes());
    z.extend_from_slice(&(name.len() as u16).to_le_bytes());
    z.extend_from_slice(&0u16.to_le_bytes());
    z.extend_from_slice(name.as_bytes());
    z.extend_from_slice(&deflated);
    // data descriptor
    z.extend_from_slice(&0x0807_4b50u32.to_le_bytes());
    z.extend_from_slice(&crc.to_le_bytes());
    z.extend_from_slice(&(deflated.len() as u32).to_le_bytes());
    z.extend_from_slice(&(data.len() as u32).to_le_bytes());
    // central directory
    let cd_offset = z.len() as u32;
    z.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
    z.extend_from_slice(&20u16.to_le_bytes());
    z.extend_from_slice(&20u16.to_le_bytes());
    z.extend_from_slice(&flags.to_le_bytes());
    z.extend_from_slice(&8u16.to_le_bytes());
    z.extend_from_slice(&dos_time.to_le_bytes());
    z.extend_from_slice(&dos_date.to_le_bytes());
    z.extend_from_slice(&crc.to_le_bytes());
    z.extend_from_slice(&(deflated.len() as u32).to_le_bytes());
    z.extend_from_slice(&(data.len() as u32).to_le_bytes());
    z.extend_from_slice(&(name.len() as u16).to_le_bytes());
    z.extend_from_slice(&0u16.to_le_bytes()); // extra
    z.extend_from_slice(&0u16.to_le_bytes()); // comment
    z.extend_from_slice(&0u16.to_le_bytes()); // disk
    z.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
    z.extend_from_slice(&0u32.to_le_bytes()); // external attrs
    z.extend_from_slice(&0u32.to_le_bytes()); // local header offset
    z.extend_from_slice(name.as_bytes());
    let cd_size = z.len() as u32 - cd_offset;
    // end of central directory
    z.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    z.extend_from_slice(&0u16.to_le_bytes());
    z.extend_from_slice(&0u16.to_le_bytes());
    z.extend_from_slice(&1u16.to_le_bytes());
    z.extend_from_slice(&1u16.to_le_bytes());
    z.extend_from_slice(&cd_size.to_le_bytes());
    z.extend_from_slice(&cd_offset.to_le_bytes());
    z.extend_from_slice(&0u16.to_le_bytes());
    Ok(z)
}

/// The current local time in MS-DOS format.
fn dos_now() -> (u16, u16) {
    let f = TimeZone::local().fields(crate::util::Abstime::now().get_millis());
    if f.year < 1980 {
        return (0, (1 << 5) | 1);
    }
    let time = ((f.hour as u16) << 11) | ((f.minute as u16) << 5) | (f.second as u16 / 2);
    let date = (((f.year - 1980) as u16 & 0x7f) << 9) | ((f.month as u16) << 5) | f.day as u16;
    (time, date)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(f: impl FnOnce(&mut XWriter<'_>)) -> String {
        let mut bytes = Vec::new();
        {
            let mut out = XWriter::new(&mut bytes);
            f(&mut out);
            out.close().unwrap();
        }
        String::from_utf8(bytes).unwrap()
    }

    #[test]
    fn values() {
        let s = render(|o| {
            o.w("s").w(String::from("S")).w(&String::from("r")).w('c').w(true).w(-5).w(1i64 << 40).w(1.0f32).w(1.0e10f64).w(0.1f32);
        });
        assert_eq!(s, "sSrctrue-510995116277761.01.0E100.1");
        assert_eq!(render(|o| { o.w(crate::util::Version::parse("1.2").unwrap()); }), "1.2");
    }

    #[test]
    fn layout_helpers() {
        assert_eq!(render(|o| { o.prolog(); }), "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
        assert_eq!(render(|o| { o.indent(3).w("x").nl().indent(0).indent(-2).w("y"); }), "   x\ny");
        assert_eq!(render(|o| { o.indent(120); }).len(), 120);
        assert_eq!(
            render(|o| { o.attr("a", "x<y").w(' ').attr("b", 5).w(' ').attr("c", 2.5f32).w(' ').attr("d", false).w(' ').attr("e", "a\nb"); }),
            "a=\"x&lt;y\" b=\"5\" c=\"2.5\" d=\"false\" e=\"a&#xa;b\""
        );
    }

    #[test]
    fn escaping() {
        assert_eq!(XWriter::safe_string("<a href='x'>&\"</a>", true), "&lt;a href=&#x27;x&#x27;&gt;&amp;&#x22;&lt;/a&gt;");
        assert_eq!(XWriter::safe_string("a\n\r\tb", true), "a&#xa;&#xd;&#x9;b");
        assert_eq!(XWriter::safe_string("a\n\r\tb", false), "a\n\r\tb");
        assert_eq!(XWriter::safe_string("\u{0}\u{1f} ~\u{7f}", false), "&#x0;&#x1f; ~&#x7f;");
        assert_eq!(XWriter::safe_string("\u{e9}\u{20ac}", true), "&#xe9;&#x20ac;");
        // outside the BMP: one escape per UTF-16 code unit, as Java does
        assert_eq!(XWriter::safe_string("\u{1F600}", true), "&#xd83d;&#xde00;");
        assert_eq!(render(|o| { o.safe("a<b", true).safe_char('"' as u16, true).safe_char('\n' as u16, false); }), "a&lt;b&#x22;\n");
        // raw writes are UTF-8
        assert_eq!(render(|o| { o.w("\u{e9}").w('\u{20ac}'); }).as_bytes(), "\u{e9}\u{20ac}".as_bytes());
    }

    #[test]
    fn zipped() {
        let mut bytes = Vec::new();
        {
            let mut out = XWriter::new(&mut bytes);
            assert!(!out.is_zipped());
            out.set_zipped(true).unwrap();
            assert!(out.is_zipped());
            out.prolog().w("<a/>").nl();
            assert_eq!(out.set_zipped(false).unwrap_err().msg, "Cannot setZipped after data has been written");
            out.close().unwrap();
            out.close().unwrap();
        }
        assert_eq!(&bytes[..4], &[0x50, 0x4b, 0x03, 0x04]);
        assert_eq!(&bytes[30..38], b"file.xml");
        // read back by XParser (which sniffs the zip signature)
        let mut p = super::super::XParser::from_bytes("z", bytes);
        assert!(p.is_zipped().unwrap());
        assert_eq!(p.parse().unwrap().name(), "a");
    }

    struct Failing;
    impl Write for Failing {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::Error::new(std::io::ErrorKind::Other, "disk full"))
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn errors_are_sticky() {
        let mut out = XWriter::new(Failing);
        out.w("a").w("b");
        let e = out.flush().unwrap_err();
        assert_eq!(e.msg, "java.io.IOException: disk full");
        assert_eq!(e.class, "sedona.xml.XException");
        assert!(out.close().is_err());
    }

    #[test]
    fn file() {
        let path = std::env::temp_dir().join(format!("sedona-xwriter-test-{}.xml", std::process::id()));
        let mut out = XWriter::to_file(&path).unwrap();
        out.prolog().w("<x/>").nl();
        out.close().unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<x/>\n");
        std::fs::remove_file(&path).unwrap();
        assert_eq!(
            XWriter::to_file(Path::new("/nonexistent-dir-sedona/x.xml")).map(|_| ()).map_err(|e| format!("{}: {}", e.class, e.msg)),
            Err("java.io.FileNotFoundException: /nonexistent-dir-sedona/x.xml (No such file or directory)".to_string())
        );
    }
}
