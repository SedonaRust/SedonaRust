//! Port of `sedona.xml.XInputStreamReader`.

use super::XException;
use crate::util::zip::EntryReader;
use std::io::Read;

/// XInputStreamReader is used to read a XML byte stream into a stream of unicode
/// characters (UTF-16 code units, as Java chars).  Mapping the byte stream into a charset
/// encoding is implemented according XML 1.0 Appendix F - Autodetection of Character
/// Encodings.  XInputStreamReader also automatically handles reading a PKZIP zipped XML.
/// Character encodings supported:
///
/// * UTF-16 big-endian with 0xFEFF byte order mark;
/// * UTF-16 little-endian with 0xFFFE byte order mark;
/// * UTF-8 with 0xEFBBBF byte order mark;
/// * PKZIP containing any other format with 0x504b0304 byte order mark (assumes text is
///   first zip entry)
/// * Anything else assumes UTF-8;
///
/// The whole input is held in memory; a zipped document is inflated as it is read (like
/// the original's `ZipInputStream`, whose CRC and size checks fail the read that reaches
/// the end of the entry).
#[derive(Debug)]
pub struct XInputStreamReader {
    data: Vec<u8>,
    pos: usize,
    /// the zip entry being read, when the stream was zipped
    entry: Option<EntryReader>,
    /// inflated bytes of the entry not yet consumed (`window[wpos..]`)
    window: Vec<u8>,
    wpos: usize,
    /// have we run auto_detect() yet
    auto_detected: bool,
    /// was stream a zip file
    zipped: bool,
    encoding: usize,
}

const UTF_8: usize = 0;
const UTF_16_BE: usize = 1;
const UTF_16_LE: usize = 2;
const ENCODINGS: [&str; 3] = ["UTF-8", "UTF-16BE", "UTF-16LE"];

fn utf_data_format() -> XException {
    XException::of_class("java.io.UTFDataFormatException", "")
}

impl XInputStreamReader {
    /// Construct a reader for the specified bytes.
    pub fn new(data: Vec<u8>) -> XInputStreamReader {
        XInputStreamReader { data, pos: 0, entry: None, window: Vec::new(), wpos: 0, auto_detected: false, zipped: false, encoding: UTF_8 }
    }

    /// Construct a reader for the specified stream, which is read to its end.
    pub fn from_reader(mut input: impl Read) -> Result<XInputStreamReader, XException> {
        let mut data = Vec::new();
        input.read_to_end(&mut data)?;
        Ok(XInputStreamReader::new(data))
    }

    /// Get the character encoding being used: `UTF-8`, `UTF-16BE` or `UTF-16LE`.
    pub fn get_encoding(&mut self) -> Result<&'static str, XException> {
        if !self.auto_detected {
            self.auto_detect()?;
        }
        Ok(ENCODINGS[self.encoding])
    }

    /// Return if the stream was zipped.
    pub fn is_zipped(&mut self) -> Result<bool, XException> {
        if !self.auto_detected {
            self.auto_detect()?;
        }
        Ok(self.zipped)
    }

    /// Make at least `n` bytes of the inflated entry available in the window, unless the
    /// entry ends first.
    fn fill(&mut self, n: usize) -> Result<(), XException> {
        let entry = match self.entry.as_mut() {
            Some(e) => e,
            None => return Ok(()),
        };
        if self.wpos > 0 {
            self.window.drain(..self.wpos);
            self.wpos = 0;
        }
        let mut chunk = [0u8; 8192];
        while self.window.len() < n {
            let got = entry.read(&self.data, &mut chunk)?;
            if got == 0 {
                break;
            }
            self.window.extend_from_slice(&chunk[..got]);
        }
        Ok(())
    }

    /// The byte `i` positions ahead without consuming anything, or -1 past the end.
    fn peek(&mut self, i: usize) -> Result<i32, XException> {
        if self.entry.is_none() {
            return Ok(self.data.get(self.pos + i).map_or(-1, |&b| b as i32));
        }
        if self.window.len() - self.wpos <= i {
            self.fill(i + 1)?;
        }
        Ok(self.window.get(self.wpos + i).map_or(-1, |&b| b as i32))
    }

    /// Next raw byte, or -1 at the end.
    fn byte(&mut self) -> Result<i32, XException> {
        let b = self.peek(0)?;
        if b >= 0 {
            if self.entry.is_none() {
                self.pos += 1;
            } else {
                self.wpos += 1;
            }
        }
        Ok(b)
    }

    /// Read one character (a UTF-16 code unit), or -1 at the end of the input.
    pub fn read(&mut self) -> Result<i32, XException> {
        if !self.auto_detected {
            self.auto_detect()?;
        }
        match self.encoding {
            UTF_8 => {
                let c = self.byte()?;
                if c < 0 {
                    return Ok(-1);
                }
                if (c & 0x80) == 0 {
                    return Ok(c);
                }
                self.read_utf8(c)
            }
            UTF_16_BE => self.read_utf16be(),
            _ => self.read_utf16le(),
        }
    }

    ////////////////////////////////////////////////////////////////
    // Auto-detect
    ////////////////////////////////////////////////////////////////

    /// Auto-detect the character encoding.
    fn auto_detect(&mut self) -> Result<(), XException> {
        loop {
            // look at the first four bytes
            let sig = [self.peek(0)?, self.peek(1)?, self.peek(2)?, self.peek(3)?];

            // if first four bytes are 0x504b0304, then this is a PKZIP file and we assume
            // that the first entry is the XML document to be parsed; switch to the first
            // entry and then auto-detect the text stream again
            if sig == [0x50, 0x4b, 0x03, 0x04] {
                if self.entry.is_some() {
                    // a zip inside the zip: take the rest of the outer entry as the stream
                    // to unzip (the original stacks another ZipInputStream on it)
                    self.fill(usize::MAX)?;
                    self.data = self.window.split_off(self.wpos);
                    self.window.clear();
                    self.wpos = 0;
                    self.entry = None;
                }
                self.data.drain(..self.pos);
                self.pos = 0;
                // getNextEntry() is null without a complete local header: an empty stream
                self.entry = Some(match EntryReader::open(&self.data, 0)? {
                    Some(e) => e,
                    None => EntryReader::empty(),
                });
                self.zipped = true;
                continue;
            }

            // check the bytes to look for BOM (byte order mark); we only support UTF-16
            // with a BOM and UTF-8 with and without BOM
            if sig[0] == 0xFE && sig[1] == 0xFF {
                self.byte()?;
                self.byte()?;
                self.encoding = UTF_16_BE;
            } else if sig[0] == 0xFF && sig[1] == 0xFE {
                self.byte()?;
                self.byte()?;
                self.encoding = UTF_16_LE;
            } else if sig[0] == 0xEF && sig[1] == 0xBB && sig[2] == 0xBF {
                self.byte()?;
                self.byte()?;
                self.byte()?;
                self.encoding = UTF_8;
            } else {
                // always fallback to utf-8
                self.encoding = UTF_8;
            }
            self.auto_detected = true;
            return Ok(());
        }
    }

    ////////////////////////////////////////////////////////////////
    // UTF
    ////////////////////////////////////////////////////////////////

    fn read_utf8(&mut self, c0: i32) -> Result<i32, XException> {
        // at this point 0xxx xxxx (ASCII) is already handled
        match c0 >> 4 {
            12 | 13 => {
                // 110x xxxx   10xx xxxx
                let c1 = self.byte()?;
                if (c1 & 0xC0) != 0x80 {
                    return Err(utf_data_format());
                }
                Ok(((c0 & 0x1F) << 6) | (c1 & 0x3F))
            }
            14 => {
                // 1110 xxxx  10xx xxxx  10xx xxxx
                let c1 = self.byte()?;
                let c2 = self.byte()?;
                if ((c1 & 0xC0) != 0x80) || ((c2 & 0xC0) != 0x80) {
                    return Err(utf_data_format());
                }
                Ok(((c0 & 0x0F) << 12) | ((c1 & 0x3F) << 6) | (c2 & 0x3F))
            }
            // 1111 0xxx (four byte sequences) are valid UTF-8, but the original does not
            // accept them; neither does it accept a stray continuation byte
            _ => Err(utf_data_format()),
        }
    }

    fn read_utf16be(&mut self) -> Result<i32, XException> {
        let c0 = self.byte()?;
        let c1 = self.byte()?;
        if c0 < 0 {
            return Ok(-1);
        }
        Ok(((c0 & 0xFF) << 8) | (c1 & 0xFF))
    }

    fn read_utf16le(&mut self) -> Result<i32, XException> {
        let c0 = self.byte()?;
        let c1 = self.byte()?;
        if c0 < 0 {
            return Ok(-1);
        }
        Ok(((c1 & 0xFF) << 8) | (c0 & 0xFF))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_all(bytes: &[u8]) -> Result<Vec<i32>, XException> {
        let mut r = XInputStreamReader::new(bytes.to_vec());
        let mut out = Vec::new();
        loop {
            let c = r.read()?;
            if c < 0 {
                return Ok(out);
            }
            out.push(c);
        }
    }

    #[test]
    fn encodings() {
        assert_eq!(read_all(b"ab").unwrap(), vec![0x61, 0x62]);
        assert_eq!(read_all("a\u{e9}\u{20ac}".as_bytes()).unwrap(), vec![0x61, 0xe9, 0x20ac]);
        assert_eq!(read_all(&[0xEF, 0xBB, 0xBF, b'a']).unwrap(), vec![0x61]);
        assert_eq!(read_all(&[0xFE, 0xFF, 0x00, b'a', 0x20, 0xac]).unwrap(), vec![0x61, 0x20ac]);
        assert_eq!(read_all(&[0xFF, 0xFE, b'a', 0x00, 0xac, 0x20]).unwrap(), vec![0x61, 0x20ac]);
        // odd trailing byte in UTF-16: the missing half reads as 0xFF
        assert_eq!(read_all(&[0xFE, 0xFF, 0x00]).unwrap(), vec![0x00ff]);
        assert_eq!(read_all(b"").unwrap(), Vec::<i32>::new());
        let mut r = XInputStreamReader::new(vec![0xFF, 0xFE]);
        assert_eq!(r.get_encoding().unwrap(), "UTF-16LE");
        assert!(!r.is_zipped().unwrap());
        assert_eq!(XInputStreamReader::from_reader(&b"x"[..]).unwrap().get_encoding().unwrap(), "UTF-8");
    }

    #[test]
    fn bad_utf8() {
        for bad in [&[0xC3][..], &[0xC3, 0x41], &[0xE2, 0x82], &[0xE2, 0x41, 0x41], &[0x80], &[0xF0, 0x9F, 0x98, 0x80]] {
            let e = read_all(bad).unwrap_err();
            assert_eq!(e.to_java_string(), "java.io.UTFDataFormatException");
        }
    }

    #[test]
    fn deflated_zip_entry_is_inflated_lazily() {
        let mut out = crate::util::zip::ZipOutputStream::new();
        let doc = format!("<a>{}</a>", "x".repeat(100_000));
        out.put_entry("doc.xml", doc.as_bytes()).unwrap();
        let zip = out.finish();
        let mut r = XInputStreamReader::new(zip.clone());
        assert!(r.is_zipped().unwrap());
        assert_eq!(r.read().unwrap(), '<' as i32);
        // only a window of the entry is inflated so far
        assert!(r.window.len() < 20_000, "{}", r.window.len());
        assert_eq!(read_all(&zip).unwrap().len(), doc.len());
        // a bad CRC in the data descriptor surfaces only at the end of the entry
        let mut bad = zip.clone();
        let ext = bad.windows(4).position(|w| w == [0x50, 0x4b, 0x07, 0x08]).unwrap();
        bad[ext + 4] ^= 1;
        let mut r = XInputStreamReader::new(bad.clone());
        for _ in 0..doc.len() {
            r.read().unwrap();
        }
        assert!(r.read().unwrap_err().to_java_string().starts_with("java.util.zip.ZipException: invalid entry CRC (expected 0x"));
        // truncated deflate data
        assert_eq!(
            read_all(&zip[..60]).unwrap_err().to_java_string(),
            "java.io.EOFException: Unexpected end of ZLIB input stream"
        );
    }

    #[test]
    fn stored_zip_entry() {
        // a minimal local file header with a STORED entry
        let content = b"<a/>";
        let mut z = vec![0x50, 0x4b, 0x03, 0x04, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        z.extend_from_slice(&crate::util::crc32::crc32(content).to_le_bytes());
        z.extend_from_slice(&(content.len() as u32).to_le_bytes());
        z.extend_from_slice(&(content.len() as u32).to_le_bytes());
        z.extend_from_slice(&1u16.to_le_bytes());
        z.extend_from_slice(&0u16.to_le_bytes());
        z.push(b'f');
        z.extend_from_slice(content);
        let mut r = XInputStreamReader::new(z.clone());
        assert!(r.is_zipped().unwrap());
        assert_eq!(r.read().unwrap(), '<' as i32);
        // the CRC is verified by the read that reaches the end of the entry (here already
        // the encoding detection, which looks at four bytes), as ZipInputStream does
        let mut bad = z.clone();
        bad[14] ^= 1;
        assert_eq!(
            XInputStreamReader::new(bad).read().unwrap_err().to_java_string(),
            format!("java.util.zip.ZipException: invalid entry CRC (expected 0x{:x} but got 0x{:x})", crate::util::crc32::crc32(content) ^ 1, crate::util::crc32::crc32(content))
        );
        // a truncated local header: getNextEntry() is null and the document is empty
        assert_eq!(read_all(&z[..20]).unwrap(), Vec::<i32>::new());
        z[8] = 99;
        assert_eq!(read_all(&z).unwrap_err().to_java_string(), "java.util.zip.ZipException: invalid compression method");
    }
}
