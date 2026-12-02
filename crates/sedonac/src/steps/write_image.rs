//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   6 Mar 07  Brian Frank  Creation
//

//! Port of `sedonac.steps.WriteImage`.

use crate::compiler::Compiler;
use crate::compiler_exception::CResult;
use crate::compiler_step::{CompilerStep, StepState};
use crate::location::Location;
use crate::namespace::throw;
use sedona::util::text_util;
use std::io::Write;

/// WriteImage writes the scode image to a file
pub struct WriteImage<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
}

impl<'a> WriteImage<'a> {
    pub fn new(c: &'a mut Compiler) -> WriteImage<'a> {
        WriteImage { c, step: StepState::default() }
    }
}

impl CompilerStep for WriteImage<'_> {
    fn run(&mut self) -> CResult<()> {
        // input.xml -> input.scode
        let input = self.c.input.clone().unwrap_or_else(|| throw("java.lang.NullPointerException", "compiler.input"));
        let mut filename = input.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if let Some(dot) = filename.rfind('.') {
            if dot > 0 {
                filename.truncate(dot);
            }
        }
        filename.push_str(".scode");

        let dir = match &self.c.out_dir {
            Some(d) => d.clone(),
            None => input.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| throw("java.lang.NullPointerException", "input.getParentFile()")),
        };

        let file = dir.join(&filename);
        let code = self.c.image.as_ref().and_then(|i| i.code.clone()).unwrap_or_else(|| throw("java.lang.NullPointerException", "image.code"));

        self.c.log.info(&format!("  WriteImage [{}] ({} bytes)", java_file_string(&file.to_string_lossy()), code.len()));

        let _ = std::fs::create_dir_all(&dir); // dir.mkdirs() result is ignored
        let written = sedona::util::create_output(&file).and_then(|f| {
            let mut out = std::io::BufWriter::new(f);
            out.write_all(&code)?;
            out.flush()?;
            Ok(())
        });
        if let Err(e) = written {
            // e.printStackTrace(): new FileOutputStream(file) throws
            // FileNotFoundException "<path> (<reason>)"
            eprintln!("{}", e.to_java_string());
            return Err(self.c.err_loc("Cannot write image file", Some(Location::from_file(Some(&file)))).into());
        }

        let data_size = self.c.data_size;
        let code_size = code.len() as i32;

        self.c.log.info("  +----------------------------------");
        self.c.log.info(&format!("  |  Data:   {}", text_util::kb(data_size)));
        self.c.log.info(&format!("  |  Code:   {}", text_util::kb(code_size)));
        self.c.log.info(&format!("  |  Total:  {}", text_util::kb(data_size.wrapping_add(code_size))));
        self.c.log.info("  +----------------------------------");
        Ok(())
    }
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
