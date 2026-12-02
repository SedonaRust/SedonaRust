//
// Copyright (c) 2008 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   12 Mar 08  Brian Frank  Creation
//

//! Port of `sedonac.util.SCodeParser`: parses the schema information from a binary scode
//! file (a standalone developer tool; `KitDb` / `sedona` callers use [`SCodeParser::parse`]).

use crate::scode::scode as SCode;
use sedona::kit_part::KitPart;
use sedona::util::{java, Exception, Version};
use sedona::Buf;
use std::io;
use std::path::Path;

/// SCodeParser parses the schema information from a binary scode file.
#[derive(Debug, Clone)]
pub struct SCodeParser {
    buf: Buf,
    pub big_endian: bool,
    pub major_ver: i32,
    pub minor_ver: i32,
    pub block_size: i32,
    pub ref_size: i32,
    pub image_size: i32,
    pub data_size: i32,
    pub main_method: i32,
    /// see `SCode.scodeXXX` (test, debug)
    pub scode_flags: i32,
    pub kits: Vec<KitPart>,
}

impl Default for SCodeParser {
    fn default() -> Self {
        SCodeParser {
            buf: Buf::new(),
            big_endian: true,
            major_ver: 0,
            minor_ver: 0,
            block_size: 0,
            ref_size: 0,
            image_size: 0,
            data_size: 0,
            main_method: 0,
            scode_flags: 0,
            kits: Vec::new(),
        }
    }
}

/// `Buf.readFrom(File)`: open errors are the `FileNotFoundException` of
/// `new FileInputStream(file)` (`<path> (No such file or directory)`).
pub(crate) fn read_file(file: &Path) -> Result<Buf, Exception> {
    use std::io::Read;
    let mut f = sedona::util::open_input(file)?;
    let mut bytes = Vec::new();
    f.read_to_end(&mut bytes)?;
    Ok(Buf::from_bytes(bytes))
}

fn io_err(msg: String) -> Exception {
    Exception::from(io::Error::other(msg))
}

impl SCodeParser {
    pub fn new() -> SCodeParser {
        SCodeParser::default()
    }

    /// `parse(File)`
    pub fn parse_file(&mut self, file: &Path) -> Result<Vec<KitPart>, Exception> {
        let buf = read_file(file)?;
        self.parse(buf)
    }

    /// `parse(Buf)`
    pub fn parse(&mut self, buf: Buf) -> Result<Vec<KitPart>, Exception> {
        // read magic to config endian
        self.buf = buf;
        let buf = &mut self.buf;
        buf.pos = 0;
        if buf.read_i4()? != SCode::vmMagic {
            buf.pos = 0;
            buf.big_endian = false;
            self.big_endian = false;
            if buf.read_i4()? != SCode::vmMagic {
                return Err(io_err("Invalid magic for scode".to_string()));
            }
        }

        // header
        self.major_ver = buf.read_u1()?; //  4 major version
        self.minor_ver = buf.read_u1()?; //  5 minor version
        self.block_size = buf.read_u1()?; //  6 sedona block size in bytes
        self.ref_size = buf.read_u1()?; //  7 pointer size in bytes
        self.image_size = buf.read_i4()?; //  8 spacer for image size in bytes
        self.data_size = buf.read_i4()?; // 12 data size in bytes
        self.main_method = buf.read_u2()?; // 16 spacer for main method block index
        buf.read_u2()?; // 18 test block index
        let bi_kits = buf.read_u2()?; // 20 spacer for kits block index
        let num = buf.read_u1()?; // 22 num kits
        self.scode_flags = buf.read_u1()?; // 23 scode flags

        // verify version
        if self.major_ver != SCode::vmMajorVer || self.minor_ver != SCode::vmMinorVer {
            return Err(io_err(format!("Unsupported scode version {}.{}", self.major_ver, self.minor_ver)));
        }

        // traverse the pointers for each kit
        let mut parts = Vec::with_capacity(num as usize);
        for i in 0..num {
            self.buf.pos = (bi_kits * self.block_size + i * 2) as usize;
            let bi = self.buf.read_u2()?;
            parts.push(self.parse_kit(bi)?);
        }

        self.kits = parts.clone();
        Ok(parts)
    }

    fn parse_kit(&mut self, bi: i32) -> Result<KitPart, Exception> {
        self.buf.pos = (bi * self.block_size) as usize;
        let _id = self.buf.read_u1()?;
        let _types_len = self.buf.read_u1()?;
        let name_bi = self.buf.read_u2()?;
        let name = self.parse_str(name_bi)?;
        let ver_bi = self.buf.read_u2()?;
        let ver = self.parse_str(ver_bi)?;
        let _pad = self.buf.read_u2()?;
        let checksum = self.buf.read_i4()?;
        Ok(KitPart::with_version(&name, checksum, Some(Version::parse(&ver)?)))
    }

    fn parse_str(&self, bi: i32) -> Result<String, Exception> {
        parse_str(&self.buf, bi * self.block_size)
    }

    ////////////////////////////////////////////////////////////////
    // Debug
    ////////////////////////////////////////////////////////////////

    /// `dump()`: to stdout.
    pub fn dump(&self) {
        out_print!("{}", self.dump_to_string());
    }

    /// `dump(PrintWriter)`
    pub fn dump_to_string(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!("  majorVer:   {}\n", self.major_ver));
        out.push_str(&format!("  minorVer :  {}\n", self.minor_ver));
        out.push_str(&format!("  endian:     {}\n", if self.big_endian { "big" } else { "little" }));
        out.push_str(&format!("  blockSize:  {}\n", self.block_size));
        out.push_str(&format!("  refSize:    {}\n", self.ref_size));
        out.push_str(&format!("  imageSize:  {}\n", self.image_size));
        out.push_str(&format!("  dataSize:   {}\n", self.data_size));
        out.push_str(&format!("  scodeFlags: 0x{}\n", java::int_to_hex_string(self.scode_flags)));
        out.push_str(&format!("    debug:    {}\n", (self.scode_flags & SCode::scodeDebug) != 0));
        out.push_str(&format!("    test:     {}\n", (self.scode_flags & SCode::scodeTest) != 0));
        out.push_str("  kits:\n");
        for k in &self.kits {
            let v = k.version.as_ref().map_or("null".to_string(), |v| v.to_string());
            out.push_str(&format!("    {} {}\n", k, v));
        }
        out
    }
}

/// The null terminated string at byte offset `off` of the image; each byte is the Java
/// `(char)` of a signed byte (`buf.bytes[off+i]`), so bytes above 0x7f become
/// `\uff80`..`\uffff`.  Reading past the bytes is an `ArrayIndexOutOfBoundsException`.
pub(crate) fn parse_str(buf: &Buf, off: i32) -> Result<String, Exception> {
    let mut s = String::new();
    let mut i = 0i32;
    loop {
        let ix = off.wrapping_add(i);
        let b = if ix >= 0 { buf.bytes.get(ix as usize).copied() } else { None };
        let b = match b {
            Some(b) => b,
            None => {
                return Err(Exception::new(
                    "java.lang.ArrayIndexOutOfBoundsException",
                    format!("Index {} out of bounds for length {}", ix, buf.bytes.len()),
                ))
            }
        };
        if b == 0 {
            break;
        }
        let ch = (b as i8 as i32 as u32) & 0xffff;
        s.push(char::from_u32(ch).unwrap_or('\u{fffd}'));
        i += 1;
    }
    Ok(s)
}

/// `SCodeParser.main(args)`
pub fn main(args: &[String]) -> i32 {
    if args.is_empty() {
        out_println!("usage: SCodeParser <file>");
        return 0;
    }
    let mut p = SCodeParser::new();
    match p.parse_file(Path::new(&args[0])) {
        Ok(_) => p.dump(),
        // main throws: printed by the launcher
        Err(e) => eprintln!("{}", e.to_java_string()),
    }
    0
}
