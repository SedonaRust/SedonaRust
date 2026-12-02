//
// Copyright (c) 2006 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   28 Nov 07  Brian Frank  Creation
//

//! Port of `sedonac.steps.CompileDir`.

use crate::compiler::Compiler;
use crate::compiler_exception::CResult;
use crate::compiler_step::{CompilerStep, StepState};
use std::path::{Path, PathBuf};

/// CompileDir is used to group a set of compiler targets
/// together - such as a directory containing a bunch of kits.
pub struct CompileDir<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
    pub xml_file: PathBuf,
    pub xml_dir: PathBuf,
}

impl<'a> CompileDir<'a> {
    pub fn new(c: &'a mut Compiler) -> CompileDir<'a> {
        let xml_file = c.input.clone().unwrap_or_default();
        let xml_dir = xml_file.parent().map(Path::to_path_buf).unwrap_or_default();
        CompileDir { c, step: StepState::default(), xml_file, xml_dir }
    }

    pub fn compile_target(&mut self, name: &str) -> CResult<()> {
        self.c.log.info(&format!("Compile [{}]", name));
        let mut c = self.c.spawn();
        c.compile(&target_file(&self.xml_dir, name))?;
        crate::cli::println("");
        Ok(())
    }
}

/// `new File(xmlDir, name)`: the name is always appended to the directory, even when it
/// starts with '/'.  `xmlDir` is `getParentFile()`, which is null for a bare file name, and
/// `new File((File) null, name)` is `new File(name)`.
fn target_file(xml_dir: &Path, name: &str) -> PathBuf {
    if xml_dir.as_os_str().is_empty() {
        PathBuf::from(sedona::util::file_util::normalize_str(name))
    } else {
        sedona::util::file_util::child(xml_dir, name)
    }
}

impl CompilerStep for CompileDir<'_> {
    fn run(&mut self) -> CResult<()> {
        let targets: Vec<_> = self.c.xml.as_ref().expect("xml").elems_named("target").into_iter().cloned().collect();
        for t in &targets {
            let name = match t.get("name") {
                Ok(n) => n.to_string(),
                Err(e) => return Err(self.c.err_x(&e)),
            };
            self.compile_target(&name)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::target_file;
    use std::path::{Path, PathBuf};

    /// `new File(xmlDir, "/a")` appends: `<xmlDir>/a`, never `/a`.
    #[test]
    fn target_name_is_appended_to_xml_dir() {
        assert_eq!(target_file(Path::new("/x/src"), "/a"), PathBuf::from("/x/src/a"));
        assert_eq!(target_file(Path::new("/x/src"), "a/"), PathBuf::from("/x/src/a"));
        assert_eq!(target_file(Path::new("src"), "a"), PathBuf::from("src/a"));
        // getParentFile() is null for a bare file name: new File(null, name) == new File(name)
        assert_eq!(target_file(Path::new(""), "a"), PathBuf::from("a"));
        assert_eq!(target_file(Path::new(""), "/a"), PathBuf::from("/a"));
    }
}
