//
// Copyright (c) 2008 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   26 Mar 08  Elizabeth McKenney  Creation
//

//! Port of `sedonac.util.SCodeValidator` (a standalone developer tool; not used by the
//! pipelines): disassembles a binary scode file.  Loosely based on SCodeParser.
//!
//! Output goes to stdout as it is produced (`System.out`), so a failure part way through
//! leaves the lines printed so far, followed by the exception on stderr.

use super::scode_parser::parse_str;
use crate::scode::scode as SCode;
use sedona::kit_part::KitPart;
use sedona::util::{java, Exception, Version};
use sedona::Buf;
use std::io;
use std::path::Path;

type R<T> = Result<T, Exception>;

/// Java `int` division: `ArithmeticException: / by zero` on a zero divisor (a crafted
/// image with block size 0), wrapping otherwise.
fn jdiv(a: i32, b: i32) -> i32 {
    if b == 0 {
        crate::namespace::throw("java.lang.ArithmeticException", "/ by zero");
    }
    a.wrapping_div(b)
}

fn io_err(msg: String) -> Exception {
    Exception::from(io::Error::other(msg))
}

/// `SCodeValidator.SHeader`
#[derive(Debug, Clone)]
struct SHeader {
    big_endian: bool,
    vm_magic: i32,
    major_ver: i32,
    minor_ver: i32,
    block_size: i32,
    ref_size: i32,
    image_size: i32,
    data_size: i32,
    boot_bix: i32,
    test_tab_bix: i32,
    kit_tab_bix: i32,
    num_kits: i32,
    scode_flags: i32,
    debug_flag: bool,
    test_flag: bool,
}

impl Default for SHeader {
    fn default() -> Self {
        SHeader {
            big_endian: true,
            vm_magic: 0,
            major_ver: 0,
            minor_ver: 0,
            block_size: 0,
            ref_size: 0,
            image_size: 0,
            data_size: 0,
            boot_bix: 0,
            test_tab_bix: 0,
            kit_tab_bix: 0,
            num_kits: 0,
            scode_flags: 0,
            debug_flag: false,
            test_flag: false,
        }
    }
}

impl SHeader {
    fn parse(&mut self, buf: &mut Buf) -> R<()> {
        // read magic to config endian
        buf.pos = 0;
        self.vm_magic = i4aligned(buf)?;

        // if magic doesn't match, change endianness & try again
        if self.vm_magic != SCode::vmMagic {
            buf.big_endian = false;
            self.big_endian = false;
            buf.pos = 0;
            self.vm_magic = i4aligned(buf)?;

            // if magic doesn't match now, give up
            if self.vm_magic != SCode::vmMagic {
                return Err(io_err("Invalid magic for scode".to_string()));
            }
        }

        // Read in fields
        self.major_ver = buf.read_u1()?;
        self.minor_ver = buf.read_u1()?;
        self.block_size = buf.read_u1()?;
        self.ref_size = buf.read_u1()?;

        // Note: this prevents tool from analyzing older scode files
        if self.major_ver != SCode::vmMajorVer || self.minor_ver != SCode::vmMinorVer {
            return Err(io_err(format!("Unsupported scode version {}.{}", self.major_ver, self.minor_ver)));
        }

        self.image_size = i4aligned(buf)?;
        self.data_size = i4aligned(buf)?;
        self.boot_bix = u2aligned(buf)?;
        self.test_tab_bix = u2aligned(buf)?;

        // block index to kits is at offset 20, num at 22
        self.kit_tab_bix = u2aligned(buf)?;
        self.num_kits = buf.read_u1()?;

        // scode flags
        self.scode_flags = buf.read_u1()?;
        self.debug_flag = (self.scode_flags & SCode::scodeDebug) != 0;
        self.test_flag = (self.scode_flags & SCode::scodeTest) != 0;
        Ok(())
    }

    fn print(&self) {
        out_println!("  Platform is {} endian.", if self.big_endian { "big" } else { "little" });
        out_println!("  vmMagic      = 0x{}", t_hs(self.vm_magic));
        out_println!("  majorVer     = {}", self.major_ver);
        out_println!("  minorVer     = {}", self.minor_ver);
        out_println!("  blockSize    = {}", self.block_size);
        out_println!("  refSize      = {}", self.ref_size);
        out_println!("  imageSize    = 0x{}\t({})", t_hs(self.image_size), self.image_size);
        out_println!("  dataSize     = 0x{}\t({})", t_hs(self.data_size), self.data_size);
        out_println!("  boot bix     = 0x{}", t_hs(self.boot_bix));
        out_println!("  test tab bix = 0x{}", t_hs(self.test_tab_bix));
        out_println!("  kit tab bix  = 0x{}", t_hs(self.kit_tab_bix));
        out_println!("  num kits     = {}", self.num_kits);

        out_print!("  scode flags  = 0x{}", t_hs(self.scode_flags));
        out_print!("  (test={}", if self.test_flag { "true" } else { "false" });
        out_print!(", debug={}", if self.debug_flag { "true" } else { "false" });
        out_println!(")");
    }
}

/// SCodeValidator disassembles a binary scode file.
#[derive(Debug, Clone)]
pub struct SCodeValidator {
    buf: Buf,
    hdr: SHeader,
    /// bix for sys kit
    sys_kit_bix: i32,
    // Use these to identify ends of type & slot segments
    end_type_bix: i32,
    end_slot_bix: i32,
    end_log_bix: i32,
}

impl Default for SCodeValidator {
    fn default() -> Self {
        SCodeValidator { buf: Buf::new(), hdr: SHeader::default(), sys_kit_bix: -1, end_type_bix: -1, end_slot_bix: -1, end_log_bix: -1 }
    }
}

impl SCodeValidator {
    pub fn new() -> SCodeValidator {
        SCodeValidator::default()
    }

    ////////////////////////////////////////////////////////////////
    // parse   (2 versions)
    ////////////////////////////////////////////////////////////////

    /// `parse(File)`
    pub fn parse_file(&mut self, file: &Path) -> R<()> {
        let buf = super::scode_parser::read_file(file)?;
        self.parse(buf)
    }

    /// `parse(Buf)`
    pub fn parse(&mut self, buf: Buf) -> R<()> {
        self.buf = buf;

        // Parse the header & set up public fields
        out_println!("\nParsing header fields....\n");
        self.hdr.parse(&mut self.buf)?;
        self.hdr.print();

        out_println!("\nParsing bootstrap....\n");
        self.parse_bootstrap()?;

        out_println!("\nParsing kit list....\n");
        self.parse_kits()?;

        // DIAG
        out_println!();
        out_println!("endTypeBix = 0x{}", t_hs(self.end_type_bix));
        out_println!("endSlotBix = 0x{}", t_hs(self.end_slot_bix));

        out_println!("\nParsing log list....\n");
        self.parse_logs(self.end_slot_bix)?;

        // DIAG
        out_println!();
        out_println!("endLogBix = 0x{}", t_hs(self.end_log_bix));

        out_println!("\nParsing method list....\n");
        self.parse_methods(self.end_log_bix)?;

        if self.hdr.test_tab_bix > 0 {
            out_println!("\nParsing test table....\n");
            self.parse_tests()?;
        } else {
            out_println!("\nNo test table to parse.\n");
        }
        Ok(())
    }

    fn set_pos(&mut self, pos: i32) {
        // a negative int position makes the next read fail (pos >= size is false in Java
        // only for non-negative positions; bytes[-1] throws): park it past the end
        self.buf.pos = if pos < 0 { usize::MAX / 2 } else { pos as usize };
    }

    fn pos(&self) -> i32 {
        self.buf.pos as i32
    }

    ////////////////////////////////////////////////////////////////
    // parseBootstrap
    ////////////////////////////////////////////////////////////////

    fn parse_bootstrap(&mut self) -> R<()> {
        self.set_pos(self.hdr.boot_bix.wrapping_mul(self.hdr.block_size));
        let num_params = self.buf.read_u1()?;
        let num_locals = self.buf.read_u1()?;

        out_println!("Bootstrap: numParams = {}, numLocals = {}", num_params, num_locals);

        let mut next_byte = self.buf.read_u1()?;

        // If debug is true, next bytes are MetaSlot and qname
        if self.hdr.debug_flag {
            while next_byte == 0 {
                next_byte = self.buf.read_u1()?; // skip pad byte(s) if any
            }

            if next_byte != SCode::MetaSlot {
                return Err(io_err(format!("Found {} not MetaSlot at offset {}", next_byte, t_hs(self.pos()))));
            }

            let call_bix = u2aligned(&mut self.buf)?;
            out_println!("Main bix = 0x{}", t_hs(call_bix));

            next_byte = self.buf.read_u1()?;
        }

        while next_byte == 0 {
            next_byte = self.buf.read_u1()?; // skip pad byte(s) if any
        }

        // If there are static inits they come next, as list of
        // 1-byte Call opcode followed by 2-byte bix
        while next_byte == SCode::Call {
            let call_bix = u2aligned(&mut self.buf)?;
            out_println!("Static init call to bix = 0x{}", t_hs(call_bix));
            next_byte = self.buf.read_u1()?;
            while next_byte == 0 {
                next_byte = self.buf.read_u1()?; // skip pad byte(s) if any
            }
        }

        // Past loop, next opcode is LoadParam0
        if next_byte != SCode::LoadParam0 {
            return Err(io_err(format!("Found {} not LoadParam0 at offset {}", next_byte, t_hs(self.pos()))));
        }

        next_byte = self.buf.read_u1()?;
        if next_byte != SCode::LoadParam1 {
            return Err(io_err(format!("Found {} not LoadParam1 at offset {}", next_byte, t_hs(self.pos()))));
        }

        next_byte = self.buf.read_u1()?;
        if next_byte == 0 {
            next_byte = self.buf.read_u1()?; // skip pad byte if any
        }

        if next_byte != SCode::Call {
            return Err(io_err(format!("Found {} not Call at offset {}", next_byte, t_hs(self.pos()))));
        }

        let call_bix = u2aligned(&mut self.buf)?;
        next_byte = self.buf.read_u1()?;
        if next_byte != SCode::ReturnPop {
            return Err(io_err(format!("Found {} not ReturnPop at offset {}", next_byte, t_hs(self.pos()))));
        }

        out_println!(" Main bix is {}", t_hs(call_bix));
        out_println!("Bootstrap section ended at scode offset {}", t_hs(self.pos()));
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // parseMethodStandalone
    ////////////////////////////////////////////////////////////////

    fn parse_method_standalone(&mut self, infile: &Path, code_bix: i32) -> R<()> {
        self.buf = super::scode_parser::read_file(infile)?;

        // Parse the header & set up public fields
        out_println!("\nParsing header fields....");
        self.hdr.parse(&mut self.buf)?;

        // Parse the specified method
        self.parse_method(code_bix, true)
    }

    ////////////////////////////////////////////////////////////////
    // parseMethods
    ////////////////////////////////////////////////////////////////

    fn parse_methods(&mut self, method_tab_bix: i32) -> R<()> {
        // If methodTabBix<0 then buf.pos already at correct position
        if method_tab_bix > 0 {
            self.set_pos(method_tab_bix.wrapping_mul(self.hdr.block_size));
        }

        // Not sure how to tell we're done???
        while self.pos() < self.hdr.image_size {
            self.parse_method(-1, false)?;
        }
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // parseMethod
    ////////////////////////////////////////////////////////////////

    fn parse_method(&mut self, mut code_bix: i32, restore_pos: bool) -> R<()> {
        let savepos = self.pos();

        // If codeBix<0 then buf.pos already at correct position
        if code_bix > 0 {
            self.set_pos(code_bix.wrapping_mul(self.hdr.block_size));
        } else {
            code_bix = jdiv(self.pos(), self.hdr.block_size);
        }

        // This represents the maximum dest addr jumped to within the method
        // (so we know which Return opcode is really the end)
        let mut maxjmp = self.pos();

        // Print num params & locals like opcodes
        out_println!("\nParsing method at bix = 0x{}", t_hs(code_bix));

        let mut op_pos = self.pos();
        let mut op_code = self.buf.read_u1()?;
        out_println!("{}{}", op_format(op_pos, op_code, "Num params")?, op_code);

        op_pos = self.pos();
        op_code = self.buf.read_u1()?;
        out_println!("{}{}", op_format(op_pos, op_code, "Num locals")?, op_code);

        // Stop at first Return type opcode, unless method includes a jump past that point
        let mut done = false;

        //
        // Step through the opcodes and args until end of method
        //
        while !done {
            // Get next opcode
            op_pos = self.pos();
            op_code = self.buf.read_u1()?;

            // Print opcode & name
            out_print!("{}", op_format(op_pos, op_code, &SCode::name(op_code))?);

            let arg_str = self.get_arg_string(op_code)?;

            // Print arg if any
            match &arg_str {
                Some(a) => out_println!("{}", a),
                None => out_println!(),
            }

            // Quit when we reach the first return, unless there's a jump that
            // takes us past it (not sure this is sufficient test?)
            match op_code {
                SCode::Jump
                | SCode::JumpNonZero
                | SCode::JumpZero
                | SCode::JumpFar
                | SCode::JumpFarNonZero
                | SCode::JumpFarZero
                | SCode::JumpIntEq
                | SCode::JumpIntNotEq
                | SCode::JumpIntGt
                | SCode::JumpIntGtEq
                | SCode::JumpIntLt
                | SCode::JumpIntLtEq
                | SCode::JumpFarIntEq
                | SCode::JumpFarIntNotEq
                | SCode::JumpFarIntGt
                | SCode::JumpFarIntGtEq
                | SCode::JumpFarIntLt
                | SCode::JumpFarIntLtEq => {
                    // update maxjmp as needed
                    if op_pos.wrapping_add(intval(arg_str.as_deref())) > maxjmp {
                        maxjmp = op_pos.wrapping_add(intval(arg_str.as_deref()));
                    }
                }
                SCode::ReturnVoid | SCode::ReturnPop | SCode::ReturnPopWide => {
                    if self.pos() > maxjmp {
                        done = true;
                    }
                }
                _ => {}
            }
        }

        if restore_pos {
            self.set_pos(savepos);
        }
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // getArgString
    ////////////////////////////////////////////////////////////////

    /// Find width of opcode's arg and read it in.  Return string showing arg value (incl
    /// 0x prefix for hex), or null if no arg.
    fn get_arg_string(&mut self, op: i32) -> R<Option<String>> {
        let b = &mut self.buf;
        // For now, keep it simple - just get hex value of arg bytes
        let s = match SCode::arg_type(op) {
            // signed 1-byte arg
            SCode::jmpArg => b.read_s1()?.to_string(),
            // unsigned 1-byte arg
            SCode::u1Arg => format!("0x{}", t_hs(b.read_u1()?)),
            // signed 2-byte arg
            SCode::jmpfarArg => b.read_s2()?.to_string(),
            // unsigned 2-byte arg
            SCode::strArg | SCode::bufArg | SCode::typeArg | SCode::slotArg | SCode::u2Arg => format!("0x{}", t_hs(u2aligned(b)?)),
            // unsigned 2-byte arg, not necessarily aligned
            SCode::methodArg => format!("0x{}", t_hs(b.read_u2()?)),
            // signed 4-byte arg
            SCode::intArg => i4aligned(b)?.to_string(),
            SCode::floatArg => java::float_to_string(f4aligned(b)?),
            // unsigned 4-byte arg
            SCode::s4Arg => format!("0x{}", t_hs(i4aligned(b)?)),
            // unsigned 8-byte arg
            SCode::longArg => format!("0x{}", java::long_to_hex_string(i8aligned(b)?)),
            // signed 8-byte arg
            SCode::doubleArg => java::double_to_string(f8aligned(b)?),
            // switch has multiple args, first is #args to follow
            SCode::switchArg => {
                let nargs = u2aligned(b)?;
                let mut s = format!("({}) ", nargs);
                for k in 0..nargs {
                    if k > 0 {
                        s.push_str(", ");
                    }
                    s.push_str(&format!("0x{}", t_hs(u2aligned(b)?)));
                }
                s
            }
            // field arg (varies with opcode, usually unsigned)
            SCode::fieldArg => {
                let name = SCode::name(op);
                if name.ends_with('1') {
                    format!("0x{}", t_hs(b.read_u1()?))
                } else if name.ends_with('2') {
                    format!("0x{}", t_hs(u2aligned(b)?))
                } else if name.ends_with('4') {
                    format!("0x{}", t_hs(i4aligned(b)?))
                } else {
                    format!("0x{}", t_hs(u2aligned(b)?)) // width of "ConstStatic" arg?
                }
            }
            // no arg
            _ => return Ok(None),
        };
        Ok(Some(s))
    }

    ////////////////////////////////////////////////////////////////
    // parseLogs
    ////////////////////////////////////////////////////////////////

    fn parse_logs(&mut self, log_tab_bix: i32) -> R<()> {
        let mut prev_id = -2;
        let mut id = -1;

        let savepos = self.pos();

        // If logTabBix<0 then buf.pos already at correct position
        if log_tab_bix > 0 {
            self.set_pos(log_tab_bix.wrapping_mul(self.hdr.block_size));
        }

        // Stupid heuristic to find end of log table: when ids stop being consecutive
        // (assumes we start at 0)
        while id == prev_id + 1 {
            prev_id = id;

            id = u2aligned(&mut self.buf)?;
            let name_bix = u2aligned(&mut self.buf)?;
            let name = self.parse_str(name_bix)?;

            if id == prev_id + 1 {
                // if consecutive, assume it's a valid log entry
                out_print!("\nLog {}", id);
                out_println!("\tName = {}  NameBix = 0x{}", name, t_hs(name_bix));
            }
        }

        self.end_log_bix = jdiv(self.pos().wrapping_add(self.hdr.block_size - 1), self.hdr.block_size);

        self.set_pos(savepos);
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // parseTests
    ////////////////////////////////////////////////////////////////

    fn parse_tests(&mut self) -> R<()> {
        self.set_pos(self.hdr.test_tab_bix.wrapping_mul(self.hdr.block_size));
        let num_tests = u2aligned(&mut self.buf)?;

        out_println!("  # tests = {}", num_tests);

        // traverse the pointers for each test in table
        for i in 0..num_tests {
            let slot_bix = u2aligned(&mut self.buf)?;
            let code_bix = u2aligned(&mut self.buf)?;
            out_print!("\nTest {}: qname bix = 0x{}", i, t_hs(slot_bix));
            out_println!(", code bix = 0x{}", t_hs(code_bix));
            out_println!("  Name = {}", self.parse_qname_slot(slot_bix)?);
            out_println!();

            self.parse_method(code_bix, true)?;
        }
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // parseKits
    ////////////////////////////////////////////////////////////////

    fn parse_kits(&mut self) -> R<()> {
        // traverse the pointers for each kit
        for i in 0..self.hdr.num_kits {
            self.set_pos(self.hdr.kit_tab_bix.wrapping_mul(self.hdr.block_size).wrapping_add(i.wrapping_mul(2)));
            let kit_bix = u2aligned(&mut self.buf)?;
            self.parse_kit(kit_bix)?;
        }
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // parseKit
    ////////////////////////////////////////////////////////////////

    fn parse_kit(&mut self, bi: i32) -> R<KitPart> {
        let savepos = self.pos();
        self.set_pos(bi.wrapping_mul(self.hdr.block_size));

        let id = self.buf.read_u1()?;
        let types_len = self.buf.read_u1()?;
        let name_bix = u2aligned(&mut self.buf)?;
        let ver_bix = u2aligned(&mut self.buf)?;
        let name = self.parse_str(name_bix)?;

        if name == "sys" {
            self.sys_kit_bix = bi;
        }

        let ver = self.parse_str(ver_bix)?;
        let _pad = u2aligned(&mut self.buf)?;
        let csum = i4aligned(&mut self.buf)?;

        out_println!("\nKit {} at bix 0x{}", id, t_hs(bi));
        out_println!("  Name    = {}-{}  ver {}", name, t_hs(csum), ver);
        out_println!("  NameBix = 0x{}, verBix = 0x{}", t_hs(name_bix), t_hs(ver_bix));
        out_println!("  # types = {}", types_len);

        for _ in 0..types_len {
            let tbix = u2aligned(&mut self.buf)?;
            self.parse_type(tbix)?;
        }

        self.set_pos(savepos);

        Ok(KitPart::with_version(&name, csum, Some(Version::parse(&ver)?)))
    }

    ////////////////////////////////////////////////////////////////
    // parseType
    ////////////////////////////////////////////////////////////////

    fn parse_type(&mut self, mut type_bix: i32) -> R<()> {
        let savepos = self.pos();

        // If typeBix<0 then buf.pos already at correct position
        if type_bix > 0 {
            self.set_pos(type_bix.wrapping_mul(self.hdr.block_size));
        } else {
            type_bix = jdiv(self.pos(), self.hdr.block_size);
        }

        let id = self.buf.read_u1()?;
        let slots_len = self.buf.read_u1()?;
        let name_bix = u2aligned(&mut self.buf)?;
        let kit_bix = u2aligned(&mut self.buf)?;
        let name = self.parse_str(name_bix)?;

        out_println!("\n\tType {} at bix 0x{}", id, t_hs(type_bix));
        out_println!("  \tName    = {}  NameBix = 0x{}", name, t_hs(name_bix));
        out_println!("  \tkitBix  = {}", t_hs(kit_bix));

        // Stupid heuristic for identifying primitive types: in sys kit & 1st char is lower case
        // NOTE: for this to work, sys kit bix must be known (ok if called from parseKit)
        if kit_bix == self.sys_kit_bix {
            // name.substring(0,1) throws for an empty name
            let first = name.encode_utf16().next().ok_or_else(|| {
                Exception::new("java.lang.StringIndexOutOfBoundsException", "begin 0, end 1, length 0")
            })?;
            let first = String::from_utf16_lossy(&[first]);
            if first == first.to_lowercase() {
                // If primitive, stop here & return
                self.set_pos(savepos);
                return Ok(());
            }
        }

        let base_bix = u2aligned(&mut self.buf)?; // base class typebix, 0 if not comp
        let size = u2aligned(&mut self.buf)?;
        let init_bix = u2aligned(&mut self.buf)?; // bix for init code

        out_println!("  \tbaseBix = {}", t_hs(base_bix));
        out_println!("  \tinitBix = {}", t_hs(init_bix));
        out_println!("  \tSize    = {}  # slots = {}", size, slots_len);

        for _ in 0..slots_len {
            let slot_bix = u2aligned(&mut self.buf)?;
            self.parse_slot(slot_bix)?;
        }

        // Update pointer to end of section
        if type_bix > self.end_type_bix {
            self.end_type_bix = jdiv(self.pos().wrapping_add(self.hdr.block_size - 1), self.hdr.block_size); // round up to next bix
        }

        self.set_pos(savepos);
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // parseSlot
    ////////////////////////////////////////////////////////////////

    fn parse_slot(&mut self, slot_bix: i32) -> R<()> {
        let savepos = self.pos();
        self.set_pos(slot_bix.wrapping_mul(self.hdr.block_size));

        let id = self.buf.read_u1()?;
        let rt_flags = self.buf.read_u1()?;
        let name_bix = u2aligned(&mut self.buf)?;
        let name = self.parse_str(name_bix)?;
        let fp_bix = u2aligned(&mut self.buf)?; // bix for field type OR method param
        let code_bix = u2aligned(&mut self.buf)?; // bix for code ONLY if method!!

        out_println!("\n\t\tSlot {} at bix 0x{}", id, t_hs(slot_bix));
        out_println!("  \t\tName    = {}  NameBix = 0x{}", name, t_hs(name_bix));
        out_println!("  \t\tfpBix   = {}  rtFlags = {}", t_hs(fp_bix), rt_flags);
        out_println!("  \t\tcodeBix = {} ONLY if method!", t_hs(code_bix));

        // Update pointer to end of section
        if slot_bix > self.end_slot_bix {
            self.end_slot_bix = jdiv(self.pos().wrapping_add(self.hdr.block_size - 1), self.hdr.block_size); // round up to next bix
        }

        self.set_pos(savepos);
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // Utility functions
    ////////////////////////////////////////////////////////////////

    fn parse_qname_slot(&mut self, bi: i32) -> R<String> {
        let savepos = self.pos();

        self.set_pos(bi.wrapping_mul(self.hdr.block_size));
        let qname_bix = u2aligned(&mut self.buf)?;
        let method_bix = u2aligned(&mut self.buf)?;

        self.set_pos(qname_bix.wrapping_mul(self.hdr.block_size));
        let type_name_bix = u2aligned(&mut self.buf)?;
        let slot_name_bix = u2aligned(&mut self.buf)?;
        let type_name = self.parse_str(type_name_bix)?;
        let slot_name = self.parse_str(slot_name_bix)?;

        let method_name = self.parse_str(method_bix)?;

        self.set_pos(savepos);

        Ok(format!("{}:{}.{}", type_name, slot_name, method_name))
    }

    fn parse_str(&self, bi: i32) -> R<String> {
        parse_str(&self.buf, bi.wrapping_mul(self.hdr.block_size))
    }
}

//
// Get values from buf, checking alignment
//
fn u2aligned(b: &mut Buf) -> R<i32> {
    if b.pos % 2 != 0 {
        return Err(io_err(format!("Alignment exception (2) at scode offset 0x{}", t_hs(b.pos as i32))));
    }
    Ok(b.read_u2()?)
}

fn i4aligned(b: &mut Buf) -> R<i32> {
    if b.pos % 4 != 0 {
        return Err(io_err(format!("Alignment exception (4) at scode offset 0x{}", t_hs(b.pos as i32))));
    }
    Ok(b.read_i4()?)
}

fn i8aligned(b: &mut Buf) -> R<i64> {
    if b.pos % 8 != 0 {
        return Err(io_err(format!("Alignment exception (8) at scode offset 0x{}", t_hs(b.pos as i32))));
    }
    Ok(b.read_i8()?)
}

fn f4aligned(b: &mut Buf) -> R<f32> {
    if b.pos % 4 != 0 {
        return Err(io_err(format!("Alignment exception (4) at scode offset 0x{}", t_hs(b.pos as i32))));
    }
    Ok(b.read_f4()?)
}

fn f8aligned(b: &mut Buf) -> R<f64> {
    if b.pos % 8 != 0 {
        return Err(io_err(format!("Alignment exception (8) at scode offset 0x{}", t_hs(b.pos as i32))));
    }
    Ok(b.read_f8()?)
}

/// Print hex value (no 0x prefix)
fn t_hs(val: i32) -> String {
    java::int_to_hex_string(val)
}

/// Return integer value of string (handles exceptions here)
fn intval(intstr: Option<&str>) -> i32 {
    match intstr.map(java::parse_int) {
        Some(Ok(v)) => v,
        Some(Err(_)) => {
            out_println!("Error: Could not extract integer from string {}", intstr.unwrap_or("null"));
            -1
        }
        // Integer.valueOf(null) throws NumberFormatException too
        None => {
            out_println!("Error: Could not extract integer from string null");
            -1
        }
    }
}

/// Format opcode & description nicely
fn op_format(pos: i32, op: i32, descrip: &str) -> R<String> {
    let spacepool = "                                                  ";
    let max_name_width = 25; // max opcode name width, plus arg spacing, adj as desired

    let n = max_name_width - java::string_length(descrip) as i32;
    if n < 0 {
        return Err(Exception::new(
            "java.lang.StringIndexOutOfBoundsException",
            format!("begin 0, end {}, length {}", n, spacepool.len()),
        ));
    }
    let padding = &spacepool[..n as usize];

    // Add leading 0 to opcode if needed
    let prefix = if op < 16 { "   0x0" } else { "   0x" };

    // Return formatted string
    Ok(format!("{}  {}{}   : {}{}", t_hs(pos), prefix, t_hs(op), descrip, padding))
}

////////////////////////////////////////////////////////////////
// Main
////////////////////////////////////////////////////////////////

/// `SCodeValidator.main(args)`
pub fn main(args: &[String]) -> i32 {
    if let Err(e) = run(args) {
        // main throws: printed by the launcher
        eprintln!("{}", e.to_java_string());
    }
    0
}

fn run(args: &[String]) -> R<()> {
    if args.is_empty() {
        out_println!("usage: SCodeValidator <file> [bix]");
        return Ok(());
    }
    if args.len() > 1 {
        out_println!("Decoding method in file {} at bix {}", args[0], args[1]);
        let code_bix = java::parse_int_radix(&args[1], 16)?;
        return SCodeValidator::new().parse_method_standalone(Path::new(&args[0]), code_bix);
    }

    out_println!("\n\nDecoding {}:\n", args[0]);

    // Do the parse
    SCodeValidator::new().parse_file(Path::new(&args[0]))
}
