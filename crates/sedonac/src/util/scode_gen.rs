//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   13 Feb 07  Brian Frank  Creation
//

//! Port of `sedonac.util.SCodeGen` (a standalone developer tool; not used by the
//! pipelines): generates the opcode constants of `SCode.java` / `scode.h` from the opcode
//! data file and a template.

use sedona::util::{java, Exception};
use std::path::Path;

/// `SCodeGen.Op`
#[derive(Debug, Clone, Default)]
struct Op {
    id: i32,
    name: String,
    arg: Option<String>,
    /// sp offset for null pointer checks
    offset: i32,
    comment: String,
}

/// `SCodeGen.Constant`
#[derive(Debug, Clone, Default)]
struct Constant {
    type_: String,
    name: String,
    value: String,
    comment: String,
}

/// The static state of the Java class (`nextOpcode`, `ops`, `constants`).
#[derive(Debug, Default)]
struct SCodeGen {
    next_opcode: i32,
    ops: Vec<Op>,
    constants: Vec<Constant>,
}

/// `SCodeGen.main(args)`
pub fn main(args: &[String]) -> i32 {
    if let Err(e) = run(args) {
        // main throws: printed by the launcher
        eprintln!("{}", e.to_java_string());
    }
    0
}

fn arg(args: &[String], i: usize) -> Result<&str, Exception> {
    args.get(i).map(|s| s.as_str()).ok_or_else(|| {
        Exception::new("java.lang.ArrayIndexOutOfBoundsException", format!("Index {} out of bounds for length {}", i, args.len()))
    })
}

fn run(args: &[String]) -> Result<(), Exception> {
    let lang = arg(args, 0)?;
    let data_file = arg(args, 1)?;
    let in_file = arg(args, 2)?;
    let out_file = arg(args, 3)?;

    out_println!();
    out_println!("lang:  {}", lang);
    out_println!("data:  {}", java_file_string(data_file));
    out_println!("in:    {}", java_file_string(in_file));
    out_println!("out:   {}", java_file_string(out_file));

    let mut g = SCodeGen::default();
    g.read_data(Path::new(data_file))?;

    if lang == "java" {
        g.write_java(Path::new(in_file), Path::new(out_file))?;
    } else {
        g.write_h(Path::new(in_file), Path::new(out_file))?;
    }

    out_println!("done!");
    out_println!();
    Ok(())
}

/// `new File(path).toString()`: `java.io.UnixFileSystem.normalize` collapses repeated
/// separators and drops a trailing one.
fn java_file_string(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    let mut prev_slash = false;
    for c in path.chars() {
        if c == '/' {
            if prev_slash {
                continue;
            }
            prev_slash = true;
        } else {
            prev_slash = false;
        }
        out.push(c);
    }
    if out.len() > 1 && out.ends_with('/') {
        out.pop();
    }
    out
}

impl SCodeGen {
    ////////////////////////////////////////////////////////////////
    // Write Java
    ////////////////////////////////////////////////////////////////

    fn write_java(&self, in_file: &Path, out_file: &Path) -> Result<(), Exception> {
        let lines = read_lines(in_file)?;
        let f = std::fs::File::create(out_file)?;
        let mut out = String::new();

        for line in &lines {
            let x = java::trim(line);
            if x == "$opcodes" {
                self.print_java_ops(&mut out)?;
            } else if x == "$constants" {
                self.print_java_constants(&mut out)?;
            } else {
                out.push_str(line);
                out.push('\n');
            }
        }

        // PrintWriter swallows write errors
        let mut f = f;
        let _ = std::io::Write::write_all(&mut f, out.as_bytes());
        Ok(())
    }

    fn print_java_ops(&self, out: &mut String) -> Result<(), Exception> {
        for op in &self.ops {
            if op.id < 0 {
                out.push('\n');
                out.push_str(&format!("  {}\n", op.comment));
            } else {
                out.push_str(&format!("  public static final int {} = {}{}\n", pad(&op.name, 18)?, pad(&format!("{};", op.id), 6)?, op.comment));
            }
        }
        out.push('\n');

        out.push_str("  // OpCodes by name\n");
        out.push_str("  public static final String[] names =\n");
        out.push_str("  {\n");
        for op in &self.ops {
            if op.id < 0 {
                continue;
            }
            out.push_str(&format!("    \"{} // {}\n", pad(&format!("{}\",", op.name), 20)?, op.id));
        }
        out.push_str("  };\n");
        out.push('\n');

        out.push_str("  // OpCodes arguments\n");
        out.push_str("  public static int argType(int opcode)\n");
        out.push_str("  {\n");
        out.push_str("    switch(opcode)\n");
        out.push_str("    {\n");
        for op in &self.ops {
            let Some(arg) = &op.arg else { continue };
            out.push_str(&format!("      case {} return {}Arg;\n", pad(&format!("{}:", op.name), 20)?, arg));
        }
        out.push_str("      default:                  return noArg;\n");
        out.push_str("    }\n");
        out.push_str("  }\n");
        Ok(())
    }

    fn print_java_constants(&self, out: &mut String) -> Result<(), Exception> {
        for c in &self.constants {
            out.push_str(&format!("  public static final {} {} = {} {}\n", c.type_, pad(&c.name, 14)?, pad(&format!("{};", c.value), 8)?, c.comment));
        }
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // Write H
    ////////////////////////////////////////////////////////////////

    fn write_h(&self, in_file: &Path, out_file: &Path) -> Result<(), Exception> {
        let lines = read_lines(in_file)?;
        let f = std::fs::File::create(out_file)?;
        let mut out = String::new();

        let mut result = Ok(());
        for line in &lines {
            let x = java::trim(line);
            let r = if x == "$opcodes" {
                self.print_h_ops(&mut out)
            } else if x == "$opcodeLabels" {
                self.print_h_op_labels(&mut out)
            } else if x == "$debug" {
                self.print_h_debug(&mut out)
            } else if x == "$constants" {
                self.print_h_constants(&mut out)
            } else {
                out.push_str(line);
                out.push('\n');
                Ok(())
            };
            if let Err(e) = r {
                result = Err(e);
                break;
            }
        }

        // PrintWriter buffers: on an exception nothing is closed, so nothing reaches the
        // file in the original either (beyond the 8K buffer flushes, not reproduced)
        if result.is_ok() {
            let mut f = f;
            let _ = std::io::Write::write_all(&mut f, out.as_bytes());
        }
        result
    }

    fn print_h_ops(&self, out: &mut String) -> Result<(), Exception> {
        for op in &self.ops {
            if op.id < 0 {
                out.push('\n');
                out.push_str(&format!("{}\n", op.comment));
            } else {
                out.push_str(&format!("#define {}  {}\n", pad(&op.name, 18)?, op.id));
            }
        }
        out.push('\n');
        out.push_str(&format!("#define {}  {}\n", pad("NumOpcodes", 18)?, self.next_opcode));
        Ok(())
    }

    fn print_h_op_labels(&self, out: &mut String) -> Result<(), Exception> {
        out.push_str("#define OpcodeLabelsArray \\\n");
        out.push_str("{ \\\n");
        let mut last = -1;
        for op in &self.ops {
            if op.id < 0 {
                continue;
            }
            if op.id != last + 1 {
                return Err(Exception::illegal_state(format!("last={} id={}", last, op.id)));
            }
            out.push_str(&format!("&&{}, \\\n", op.name));
            last = op.id;
        }
        out.push('}');
        out.push('\n');
        Ok(())
    }

    fn print_h_debug(&self, out: &mut String) -> Result<(), Exception> {
        out.push_str("#ifdef SCODE_DEBUG\n");
        out.push('\n');
        out.push_str("// OpCodes by name\n");
        out.push_str("const char* OpcodeNames[] =\n");
        out.push_str("{\n");
        for op in &self.ops {
            if op.id < 0 {
                continue;
            }
            out.push_str(&format!("  \"{} // {}\n", pad(&format!("{}\",", op.name), 20)?, op.id));
        }
        out.push_str("};\n");
        out.push('\n');
        out.push_str("// pointer offset used for null pointer check\n");
        out.push_str("const int8_t OpcodePointerOffsets[] =\n");
        out.push_str("{\n");
        for op in &self.ops {
            if op.id < 0 {
                continue;
            }
            out.push_str(&format!("  {}   // {} {}\n", pad_left(&format!("{},", op.offset), 4)?, op.id, op.name));
        }
        out.push_str("};\n");
        out.push('\n');
        out.push_str("#endif\n");
        Ok(())
    }

    fn print_h_constants(&self, out: &mut String) -> Result<(), Exception> {
        for c in &self.constants {
            out.push_str(&format!("#define {} {}\n", pad(&c.name, 14)?, c.value));
        }
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // Read Data
    ////////////////////////////////////////////////////////////////

    fn read_data(&mut self, f: &Path) -> Result<(), Exception> {
        let lines = read_lines(f)?;
        let mut ops = Vec::new();
        let mut constants = Vec::new();

        let mut key: Option<String> = None;
        for line in &lines {
            let line = java::trim(line);
            if line.is_empty() {
                continue;
            }
            if line.starts_with("--") {
                continue;
            }
            if line.starts_with('$') {
                key = Some(line.to_string());
                continue;
            }
            match key.as_deref() {
                Some("$opcodes") => ops.push(self.parse_op(line)?),
                Some("$constants") => constants.push(parse_constant(line)?),
                Some(k) => return Err(Exception::illegal_state(format!("key = {}", k))),
                None => return Err(Exception::bare("java.lang.NullPointerException")),
            }
        }

        self.ops = ops;
        self.constants = constants;
        Ok(())
    }

    fn parse_op(&mut self, line: &str) -> Result<Op, Exception> {
        let slash = index_of(line, '/');

        // section comment
        if slash == 0 {
            return Ok(Op { id: -1, comment: line.to_string(), ..Op::default() });
        }

        let comment = substring_from(line, slash)?;
        let toks = split(&line[..slash as usize]);

        let name = toks.first().cloned().ok_or_else(|| {
            Exception::new("java.lang.ArrayIndexOutOfBoundsException", "Index 0 out of bounds for length 0")
        })?;
        let mut arg = None;
        let mut offset = -1;
        if toks.len() == 2 {
            match java::parse_int(&toks[1]) {
                Ok(v) => offset = v,
                Err(_) => arg = Some(toks[1].clone()),
            }
        } else if toks.len() == 3 {
            arg = Some(toks[1].clone());
            offset = java::parse_int(&toks[2])?;
        }

        let id = self.next_opcode;
        self.next_opcode += 1;
        Ok(Op { id, name, arg, offset, comment })
    }
}

/// `line.indexOf(ch)` (-1 if absent); `ch` is ASCII so the byte index is the char index
/// of the ASCII prefix that matters here.
fn index_of(line: &str, ch: char) -> i32 {
    line.find(ch).map_or(-1, |i| i as i32)
}

/// `line.substring(begin)`: a negative begin throws.
fn substring_from(line: &str, begin: i32) -> Result<String, Exception> {
    if begin < 0 {
        return Err(Exception::new(
            "java.lang.StringIndexOutOfBoundsException",
            format!("begin {}, end {}, length {}", begin, java::string_length(line), java::string_length(line)),
        ));
    }
    Ok(line[begin as usize..].to_string())
}

/// `split(s)`: `StringTokenizer(s, " ")`.
fn split(s: &str) -> Vec<String> {
    s.split(' ').filter(|t| !t.is_empty()).map(|t| t.to_string()).collect()
}

fn parse_constant(line: &str) -> Result<Constant, Exception> {
    let slash = index_of(line, '/');
    let comment = substring_from(line, slash)?;
    let rest = java::trim(&line[..slash as usize]);

    // StringTokenizer(rest, " =")
    let mut st = rest.split([' ', '=']).filter(|t| !t.is_empty());
    let mut next = || st.next().map(|t| java::trim(t).to_string()).ok_or_else(|| Exception::bare("java.util.NoSuchElementException"));
    let type_ = next()?;
    let name = next()?;
    let value = next()?;
    Ok(Constant { type_, name, value, comment })
}

////////////////////////////////////////////////////////////////
// Utils
////////////////////////////////////////////////////////////////

/// `readLines(f)`: `BufferedReader.readLine` splits at `\n`, `\r` or `\r\n`.
pub fn read_lines(f: &Path) -> Result<Vec<String>, Exception> {
    let bytes = std::fs::read(f)?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let mut acc = Vec::new();
    let mut cur = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\n' => acc.push(std::mem::take(&mut cur)),
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                acc.push(std::mem::take(&mut cur));
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        acc.push(cur);
    }
    Ok(acc)
}

/// `getSpaces(num)`: the original's table has 50 entries.
fn get_spaces(num: i32) -> Result<String, Exception> {
    if !(0..50).contains(&num) {
        return Err(Exception::new("java.lang.ArrayIndexOutOfBoundsException", format!("Index {} out of bounds for length 50", num)));
    }
    Ok(" ".repeat(num as usize))
}

/// `pad(s, width)`
pub fn pad(s: &str, width: i32) -> Result<String, Exception> {
    let len = java::string_length(s) as i32;
    if len >= width {
        return Ok(s.to_string());
    }
    Ok(format!("{}{}", s, get_spaces(width - len)?))
}

/// `padLeft(s, width)`
pub fn pad_left(s: &str, width: i32) -> Result<String, Exception> {
    let len = java::string_length(s) as i32;
    if len >= width {
        return Ok(s.to_string());
    }
    Ok(format!("{}{}", get_spaces(width - len)?, s))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ops_and_constants() {
        let mut g = SCodeGen::default();
        let op = g.parse_op("Nop      // no operation").unwrap();
        assert_eq!((op.id, op.name.as_str(), op.arg.as_deref(), op.offset), (0, "Nop", None, -1));
        let op = g.parse_op("LoadIntU1 u1 // load").unwrap();
        assert_eq!((op.id, op.arg.as_deref(), op.offset), (1, Some("u1"), -1));
        let op = g.parse_op("LoadRefField u2 1 // x").unwrap();
        assert_eq!((op.id, op.arg.as_deref(), op.offset), (2, Some("u2"), 1));
        let op = g.parse_op("Foo 3 // x").unwrap();
        assert_eq!((op.arg.as_deref(), op.offset), (None, 3));
        let sec = g.parse_op("// section").unwrap();
        assert_eq!(sec.id, -1);
        let c = parse_constant("int vmMagic = 0x5ED0BA07  // magic").unwrap();
        assert_eq!((c.type_.as_str(), c.name.as_str(), c.value.as_str(), c.comment.as_str()), ("int", "vmMagic", "0x5ED0BA07", "// magic"));
        assert_eq!(pad("ab", 5).unwrap(), "ab   ");
        assert_eq!(pad_left("ab", 5).unwrap(), "   ab");
    }
}
