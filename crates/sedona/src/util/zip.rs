//! The subset of `java.util.zip` the port needs: reading a zip through its central
//! directory (`ZipFile`), reading one sequentially through its local headers
//! (`ZipInputStream`) and writing one (`ZipOutputStream`).
//!
//! Kit files (`.kit`), platform archives (`.par`) and zipped manifests are plain PKZIP
//! files.  Deflate comes from the `flate2` crate; the container is handled here.  Zip64,
//! encryption and multi-disk archives are not supported (the original tools never produce
//! them).
//!
//! Errors are [`Exception`]s of class `java.util.zip.ZipException` (or the I/O exception
//! of the underlying file); the messages for damaged archives are not the JDK's, except
//! for the common cases (`zip file is empty`, `zip END header not found`).

use super::crc32::{crc32, Crc32};
use super::{Exception, Result};
use std::io::{Read, Write};
use std::path::Path;

const LOCSIG: u32 = 0x0403_4b50;
const EXTSIG: u32 = 0x0807_4b50;
const CENSIG: u32 = 0x0201_4b50;
const ENDSIG: u32 = 0x0605_4b50;

/// `new ZipException(msg)`
fn zip_err(msg: &str) -> Exception {
    Exception::new("java.util.zip.ZipException", msg)
}

fn u16_at(b: &[u8], i: usize) -> Result<usize> {
    b.get(i..i + 2).map(|s| u16::from_le_bytes([s[0], s[1]]) as usize).ok_or_else(|| zip_err("truncated zip"))
}

fn u32_at(b: &[u8], i: usize) -> Result<u32> {
    b.get(i..i + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]])).ok_or_else(|| zip_err("truncated zip"))
}

/// One entry of a zip file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZipEntry {
    pub name: String,
    /// 0 = stored, 8 = deflated.
    pub method: u16,
    pub flags: u16,
    pub crc: u32,
    pub compressed_size: u32,
    pub size: u32,
    /// Offset of the entry's local header.
    offset: usize,
}

impl ZipEntry {
    /// `ZipEntry.isDirectory()`: the name ends with a slash.
    pub fn is_directory(&self) -> bool {
        self.name.ends_with('/')
    }
}

fn inflate(data: &[u8]) -> Result<(Vec<u8>, usize)> {
    let mut dec = flate2::read::DeflateDecoder::new(data);
    let mut out = Vec::new();
    dec.read_to_end(&mut out).map_err(|e| zip_err(&e.to_string()))?;
    Ok((out, dec.total_in() as usize))
}

/// A name or comment of a central directory entry: `ZipFile` rejects one that is not
/// valid UTF-8 when the file is opened.
fn cen_text_at(b: &[u8], start: usize, len: usize) -> Result<String> {
    let raw = b.get(start..start + len).ok_or_else(|| zip_err("truncated zip"))?;
    match std::str::from_utf8(raw) {
        Ok(s) => Ok(s.to_string()),
        Err(_) => Err(zip_err("invalid CEN header (bad entry name or comment)")),
    }
}

/// Where the JDK's strict UTF-8 decoding (`String.decodeUTF8_UTF16` without replacement,
/// as `ZipCoder.toString` uses it) gives up on `b`: the `(offset, length)` it reports as
/// `malformed input off : <offset>, length : <length>`, or `None` for valid UTF-8.
fn java_utf8_malformed(b: &[u8]) -> Option<(usize, usize)> {
    let cont = |x: u8| (x & 0xc0) == 0x80;
    let sl = b.len();
    let mut sp = 0;
    while sp < sl {
        let b1 = b[sp];
        sp += 1;
        if b1 < 0x80 {
            continue;
        }
        if (0xc2..=0xdf).contains(&b1) {
            if sp < sl {
                let b2 = b[sp];
                sp += 1;
                if !cont(b2) {
                    return Some((sp - 1, 1));
                }
                continue;
            }
            return Some((sp, 1));
        } else if (0xe0..=0xef).contains(&b1) {
            if sp + 1 < sl {
                let (b2, b3) = (b[sp], b[sp + 1]);
                sp += 2;
                let malformed = (b1 == 0xe0 && (b2 & 0xe0) == 0x80) || !cont(b2) || !cont(b3);
                let c = ((b1 as u32 & 0x0f) << 12) | ((b2 as u32 & 0x3f) << 6) | (b3 as u32 & 0x3f);
                if malformed || (0xd800..=0xdfff).contains(&c) {
                    return Some((sp - 3, 3));
                }
                continue;
            }
            if sp < sl && ((b1 == 0xe0 && (b[sp] & 0xe0) == 0x80) || !cont(b[sp])) {
                return Some((sp - 1, 2));
            }
            return Some((sp, 1));
        } else if (0xf0..=0xf7).contains(&b1) {
            if sp + 2 < sl {
                let (b2, b3, b4) = (b[sp], b[sp + 1], b[sp + 2]);
                sp += 3;
                let uc = ((b1 as u32 & 0x07) << 18) | ((b2 as u32 & 0x3f) << 12) | ((b3 as u32 & 0x3f) << 6) | (b4 as u32 & 0x3f);
                if !cont(b2) || !cont(b3) || !cont(b4) || !(0x10000..=0x10ffff).contains(&uc) {
                    return Some((sp - 4, 4));
                }
                continue;
            }
            return Some((sp - 1, 1));
        } else {
            return Some((sp - 1, 1));
        }
    }
    None
}

/// The name in a local header: `ZipInputStream` decodes it strictly and fails with
/// `IllegalArgumentException` for malformed UTF-8.
fn loc_name(raw: &[u8]) -> Result<String> {
    match java_utf8_malformed(raw) {
        None => Ok(String::from_utf8_lossy(raw).into_owned()),
        Some((off, len)) => Err(Exception::illegal_argument(format!("malformed input off : {}, length : {}", off, len))),
    }
}

////////////////////////////////////////////////////////////////
// ZipFile
////////////////////////////////////////////////////////////////

/// `java.util.zip.ZipFile`: random access to the entries listed in the central directory.
/// The whole file is held in memory.
#[derive(Debug, Clone)]
pub struct ZipFile {
    name: String,
    data: Vec<u8>,
    entries: Vec<ZipEntry>,
}

impl ZipFile {
    /// `new ZipFile(file)`
    pub fn open(file: &Path) -> Result<ZipFile> {
        let data = std::fs::read(file)?;
        if data.is_empty() {
            return Err(zip_err("zip file is empty"));
        }
        ZipFile::from_bytes(&file.to_string_lossy(), data)
    }

    /// A zip held in memory; `name` is what `getName()` returns.
    pub fn from_bytes(name: &str, data: Vec<u8>) -> Result<ZipFile> {
        // find the end of central directory record, scanning back over a possible comment
        if data.len() < 22 {
            return Err(zip_err("zip END header not found"));
        }
        let mut end = data.len() - 22;
        loop {
            if u32_at(&data, end)? == ENDSIG {
                break;
            }
            if end == 0 || data.len() - end > 22 + 0xffff {
                return Err(zip_err("zip END header not found"));
            }
            end -= 1;
        }
        let count = u16_at(&data, end + 10)?;
        let mut p = u32_at(&data, end + 16)? as usize;
        let mut entries = Vec::with_capacity(count);
        for _ in 0..count {
            if u32_at(&data, p)? != CENSIG {
                return Err(zip_err("invalid CEN header (bad signature)"));
            }
            let name_len = u16_at(&data, p + 28)?;
            let extra_len = u16_at(&data, p + 30)?;
            let comment_len = u16_at(&data, p + 32)?;
            cen_text_at(&data, p + 46 + name_len + extra_len, comment_len)?;
            entries.push(ZipEntry {
                name: cen_text_at(&data, p + 46, name_len)?,
                method: u16_at(&data, p + 10)? as u16,
                flags: u16_at(&data, p + 8)? as u16,
                crc: u32_at(&data, p + 16)?,
                compressed_size: u32_at(&data, p + 20)?,
                size: u32_at(&data, p + 24)?,
                offset: u32_at(&data, p + 42)? as usize,
            });
            p += 46 + name_len + extra_len + comment_len;
        }
        Ok(ZipFile { name: name.to_string(), data, entries })
    }

    /// `getName()`: the path the file was opened with.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// `entries()`: in central directory order.
    pub fn entries(&self) -> &[ZipEntry] {
        &self.entries
    }

    /// `getEntry(name)`: the entry with that name, or the directory entry `name/`.
    pub fn get_entry(&self, name: &str) -> Option<&ZipEntry> {
        self.entries.iter().find(|e| e.name == name).or_else(|| {
            let dir = format!("{}/", name);
            self.entries.iter().find(|e| e.name == dir)
        })
    }

    /// `getInputStream(entry)` read to the end: the uncompressed content.  Like the JDK's
    /// `ZipFile` (and unlike `ZipInputStream`) the CRC and sizes are not verified.
    pub fn read(&self, entry: &ZipEntry) -> Result<Vec<u8>> {
        let p = entry.offset;
        if u32_at(&self.data, p)? != LOCSIG {
            return Err(zip_err("invalid LOC header (bad signature)"));
        }
        let start = p + 30 + u16_at(&self.data, p + 26)? + u16_at(&self.data, p + 28)?;
        let raw = self.data.get(start..start + entry.compressed_size as usize).ok_or_else(|| zip_err("truncated zip"))?;
        match entry.method {
            0 => Ok(raw.to_vec()),
            8 => Ok(inflate(raw)?.0),
            _ => Err(zip_err("invalid compression method")),
        }
    }

    /// Convenience: the content of the entry with the given name, `None` if there is none.
    pub fn read_entry(&self, name: &str) -> Result<Option<Vec<u8>>> {
        match self.get_entry(name) {
            Some(e) => self.read(e).map(Some),
            None => Ok(None),
        }
    }
}

////////////////////////////////////////////////////////////////
// ZipInputStream
////////////////////////////////////////////////////////////////

/// `java.util.zip.ZipInputStream`: walks the local file headers from the start of the data
/// and stops at the first thing that is not one (normally the central directory).
#[derive(Debug, Clone)]
pub struct ZipInputStream<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> ZipInputStream<'a> {
    pub fn new(data: &'a [u8]) -> ZipInputStream<'a> {
        ZipInputStream { data, pos: 0 }
    }

    /// `getNextEntry()` followed by reading the entry to its end: the entry and its
    /// uncompressed content, or `None` when there are no more entries.  The CRC and sizes
    /// are verified the way `ZipInputStream` does (`invalid entry CRC ...`).
    pub fn next_entry(&mut self) -> Result<Option<(ZipEntry, Vec<u8>)>> {
        let mut r = match EntryReader::open(self.data, self.pos)? {
            Some(r) => r,
            None => return Ok(None),
        };
        let mut content = Vec::new();
        let mut buf = [0u8; 4096];
        loop {
            let n = r.read(self.data, &mut buf)?;
            if n == 0 {
                break;
            }
            content.extend_from_slice(&buf[..n]);
        }
        self.pos = r.pos;
        Ok(Some((r.entry, content)))
    }
}

/// The content of one entry of a `ZipInputStream`, read incrementally from the stream held
/// by the caller (`data`) with the JDK's checks: the CRC and sizes are verified when the
/// end of the entry is reached.
pub(crate) struct EntryReader {
    /// next unread byte of the stream
    pos: usize,
    /// the entry; crc and sizes are updated from the data descriptor at its end
    entry: ZipEntry,
    inflater: Option<Box<flate2::Decompress>>,
    finished: bool,
    /// stored entries: bytes left
    remaining: u64,
    crc: Crc32,
    written: u64,
    eof: bool,
}

impl std::fmt::Debug for EntryReader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EntryReader").field("pos", &self.pos).field("entry", &self.entry).field("eof", &self.eof).finish()
    }
}

impl EntryReader {
    /// `ZipInputStream.getNextEntry()` (`readLOC`) at `p`: `None` when there is no complete
    /// local header there.
    pub(crate) fn open(b: &[u8], p: usize) -> Result<Option<EntryReader>> {
        if b.len() < p.saturating_add(30) || u32_at(b, p)? != LOCSIG {
            return Ok(None);
        }
        let flags = u16_at(b, p + 6)? as u16;
        let method = u16_at(b, p + 8)? as u16;
        let name_len = u16_at(b, p + 26)?;
        let extra_len = u16_at(b, p + 28)?;
        let raw_name = b.get(p + 30..p + 30 + name_len).ok_or_else(Exception::eof)?;
        let name = loc_name(raw_name)?;
        if flags & 1 != 0 {
            return Err(zip_err("encrypted ZIP entry not supported"));
        }
        let mut entry = ZipEntry { name, method, flags, crc: 0, compressed_size: 0, size: 0, offset: p };
        if flags & 8 != 0 {
            if method != 8 {
                return Err(zip_err("only DEFLATED entries can have EXT descriptor"));
            }
        } else {
            entry.crc = u32_at(b, p + 14)?;
            entry.compressed_size = u32_at(b, p + 18)?;
            entry.size = u32_at(b, p + 22)?;
        }
        let start = p + 30 + name_len + extra_len;
        if b.len() < start {
            return Err(Exception::eof());
        }
        let inflater = if method == 8 { Some(Box::new(flate2::Decompress::new(false))) } else { None };
        let remaining = entry.size as u64;
        Ok(Some(EntryReader { pos: start, entry, inflater, finished: false, remaining, crc: Crc32::new(), written: 0, eof: false }))
    }

    /// A reader with nothing to read: what `ZipInputStream` reads after `getNextEntry()`
    /// returned null.
    pub(crate) fn empty() -> EntryReader {
        let entry = ZipEntry { name: String::new(), method: 0, flags: 0, crc: 0, compressed_size: 0, size: 0, offset: 0 };
        EntryReader { pos: 0, entry, inflater: None, finished: false, remaining: 0, crc: Crc32::new(), written: 0, eof: true }
    }

    /// `ZipInputStream.read(b, 0, out.len())`: the number of bytes read, 0 at the end of
    /// the entry.
    pub(crate) fn read(&mut self, b: &[u8], out: &mut [u8]) -> Result<usize> {
        if self.eof || out.is_empty() {
            return Ok(0);
        }
        match self.entry.method {
            8 => self.read_deflated(b, out),
            0 => {
                if self.remaining == 0 {
                    self.eof = true;
                    return Ok(0);
                }
                let avail = b.len().saturating_sub(self.pos);
                if avail == 0 {
                    return Err(zip_err("unexpected EOF"));
                }
                let n = (out.len() as u64).min(self.remaining).min(avail as u64) as usize;
                out[..n].copy_from_slice(&b[self.pos..self.pos + n]);
                self.crc.update(&out[..n]);
                self.pos += n;
                self.remaining -= n as u64;
                if self.remaining == 0 && self.crc.value() != self.entry.crc {
                    return Err(zip_err(&format!("invalid entry CRC (expected 0x{:x} but got 0x{:x})", self.entry.crc, self.crc.value())));
                }
                Ok(n)
            }
            _ => Err(zip_err("invalid compression method")),
        }
    }

    fn read_deflated(&mut self, b: &[u8], out: &mut [u8]) -> Result<usize> {
        let inf = match self.inflater.as_mut() {
            Some(inf) => inf,
            None => return Err(zip_err("invalid compression method")),
        };
        loop {
            if self.finished {
                self.read_end(b)?;
                self.eof = true;
                return Ok(0);
            }
            // InflaterInputStream.fill() hands the inflater up to 512 bytes at a time
            let input = b.get(self.pos..).unwrap_or(&[]);
            let chunk = &input[..input.len().min(512)];
            let (in_before, out_before) = (inf.total_in(), inf.total_out());
            let status = inf
                .decompress(chunk, out, flate2::FlushDecompress::None)
                .map_err(|e| zip_err(e.message().unwrap_or("invalid deflate data")))?;
            let used = (inf.total_in() - in_before) as usize;
            let n = (inf.total_out() - out_before) as usize;
            self.pos += used;
            if status == flate2::Status::StreamEnd {
                self.finished = true;
            }
            if n > 0 {
                self.crc.update(&out[..n]);
                self.written += n as u64;
                return Ok(n);
            }
            if !self.finished && used == 0 {
                // the inflater needs more input than there is
                return Err(Exception::new("java.io.EOFException", "Unexpected end of ZLIB input stream"));
            }
        }
    }

    /// `ZipInputStream.readEnd`: read the data descriptor, if any, and verify the entry.
    fn read_end(&mut self, b: &[u8]) -> Result<()> {
        let eof = |_| Exception::eof();
        if self.entry.flags & 8 != 0 {
            let sig = u32_at(b, self.pos).map_err(eof)?;
            if sig != EXTSIG {
                self.entry.crc = sig;
                self.entry.compressed_size = u32_at(b, self.pos + 4).map_err(eof)?;
                self.entry.size = u32_at(b, self.pos + 8).map_err(eof)?;
                self.pos += 12;
            } else {
                self.entry.crc = u32_at(b, self.pos + 4).map_err(eof)?;
                self.entry.compressed_size = u32_at(b, self.pos + 8).map_err(eof)?;
                self.entry.size = u32_at(b, self.pos + 12).map_err(eof)?;
                self.pos += 16;
            }
        }
        let read = self.inflater.as_ref().map_or(0, |i| i.total_in());
        if self.entry.size as u64 != self.written {
            return Err(zip_err(&format!("invalid entry size (expected {} but got {} bytes)", self.entry.size, self.written)));
        }
        if self.entry.compressed_size as u64 != read {
            return Err(zip_err(&format!("invalid entry compressed size (expected {} but got {} bytes)", self.entry.compressed_size, read)));
        }
        if self.entry.crc != self.crc.value() {
            return Err(zip_err(&format!("invalid entry CRC (expected 0x{:x} but got 0x{:x})", self.entry.crc, self.crc.value())));
        }
        Ok(())
    }
}

////////////////////////////////////////////////////////////////
// ZipOutputStream
////////////////////////////////////////////////////////////////

struct Written {
    name: String,
    crc: u32,
    compressed_size: u32,
    size: u32,
    offset: u32,
}

/// `java.util.zip.ZipOutputStream` with its defaults: every entry deflated, written with
/// a data descriptor (general purpose flags 0x0808, version 20), the way the JDK lays out
/// a streamed entry.  The deflate bytes themselves depend on the compressor and are not
/// the JDK's, and the entry time is the current local time.
pub struct ZipOutputStream {
    z: Vec<u8>,
    written: Vec<Written>,
    dos_time: u16,
    dos_date: u16,
}

impl Default for ZipOutputStream {
    fn default() -> Self {
        ZipOutputStream::new()
    }
}

impl ZipOutputStream {
    pub fn new() -> ZipOutputStream {
        let (dos_time, dos_date) = dos_now();
        ZipOutputStream { z: Vec::new(), written: Vec::new(), dos_time, dos_date }
    }

    /// `putNextEntry(new ZipEntry(name))`, write `data`, `closeEntry()`.
    pub fn put_entry(&mut self, name: &str, data: &[u8]) -> Result<()> {
        let mut enc = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
        enc.write_all(data)?;
        let deflated = enc.finish()?;
        let w = Written {
            name: name.to_string(),
            crc: crc32(data),
            compressed_size: deflated.len() as u32,
            size: data.len() as u32,
            offset: self.z.len() as u32,
        };
        let z = &mut self.z;
        z.extend_from_slice(&LOCSIG.to_le_bytes());
        z.extend_from_slice(&20u16.to_le_bytes());
        z.extend_from_slice(&0x0808u16.to_le_bytes());
        z.extend_from_slice(&8u16.to_le_bytes());
        z.extend_from_slice(&self.dos_time.to_le_bytes());
        z.extend_from_slice(&self.dos_date.to_le_bytes());
        z.extend_from_slice(&[0u8; 12]); // crc and sizes follow in the data descriptor
        z.extend_from_slice(&(name.len() as u16).to_le_bytes());
        z.extend_from_slice(&0u16.to_le_bytes());
        z.extend_from_slice(name.as_bytes());
        z.extend_from_slice(&deflated);
        z.extend_from_slice(&EXTSIG.to_le_bytes());
        z.extend_from_slice(&w.crc.to_le_bytes());
        z.extend_from_slice(&w.compressed_size.to_le_bytes());
        z.extend_from_slice(&w.size.to_le_bytes());
        self.written.push(w);
        Ok(())
    }

    /// `close()`: appends the central directory and returns the finished zip.
    pub fn finish(mut self) -> Vec<u8> {
        let z = &mut self.z;
        let cd_offset = z.len() as u32;
        for w in &self.written {
            z.extend_from_slice(&CENSIG.to_le_bytes());
            z.extend_from_slice(&20u16.to_le_bytes());
            z.extend_from_slice(&20u16.to_le_bytes());
            z.extend_from_slice(&0x0808u16.to_le_bytes());
            z.extend_from_slice(&8u16.to_le_bytes());
            z.extend_from_slice(&self.dos_time.to_le_bytes());
            z.extend_from_slice(&self.dos_date.to_le_bytes());
            z.extend_from_slice(&w.crc.to_le_bytes());
            z.extend_from_slice(&w.compressed_size.to_le_bytes());
            z.extend_from_slice(&w.size.to_le_bytes());
            z.extend_from_slice(&(w.name.len() as u16).to_le_bytes());
            z.extend_from_slice(&[0u8; 12]); // extra len, comment len, disk, attrs
            z.extend_from_slice(&w.offset.to_le_bytes());
            z.extend_from_slice(w.name.as_bytes());
        }
        let cd_size = z.len() as u32 - cd_offset;
        z.extend_from_slice(&ENDSIG.to_le_bytes());
        z.extend_from_slice(&[0u8; 4]);
        z.extend_from_slice(&(self.written.len() as u16).to_le_bytes());
        z.extend_from_slice(&(self.written.len() as u16).to_le_bytes());
        z.extend_from_slice(&cd_size.to_le_bytes());
        z.extend_from_slice(&cd_offset.to_le_bytes());
        z.extend_from_slice(&0u16.to_le_bytes());
        self.z
    }
}

/// The current local time as an MS-DOS (time, date) pair.
fn dos_now() -> (u16, u16) {
    let t = super::abstime::Abstime::now();
    let year = t.get_year();
    if year < 1980 {
        return (0, (1 << 5) | 1);
    }
    let time = (t.get_hour() << 11) | (t.get_minute() << 5) | (t.get_second() >> 1);
    let date = ((year - 1980) << 9) | (t.get_month() << 5) | t.get_day();
    (time as u16, date as u16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let mut out = ZipOutputStream::new();
        out.put_entry("a.txt", b"hello hello hello hello").unwrap();
        out.put_entry("dir/b.bin", &[]).unwrap();
        out.put_entry("dir/c.txt", "çok güzel".as_bytes()).unwrap();
        let bytes = out.finish();

        let zip = ZipFile::from_bytes("mem.zip", bytes.clone()).unwrap();
        assert_eq!(zip.name(), "mem.zip");
        assert_eq!(zip.entries().iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["a.txt", "dir/b.bin", "dir/c.txt"]);
        assert_eq!(zip.read_entry("a.txt").unwrap().unwrap(), b"hello hello hello hello");
        assert_eq!(zip.read_entry("dir/b.bin").unwrap().unwrap(), b"");
        assert_eq!(zip.read_entry("nope").unwrap(), None);
        assert_eq!(zip.get_entry("a.txt").unwrap().size, 23);

        let mut zin = ZipInputStream::new(&bytes);
        let mut seen = Vec::new();
        while let Some((e, content)) = zin.next_entry().unwrap() {
            assert_eq!(crc32(&content), e.crc);
            seen.push((e.name, content));
        }
        assert_eq!(seen.len(), 3);
        assert_eq!(seen[2].1, "çok güzel".as_bytes());
    }

    #[test]
    fn not_a_zip() {
        assert!(ZipFile::from_bytes("x", b"<xml/>".to_vec()).is_err());
        assert_eq!(ZipInputStream::new(b"<xml/> this is plain text, not a zip at all").next_entry().unwrap(), None);
    }
}
