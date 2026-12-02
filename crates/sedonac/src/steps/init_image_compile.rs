//
// Copyright (c) 2006 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   4 Mar 07  Brian Frank  Creation
//

//! Port of `sedonac.steps.InitImageCompile`.
//!
//! Extended by `InitStagePlatform` and `StageNatives` in Java: the shared parsing is
//! exposed as `pub(crate)` functions ([`init_kits`]).  As in `InitKitCompile`, an
//! `XException` is converted with `err_x` where it is thrown (the original's catch in
//! `run` does nothing else).

use crate::compiler::Compiler;
use crate::compiler_exception::{CResult, CompilerError};
use crate::compiler_step::{CompilerStep, StepState};
use crate::ir::IrKit;
use crate::location::Location;
use crate::scode::scode as SCode;
use crate::scode::SCodeImage;
use sedona::kit::{KitDb, KitFile};
use sedona::util::{Exception, Version};
use sedona::xml::{XElem, XException};
use std::path::PathBuf;

/// InitImageCompile initializes the compiler to run the pipeline
/// which compiles a set of kits into a scode image.
pub struct InitImageCompile<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
    pub xml_file: PathBuf,
    pub xml: XElem,
    pub sys_kit: Option<KitFile>,
}

impl<'a> InitImageCompile<'a> {
    pub fn new(c: &'a mut Compiler) -> InitImageCompile<'a> {
        let xml_file = c.input.clone().unwrap_or_else(|| crate::namespace::throw("java.lang.NullPointerException", "compiler.input"));
        let xml = c.xml.clone().unwrap_or_else(|| crate::namespace::throw("java.lang.NullPointerException", "compiler.xml"));
        InitImageCompile { c, step: StepState::default(), xml_file, xml, sys_kit: None }
    }

    fn init_image(&mut self) -> CResult<()> {
        let xml = &self.xml;
        let c = &mut *self.c;
        let mut image = SCodeImage::default();

        // the 'name' attribute has never been used. Scode image name is based
        // on the scode xml input file name.  The attribute is now deprecated -
        // display a warning if present, but still ignore it (as we always have).
        if xml.get_opt("name").is_some() {
            c.warn_loc("'name' attribute is deprecated and will be ignored.", Some(&Location::from_xelem(xml)));
        }

        image.endian = to_endian(xml).map_err(|e| c.err_x(&e))?;
        image.block_size = xml.geti("blockSize").map_err(|e| c.err_x(&e))?;
        image.ref_size = xml.geti("refSize").map_err(|e| c.err_x(&e))?;
        image.main = Some(xml.get_or("main", "sys::Sys.main").to_string());
        image.debug = xml.getb_or("debug", false).map_err(|e| c.err_x(&e))?;
        image.test = xml.getb_or("test", false).map_err(|e| c.err_x(&e))?;
        image.arm_double = xml.getb_or("armDouble", false).map_err(|e| c.err_x(&e))?;
        c.image = Some(image);
        Ok(())
    }

    fn init_resume(&mut self) -> CResult<()> {
        let xml = &self.xml;
        let c = &mut *self.c;
        let unhibernate = xml.get_opt("unhibernate");
        let resume = xml.get_opt("resume");

        if unhibernate.is_some() && resume.is_some() {
            let e = XException::new("Cannot specify both 'unhibernate' and 'resume' attributes", Some(xml.location()));
            return Err(c.err_x(&e));
        }

        let value = if let Some(resume) = resume {
            resume.to_string()
        } else if let Some(unhibernate) = unhibernate {
            c.warn_loc("'unhibernate' attribute is deprecated. Use 'resume' instead.", Some(&Location::from_xelem(xml)));
            unhibernate.to_string()
        } else {
            // In build 1.0.47 we renamed sys::Sys.unhibernate to sys::Sys.resume.
            // In order to support scode generation for older sys kits, we have
            // to check the sys version to determine what the default "resume"
            // entry point method should be.
            let sys = match &self.sys_kit {
                Some(k) => k,
                None => return Err(CompilerError::Java(Exception::bare("java.lang.NullPointerException"))),
            };
            if sys.version.compare_to(&Version::parse("1.0.47")?) < 0 {
                "sys::Sys.unhibernate".to_string()
            } else {
                "sys::Sys.resume".to_string()
            }
        };
        if let Some(image) = c.image.as_mut() {
            image.resume = Some(value);
        }
        Ok(())
    }
}

fn to_endian(xml: &XElem) -> Result<i32, XException> {
    let val = xml.get("endian")?;
    if val == "big" {
        return Ok(SCode::vmBigEndian);
    }
    if val == "little" {
        return Ok(SCode::vmLittleEndian);
    }
    Err(XException::new("Endian attribute must be 'big' or 'little'", Some(xml.location())))
}

/// `InitImageCompile.initKits()`: create an `IrKit` for every `<depend>` of the input
/// (setting `compiler.kits`) and return the `sys` kit file, if any.
pub(crate) fn init_kits(c: &mut Compiler, xml: &XElem) -> CResult<Option<KitFile>> {
    let elems = xml.elems_named("depend");
    if elems.is_empty() {
        return Err(c.err_loc("Must specify at least one <depend> element", Some(Location::from_xelem(xml))).into());
    }

    let scode_test = c.image.as_ref().map(|i| i.test).unwrap_or(false);

    let mut sys_kit = None;
    let mut kits = Vec::with_capacity(elems.len());
    for elem in &elems {
        let loc = Location::from_xelem(elem);
        let depend = elem.get_depend("on").map_err(|e| c.err_x(&e))?;

        let kit_file = match KitDb::global().match_best(&depend)? {
            Some(f) => f,
            None => {
                c.err_loc(&format!("Missing kit dependency '{}'", depend), Some(loc));
                continue;
            }
        };
        c.log.debug(&format!("    {}", kit_file));

        let mut kit = IrKit::from_file(Some(loc), kit_file.clone());
        if kit.name == "sys" {
            sys_kit = Some(kit_file);
        }

        // If scodeTest==false, then kit.test=false
        if !scode_test {
            kit.test = false;
        } else {
            // If test attrib exists, use it; o/w use scodeTest
            kit.test = match elem.get_opt("test") {
                Some(t) => t == "true",
                None => scode_test,
            };
        }
        kits.push(c.ns.ir.add_kit(kit));
    }
    // a missing kit leaves a null entry, but always with a recorded error
    c.kits = kits;
    c.quit_if_errors()?;
    Ok(sys_kit)
}

impl CompilerStep for InitImageCompile<'_> {
    fn run(&mut self) -> CResult<()> {
        self.c.log.debug("  InitImageCompile");
        self.init_image()?;
        let xml = self.xml.clone();
        self.sys_kit = init_kits(self.c, &xml)?;
        self.init_resume()
    }
}
