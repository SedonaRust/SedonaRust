//
// Copyright (c) 2000 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   24 May 00  Brian Frank  Creation
//

//! Port of `sedonac.util.CStrGen`: translates a binary input file into a C source file
//! with the bytes as a C array literal.

use sedona::util::Exception;
use std::path::{Path, PathBuf};

/// `CStrGen.main(args)`
pub fn main(args: &[String]) -> i32 {
    if args.is_empty() {
        out_println!("usage: CStrGen <infile> ");
        return 0;
    }

    let in_file = PathBuf::from(&args[0]);
    let name = in_file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let dot = name.find('.');
    let scode;
    let suffix;
    if name.ends_with(".scode") {
        suffix = "_scode";
        scode = true;
    } else if name.ends_with(".sab") {
        suffix = "_sab";
        scode = false;
    } else {
        out_println!("infile must by .scode or .sab");
        return 0;
    }
    // a name ending in ".scode" / ".sab" always has a dot
    let dot = dot.unwrap_or(0);

    let out_name = format!("{}{}.c", &name[..dot], suffix);
    let out_file = match in_file.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.join(out_name),
        _ => PathBuf::from(out_name),
    };

    out_println!("in:  {}", in_file.display());
    out_println!("out: {}", out_file.display());
    if let Err(e) = to_c_file(&in_file, &out_file, if scode { "scode" } else { "sab" }) {
        // main throws: printed by the launcher
        eprintln!("{}", e.to_java_string());
    }
    0
}

/// `CStrGen.toCFile(inFile, outFile, varPrefix)`
pub fn to_c_file(in_file: &Path, out_file: &Path, var_prefix: &str) -> Result<(), Exception> {
    let input = std::fs::read(in_file)?;
    // new FileWriter(outFile) creates the file
    let f = std::fs::File::create(out_file)?;

    let mut out = String::new();
    out.push_str(&format!("// auto generated sedonac {}\n", sedona::env::timestamp()));
    out.push('\n');
    out.push_str("#include \"sedona.h\"\n");
    out.push('\n');

    out.push_str(&format!("const unsigned int {}Size = {};\n", var_prefix, input.len()));
    out.push_str(&format!("const uint8_t {}Image[] = \n{{\n", var_prefix));

    let mut line = String::new();
    for c in &input {
        if line.len() > 75 {
            line.push('\n');
            out.push_str(&line);
            line.clear();
        }
        line.push_str(&format!("0x{:02x},", c));
    }
    if line.is_empty() {
        // line.substring(0, -1)
        return Err(Exception::new("java.lang.StringIndexOutOfBoundsException", "begin 0, end -1, length 0"));
    }
    line.pop();
    line.push_str("\n};\n");
    out.push_str(&line);

    let mut f = f;
    // PrintWriter swallows write errors
    let _ = std::io::Write::write_all(&mut f, out.as_bytes());
    Ok(())
}
