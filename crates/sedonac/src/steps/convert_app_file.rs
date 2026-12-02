//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   17 Mar 07  Brian Frank  Creation
//

//! Port of `sedonac.steps.ConvertAppFile`.

use crate::compiler::Compiler;
use crate::compiler_exception::{CResult, CompilerError, CompilerException};
use crate::compiler_step::{CompilerStep, StepState};
use crate::location::Location;
use sedona::buf::Buf;
use sedona::offline::{OfflineApp, OfflineError};
use sedona::util::{file_util, text_util, Exception};
use std::path::{Path, PathBuf};

/// ConvertAppFile translate application files between XML and binary format.
pub struct ConvertAppFile<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
}

impl<'a> ConvertAppFile<'a> {
    pub fn new(c: &'a mut Compiler) -> ConvertAppFile<'a> {
        ConvertAppFile { c, step: StepState::default() }
    }

    /// `catch (XException e) { throw err(e); } catch (Exception e) { throw err(new
    /// CompilerException(msg, new Location(file), e)); }`
    fn fail(&mut self, e: OfflineError, msg: &str, file: &Path) -> CompilerError {
        match e {
            OfflineError::Xml(x) => self.c.err_x(&x),
            OfflineError::Other(e) => {
                let ce = CompilerException::with_cause(msg, Some(Location::from_file(Some(file))), Some(e.to_java_string()));
                CompilerError::Compiler(self.c.err_exception(ce))
            }
        }
    }
}

impl CompilerStep for ConvertAppFile<'_> {
    fn run(&mut self) -> CResult<()> {
        let is_xml = self.c.xml.is_some();
        let from: PathBuf = self.c.input.clone().unwrap_or_default();
        let dir: PathBuf = match &self.c.out_dir {
            Some(d) => d.clone(),
            None => from.parent().map(Path::to_path_buf).unwrap_or_default(),
        };
        let from_name = from.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let base = file_util::get_base(&from_name).to_string();
        let to_ext = if is_xml { "sab" } else { "sax" };
        let to = dir.join(format!("{}.{}", base, to_ext));

        self.c.log.info(&format!("  ConvertAppFile [{} -> {}]", from.display(), to.display()));

        // load
        let loaded = if is_xml {
            OfflineApp::decode_app_xml(self.c.xml.as_ref().expect("xml"))
        } else {
            read_buf(&from).map_err(OfflineError::Other).and_then(|mut buf| OfflineApp::decode_app_binary(&mut buf))
        };
        let app = match loaded {
            Ok(app) => app,
            Err(e) => return Err(self.fail(e, "Cannot load app file", &from)),
        };

        // save
        let saved = if is_xml {
            app.encode_app_binary().and_then(|buf| write_buf(&buf, &to).map_err(OfflineError::Other))
        } else {
            app.encode_app_xml_file(&to, self.c.nochk)
        };
        if let Err(e) = saved {
            return Err(self.fail(e, "Cannot save app file", &to));
        }

        // report
        let ram = app.ram_size();
        // an exception here escapes the step (no catch in the original)
        let flash = app.flash_size().map_err(|e| match e {
            OfflineError::Xml(x) => CompilerError::Java(x.into()),
            OfflineError::Other(e) => CompilerError::Java(e),
        })?;
        self.c.log.info("  +----------------------------------");
        self.c.log.info(&format!("  |  RAM:   {}", text_util::kb(ram)));
        self.c.log.info(&format!("  |  FLASH: {}", text_util::kb(flash)));
        self.c.log.info("  +----------------------------------");
        Ok(())
    }
}

/// `Buf.readFrom(File)`
fn read_buf(file: &Path) -> Result<Buf, Exception> {
    let mut f = sedona::util::open_input(file)?;
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut f, &mut bytes)?;
    Ok(Buf::from_bytes(bytes))
}

/// `Buf.writeTo(File)`
fn write_buf(buf: &Buf, file: &Path) -> Result<(), Exception> {
    let mut f = sedona::util::create_output(file)?;
    buf.write_to(&mut f)?;
    Ok(())
}
