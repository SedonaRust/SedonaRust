//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   2 Apr 07  Brian Frank  Creation
//

//! Port of `sedonac.steps.InitStagePlatform`.
//!
//! Extends `InitImageCompile` in Java: reuse [`super::init_image_compile`].  Of the base
//! class only the constructor's fields (`xmlFile`, `xmlDir`, `xml`) are used.

use crate::compiler::Compiler;
use crate::compiler_exception::{CResult, CompilerError};
use crate::compiler_log::CompilerLog;
use crate::compiler_step::{CompilerStep, StepState};
use crate::ir::IrKit;
use crate::location::Location;
use crate::platform::PlatformDef;
use crate::util::VarResolver;
use sedona::kit::KitDb;
use sedona::util::{file_util, vendor_util, Exception};
use sedona::xml::{XContent, XElem, XException, XParser};
use std::path::{Path, PathBuf};

/// InitStagePlatform uses the platform definition to load the kits
pub struct InitStagePlatform<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
    pub xml_file: PathBuf,
    pub xml_dir: PathBuf,
    pub xml: XElem,
}

/// What a `throw` inside `parseCompile`'s `try { ... } catch (Exception e)` turns into.
enum Thrown {
    /// any exception: the outer catch records `err(e.getMessage())` and throws it
    Msg(String),
}

impl<'a> InitStagePlatform<'a> {
    pub fn new(c: &'a mut Compiler) -> InitStagePlatform<'a> {
        let xml_file = c.input.clone().unwrap_or_else(|| crate::namespace::throw("java.lang.NullPointerException", "compiler.input"));
        let xml_dir = xml_file.parent().map(Path::to_path_buf).unwrap_or_default();
        let xml = c.xml.clone().unwrap_or_else(|| crate::namespace::throw("java.lang.NullPointerException", "compiler.xml"));
        InitStagePlatform { c, step: StepState::default(), xml_file, xml_dir, xml }
    }

    fn run_inner(&mut self) -> Result<(), Flow> {
        let name = self.xml_file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        self.c.log.info(&format!("  InitStagePlatform [{}]", name));

        // check args
        if self.c.out_dir.is_none() {
            let e = self.c.err_loc("Must specify target directory via -outDir", Some(Location::from_string("compiler args")));
            return Err(Flow::Err(e.into()));
        }

        // create staging directories
        self.make_stage_dirs();

        let plat = self.parse_platform_def()?;
        let native_kits = plat.native_kits.clone();
        self.c.platform = Some(plat);

        // initialize kits
        let loc = Location::from_xelem(&self.xml);
        let mut kits = Vec::with_capacity(native_kits.len());
        for depend in &native_kits {
            let kit_file = KitDb::global().match_best(depend).map_err(|e| Flow::Err(e.into()))?;
            let kit_file = match kit_file {
                Some(f) => f,
                None => {
                    self.c.err_loc(&format!("Missing kit dependency '{}'", depend), Some(loc.clone()));
                    continue;
                }
            };
            kits.push(self.c.ns.ir.add_kit(IrKit::from_file(Some(loc.clone()), kit_file)));
        }
        // a missing kit leaves a null entry, but always with a recorded error
        self.c.kits = kits;
        self.c.quit_if_errors().map_err(Flow::Err)?;
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // Make Dirs
    ////////////////////////////////////////////////////////////////

    fn make_stage_dirs(&mut self) {
        let out_dir = self.c.out_dir.clone().expect("outDir");

        // nuke it first to get a clean slate
        if delete(&out_dir, &self.c.log).is_err() {
            self.c.err_loc("Cannot delete stage dir", Some(Location::from_file(Some(&out_dir))));
        }

        // create stage directories
        // <stageDir>/.par/
        //              +- /svm
        //
        // makes all directories in the path
        let dir = out_dir.join(".par").join("svm");
        if mkdir(&dir, &self.c.log).is_err() {
            self.c.err_loc("Cannot make stage dir", Some(Location::from_file(Some(&dir))));
        }
    }

    ////////////////////////////////////////////////////////////////
    // PlatformDef
    ////////////////////////////////////////////////////////////////

    fn parse_platform_def(&mut self) -> Result<PlatformDef, Flow> {
        let xml = self.xml.clone();
        let mut plat = PlatformDef {
            vendor: Some(xml.get("vendor").map_err(Flow::X)?.to_string()),
            id_pattern: xml.get_opt("id").map(|s| s.to_string()),
            ..PlatformDef::default()
        };

        let compile = xml.elem_required("compile").map_err(Flow::X)?.clone();
        self.parse_compile(&mut plat, &compile)?;
        let mut includes: Vec<XElem> = xml.elems_named("manifestInclude").into_iter().cloned().collect();
        self.parse_manifest_includes(&mut plat, &mut includes)?;

        self.check_vendor(&plat)?;
        Ok(plat)
    }

    fn parse_compile(&mut self, plat: &mut PlatformDef, xml: &XElem) -> Result<(), Flow> {
        let vars = VarResolver::new();
        plat.ref_size = xml.geti("refSize").map_err(Flow::X)?;
        plat.block_size = xml.geti("blockSize").map_err(Flow::X)?;
        plat.endian = Some(xml.get("endian").map_err(Flow::X)?.to_string());
        plat.arm_double = xml.getb_or("armDouble", plat.arm_double).map_err(Flow::X)?;
        plat.debug = xml.getb_or("debug", plat.debug).map_err(Flow::X)?;
        plat.test = xml.getb_or("test", plat.test).map_err(Flow::X)?;
        plat.embed_manifest = xml.getb_or("embedManifest", false).map_err(Flow::X)?;

        let mut kits = Vec::new();
        for x in xml.elems_named("nativeKit") {
            kits.push(x.get_depend("depend").map_err(Flow::X)?);
        }
        plat.native_kits = kits;

        let x = xml.elems_named("nativeSource");
        let mut files: Vec<String> = Vec::with_capacity(x.len());
        match self.native_sources(&vars, xml, &x, &mut files) {
            Ok(true) => {}
            // warn(...); return;
            Ok(false) => return Ok(()),
            Err(Thrown::Msg(msg)) => return Err(Flow::Err(self.c.err(&msg).into())),
        }
        plat.native_files = files;
        plat.native_files_set = true;

        let x = xml.elems_named("nativePatch");
        let mut slots = Vec::with_capacity(x.len());
        for e in &x {
            match e.get("qname") {
                Ok(q) => slots.push(q.to_string()),
                Err(e) => return Err(Flow::Err(self.c.err(&e.msg).into())),
            }
        }
        plat.native_patches = slots;

        // Sanity checks.
        let endian = plat.endian.as_deref().unwrap_or("");
        if endian != "big" && endian != "little" {
            return Err(Flow::X(XException::new("compile.endian must be 'big' or 'little'", Some(xml.location()))));
        }

        if plat.native_kits.is_empty() {
            return Err(Flow::X(XException::new("no compile.nativeKit elements defined", Some(xml.location()))));
        }

        if !xml.elems_named("include").is_empty() {
            return Err(Flow::X(XException::new("<include> is no longer supported.", Some(xml.location()))));
        }
        Ok(())
    }

    /// The `try` block over the `<nativeSource>` elements.  `Ok(false)` is the early
    /// `return` after a "Source path not found" warning.
    fn native_sources(&mut self, vars: &VarResolver, xml: &XElem, x: &[&XElem], files: &mut Vec<String>) -> Result<bool, Thrown> {
        let home = sedona::env::home().to_path_buf();
        for e in x {
            // MUST have either 'path' or 'file' attribute
            match e.get("path") {
                Ok(path) => {
                    let dpath = vars.resolve(path).map_err(|e| Thrown::Msg(e.message().to_string()))?;

                    if !dpath.starts_with('/') {
                        let msg = format!("Paths must start with / and be relative to sedona home: {}", dpath);
                        self.c.err(&msg);
                        return Err(Thrown::Msg(msg));
                    }

                    let dir = file_util::child(&home, &dpath[1..]);
                    if !dir.exists() || !dir.is_dir() {
                        self.c.warn(&format!("Source path not found '{}'", dir.display()));
                        return Ok(false);
                    }

                    let dfiles = list_files(&dir).map_err(|e| Thrown::Msg(e.message().to_string()))?;
                    self.c.log.debug(&format!("    Copy '{}' [{} files]", dir.display(), dfiles.len()));

                    // Currently, it's a fatal error to list an empty directory
                    if dfiles.is_empty() {
                        let msg = format!("No files found in directory {}", dir.display());
                        self.c.err_loc(&msg, Some(Location::from_xelem(xml)));
                        return Err(Thrown::Msg(msg));
                    }

                    for ff in dfiles {
                        if ff.is_dir() {
                            continue;
                        }
                        files.push(ff.to_string_lossy().into_owned());
                    }
                }
                Err(_) => {
                    let file = e.get("file").map_err(|e| Thrown::Msg(e.msg.clone()))?;
                    let fpath = vars.resolve(file).map_err(|e| Thrown::Msg(e.message().to_string()))?;

                    if !fpath.starts_with('/') {
                        let msg = format!("Paths must start with / and be relative to sedona home: {}", fpath);
                        self.c.err(&msg);
                        return Err(Thrown::Msg(msg));
                    }

                    let ff = file_util::child(&home, &fpath[1..]);
                    if !ff.exists() {
                        self.c.warn(&format!("Source path not found '{}'", ff.display()));
                        return Ok(false);
                    }

                    files.push(ff.to_string_lossy().into_owned());
                }
            }
        }
        Ok(true)
    }

    fn parse_manifest_includes(&mut self, plat: &mut PlatformDef, includes: &mut [XElem]) -> Result<(), Flow> {
        let mut include_elements = Vec::new();
        for inc in includes.iter_mut() {
            if let Some(path) = inc.get_opt("path").map(|s| s.to_string()) {
                include_elements.push(self.resolve_manifest_include(&path)?);
            }

            // children are moved out of the include element
            let mut i = 0;
            while i < inc.content_size() {
                if matches!(inc.content(i), XContent::Elem(_)) {
                    if let XContent::Elem(child) = inc.remove_content_at(i) {
                        include_elements.push(child);
                    }
                } else {
                    i += 1;
                }
            }
        }
        plat.manifest_includes = include_elements;
        Ok(())
    }

    fn resolve_manifest_include(&mut self, path: &str) -> Result<XElem, Flow> {
        let loc = Location::from_file(Some(&self.xml_file));
        let include = if !path.starts_with('/') {
            file_util::child(&self.xml_dir, path)
        } else {
            file_util::child(sedona::env::home(), &path[1..])
        };

        match XParser::from_file(&include).and_then(|mut p| p.parse()) {
            Ok(x) => Ok(x),
            Err(e) => {
                let e = self.c.err_loc_cause(&format!("Could not include '{}'", path), Some(loc), &e.to_java_string());
                Err(Flow::Err(e.into()))
            }
        }
    }

    fn check_vendor(&mut self, plat: &PlatformDef) -> Result<(), Flow> {
        let loc = Location::from_file(Some(&self.xml_file));
        let vendor = plat.vendor.clone().unwrap_or_default();
        let r = vendor_util::check_vendor_name(&vendor).and_then(|_| vendor_util::check_platform_prefix(&vendor, plat.id_pattern.as_deref()));
        if let Err(e) = r {
            return Err(Flow::Err(self.c.err_loc(e.message(), Some(loc)).into()));
        }
        Ok(())
    }
}

/// How `run`'s body ends abnormally: a thrown compiler error, or an `XException` that
/// `run`'s `catch (XException e)` turns into `throw err(e)`.
enum Flow {
    Err(CompilerError),
    X(XException),
}

impl CompilerStep for InitStagePlatform<'_> {
    fn run(&mut self) -> CResult<()> {
        match self.run_inner() {
            Ok(()) => Ok(()),
            Err(Flow::Err(e)) => Err(e),
            Err(Flow::X(e)) => Err(self.c.err_x(&e)),
        }
    }
}

/// `File.listFiles()`: the directory's entries in file system order.
pub(crate) fn list_files(dir: &Path) -> Result<Vec<PathBuf>, Exception> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        out.push(dir.join(entry?.file_name()));
    }
    Ok(out)
}

/// `FileUtil.delete(file, log)` with the compiler log.
pub(crate) fn delete(file: &Path, log: &CompilerLog) -> Result<(), Exception> {
    if !file.exists() {
        return Ok(());
    }
    log.debug(&format!("    Delete [{}]", file.display()));
    if file.is_dir() {
        for kid in list_files(file)? {
            delete(&kid, log)?;
        }
    }
    let is_link = std::fs::symlink_metadata(file).map(|m| m.file_type().is_symlink()).unwrap_or(false);
    let removed = if file.is_dir() && !is_link { std::fs::remove_dir(file) } else { std::fs::remove_file(file) };
    if removed.is_err() {
        return Err(Exception::io(format!("Cannot delete: {}", file.display())));
    }
    Ok(())
}

/// `FileUtil.mkdir(dir, log)` with the compiler log.
pub(crate) fn mkdir(dir: &Path, log: &CompilerLog) -> Result<(), Exception> {
    if dir.exists() && dir.is_dir() {
        return Ok(());
    }
    log.debug(&format!("    MakeDir [{}]", dir.display()));
    if std::fs::create_dir_all(dir).is_err() {
        return Err(Exception::io(format!("Cannot make directory: {}", dir.display())));
    }
    Ok(())
}
