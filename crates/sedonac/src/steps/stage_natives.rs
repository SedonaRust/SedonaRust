//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   2 Apr 07  Brian Frank  Creation
//

//! Port of `sedonac.steps.StageNatives`.
//!
//! Extends `InitImageCompile` in Java: of the base class only the constructor's fields
//! are used.

use crate::compiler::Compiler;
use crate::compiler_exception::{CResult, CompilerError};
use crate::compiler_step::{CompilerStep, StepState};
use crate::location::Location;
use sedona::util::file_util;
use sedona::xml::XElem;
use std::path::{Path, PathBuf};

/// StageNatives
pub struct StageNatives<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
    pub xml_file: PathBuf,
    pub xml_dir: PathBuf,
    pub xml: XElem,
    pub stage_dir: Option<PathBuf>,
}

impl<'a> StageNatives<'a> {
    pub fn new(c: &'a mut Compiler) -> StageNatives<'a> {
        let xml_file = c.input.clone().unwrap_or_else(|| crate::namespace::throw("java.lang.NullPointerException", "compiler.input"));
        let xml_dir = xml_file.parent().map(Path::to_path_buf).unwrap_or_default();
        let xml = c.xml.clone().unwrap_or_else(|| crate::namespace::throw("java.lang.NullPointerException", "compiler.xml"));
        let stage_dir = c.out_dir.clone();
        StageNatives { c, step: StepState::default(), xml_file, xml_dir, xml, stage_dir }
    }

    ////////////////////////////////////////////////////////////////
    // Copy Source Files
    ////////////////////////////////////////////////////////////////

    pub fn copy_source_files(&mut self) -> CResult<()> {
        let plat = self.c.platform.as_ref().unwrap_or_else(|| crate::namespace::throw("java.lang.NullPointerException", "compiler.platform"));
        if !plat.native_files_set {
            let loc = Location::from_xelem(&self.xml);
            return Err(self.c.err_loc("Must have at least one <nativeSource> element", Some(loc)).into());
        }

        let files = plat.native_files.clone();
        for f in &files {
            self.copy_source_file(f)?;
        }
        Ok(())
    }

    pub fn copy_source_file(&mut self, native_file: &str) -> CResult<()> {
        let file = PathBuf::from(native_file);
        if !file.exists() {
            self.c.warn(&format!("Source file not found '{}'", file.display()));
            return Ok(());
        }

        if file.is_dir() {
            return Ok(()); // skip directories
        }

        let stage_dir = self.stage_dir.clone().unwrap_or_default();
        let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if let Err(e) = file_util::copy_file(&file, &stage_dir.join(name)) {
            // err(msg, Location, Throwable) drops the location
            return Err(self.c.err_loc_cause("Cannot copy file", Some(Location::from_file(Some(&file))), &e.to_java_string()).into());
        }
        Ok(())
    }
}

impl CompilerStep for StageNatives<'_> {
    fn run(&mut self) -> CResult<()> {
        let stage_dir = match &self.stage_dir {
            Some(d) => d.display().to_string(),
            None => "null".to_string(),
        };
        self.c.log.info(&format!("  StageVM [{}]", stage_dir));
        match self.copy_source_files() {
            Ok(()) => Ok(()),
            Err(CompilerError::Compiler(e)) => Err(CompilerError::Compiler(e)),
            Err(CompilerError::Java(e)) => {
                let loc = Location::from_file(self.stage_dir.as_deref());
                Err(self.c.err_loc_cause("Cannot stage VM", Some(loc), &e.to_java_string()).into())
            }
        }
    }
}
