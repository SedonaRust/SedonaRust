//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   15 Feb 07  Brian Frank  Creation
//

//! Port of `sedonac.Compiler`: the compiler state and the pipelines.

use crate::ast::KitDefId;
use crate::compiler_exception::{CResult, CompilerError, CompilerException};
use crate::compiler_log::CompilerLog;
use crate::compiler_step::CompilerStep;
use crate::ir::{IrFlat, IrKitId, IrSlotId};
use crate::location::Location;
use crate::namespace::Namespace;
use crate::platform::PlatformDef;
use crate::scode::SCodeImage;
use crate::source_file::SourceFile;
use crate::steps;
use crate::translate::Translation;
use sedona::manifest::KitManifest;
use sedona::util::{Exception, Version};
use sedona::xml::{XElem, XException, XParser};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// The Java class of a real `sedona.xml.XException` (as opposed to an I/O exception the
/// Rust parser reports through the same type).
const XEXCEPTION_CLASS: &str = "sedona.xml.XException";

/// Main command line entry point for the Sedona compiler: the state shared by all steps
/// of a pipeline.
pub struct Compiler {
    // all pipelines
    /// env -v
    pub log: Rc<CompilerLog>,
    /// env -doc
    pub doc: bool,
    /// env -md
    pub md: bool,
    /// env `<input>` (the canonical input file once `compile` has started)
    pub input: Option<PathBuf>,
    /// env -layout
    pub dump_layout: bool,
    /// env -kitVersion
    pub kit_version: Option<Version>,
    /// env -outDir
    pub out_dir: Option<PathBuf>,
    /// env -noOptimize
    pub optimize: bool,
    /// env -www
    pub www: bool,
    /// env -noChecksum
    pub nochk: bool,
    /// env -stageSim
    pub sim: bool,
    /// ctor; also owns every arena (see `DESIGN.md`)
    pub ns: Namespace,
    /// compile(File)
    pub xml: Option<XElem>,
    /// err(); shared with spawned compilers like the Java `ArrayList`
    pub errors: Rc<RefCell<Vec<CompilerException>>>,
    /// warn(); shared with spawned compilers like the Java `ArrayList`
    pub warnings: Rc<RefCell<Vec<String>>>,

    // compile kit pipeline
    /// InitKitCompile
    pub ast: Option<KitDefId>,
    /// InitKitCompile
    pub source_files: Vec<SourceFile>,
    /// InitKitCompile (declared but unused in the original)
    pub test_only: Vec<bool>,
    /// Assemble
    pub ir: Option<IrKitId>,
    /// BuildManifest
    pub manifest: Option<KitManifest>,

    // compile scode pipeline
    /// InitImageCompile/ReadKits (`ResolveDepends` in the kit pipeline)
    pub kits: Vec<IrKitId>,
    /// InitImageCompile/Generate
    pub image: Option<SCodeImage>,
    /// OrderIrTypes/ResolveIR
    pub flat: Option<IrFlat>,
    /// FindTestCases
    pub test_methods: Vec<IrSlotId>,
    /// LayoutFields
    pub data_size: i32,

    // stage natives
    /// InitStageNatives
    pub platform: Option<PlatformDef>,

    // translate to C pipeline
    /// InitTranslate
    pub translation: Option<Translation>,
}

impl Compiler {
    /// `new Compiler()`
    pub fn new() -> Compiler {
        Compiler::with_log(Rc::new(CompilerLog::new()))
    }

    /// `new Compiler()` with a given log (tests capture the output this way).
    pub fn with_log(log: Rc<CompilerLog>) -> Compiler {
        Compiler {
            log,
            doc: false,
            md: false,
            input: None,
            dump_layout: false,
            kit_version: None,
            out_dir: None,
            optimize: true,
            www: false,
            nochk: false,
            sim: false,
            ns: Namespace::new(),
            xml: None,
            errors: Rc::new(RefCell::new(Vec::new())),
            warnings: Rc::new(RefCell::new(Vec::new())),
            ast: None,
            source_files: Vec::new(),
            test_only: Vec::new(),
            ir: None,
            manifest: None,
            kits: Vec::new(),
            image: None,
            flat: None,
            test_methods: Vec::new(),
            data_size: 0,
            platform: None,
            translation: None,
        }
    }

    ////////////////////////////////////////////////////////////////
    // Pipelines
    ////////////////////////////////////////////////////////////////

    /// Given an input file figure out which pipeline to run.
    pub fn compile(&mut self, f: &Path) -> CResult<()> {
        // check that input file exists; `new Location(input)` reads the field, which is
        // still null here, so the location prints as "Unknown"
        if !f.exists() {
            let loc = Location::from_file(self.input.as_deref());
            return Err(self.err_loc("Input file does not exist", Some(loc)).into());
        }

        // if directory, then look for kit.xml
        let mut f = f.to_path_buf();
        if f.is_dir() {
            let dir = f.clone();
            f = dir.join("kit.xml");
            if !f.exists() {
                f = dir.join("dir.xml");
            }
            if !f.exists() || f.is_dir() {
                return Err(self.err_loc("Invalid input directory", Some(Location::from_file(Some(&dir)))).into());
            }
        }

        // save to field and attempt to normalize
        self.input = Some(std::fs::canonicalize(&f).unwrap_or_else(|_| f.clone()));

        // if file ends with ".sab" then convert to XML .sax file
        let name = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if name.ends_with(".sab") {
            return self.app_binary_to_xml();
        }

        // parse xml
        let parsed = XParser::from_file(&f).and_then(|mut p| p.parse());
        let xml = match parsed {
            Ok(xml) => xml,
            Err(e) if e.class == XEXCEPTION_CLASS => return Err(self.err_x(&e)),
            Err(e) => {
                let cause = e.to_java_string();
                return Err(self.err_loc_cause("Cannot parse XML input file", Some(Location::from_file(Some(&f))), &cause).into());
            }
        };

        // check for compile pipelines
        let root_elem = xml.name().to_string();
        let loc = Location::from_xelem(&xml);
        self.xml = Some(xml);
        match root_elem.as_str() {
            "sedonaKit" => self.compile_kit(),
            "sedonaCode" => self.compile_image(),
            "sedonaDir" => self.compile_dir(),
            "sedonaTranslate" => self.translate(),
            "sedonaPlatform" => self.stage_platform(),
            "sedonaApp" => self.app_xml_to_binary(),
            "toc" => self.compile_docs(),
            _ => Err(self.err_loc(&format!("Unknown XML input file type <{}>", root_elem), Some(loc)).into()),
        }
    }

    /// Run the pipeline to compile a directory of Sedona
    /// source files into a kit file containing the IR.
    pub fn compile_kit(&mut self) -> CResult<()> {
        steps::InitKitCompile::new(self).run()?;
        steps::ResolveDepends::new(self).run()?;
        steps::ResolveIncludes::new(self).run()?;
        steps::OrderIrTypes::new(self).run()?;
        steps::ResolveIR::new(self).run()?;
        steps::Parse::new(self).run()?;
        steps::MountAstIntoNamespace::new(self).run()?;
        steps::ResolveTypes::new(self).run()?;
        steps::OrderAstTypes::new(self).run()?;
        steps::Inherit::new(self).run()?;
        steps::InstanceInit::new(self).run()?;
        steps::Normalize::new(self).run()?;
        steps::ResolveExpr::new(self).run()?;
        steps::ConstFolding::new(self).run()?;
        steps::ResolveFacets::new(self).run()?;
        steps::CheckErrors::new(self).run()?;
        steps::NormalizeExpr::new(self).run()?;
        steps::ResolveNatives::new(self).run()?;
        steps::StaticAnalysis::new(self).run()?;
        steps::Assemble::new(self).run()?;
        steps::FieldLayout::new(self).run()?;
        steps::BuildManifest::new(self).run()?;
        steps::OptimizeIr::new(self).run()?;
        steps::WriteKit::new(self).run()?;
        steps::WriteDoc::new(self).run()?;
        steps::WriteMd::new(self).run()?;
        Ok(())
    }

    /// Run the pipeline to compile a set of kits into a scode image.
    pub fn compile_image(&mut self) -> CResult<()> {
        steps::InitImageCompile::new(self).run()?;
        steps::ReadKits::new(self).run()?;
        steps::FilterTestClasses::new(self).run()?;
        steps::OrderIrTypes::new(self).run()?;
        steps::ResolveIR::new(self).run()?;
        steps::Inherit::new(self).run()?;
        steps::AssignSlotIds::new(self).run()?;
        steps::OrderStaticInits::new(self).run()?;
        steps::FieldLayout::new(self).run()?;
        steps::VTableLayout::new(self).run()?;
        steps::InlineConsts::new(self).run()?;
        steps::FindTestCases::new(self).run()?;
        steps::Generate::new(self).run()?;
        steps::WriteImage::new(self).run()?;
        Ok(())
    }

    /// Run the pipeline to compile a directory of compiler targets.
    pub fn compile_dir(&mut self) -> CResult<()> {
        steps::CompileDir::new(self).run()
    }

    /// Run the pipeline to stage the VM and native source
    /// code for a specific platform port.
    pub fn stage_platform(&mut self) -> CResult<()> {
        steps::InitStagePlatform::new(self).run()?;
        steps::ReadKits::new(self).run()?;
        steps::StageNatives::new(self).run()?;
        steps::GenNativeTable::new(self).run()?;
        steps::StagePlatform::new(self).run()?;
        Ok(())
    }

    /// Run the pipeline to compile a set of kits into Java or C code.
    pub fn translate(&mut self) -> CResult<()> {
        Err(CompilerError::Java(Exception::runtime("translate not supported yet")))
    }

    /// Translate an application file from XML format to binary format.
    pub fn app_xml_to_binary(&mut self) -> CResult<()> {
        steps::ConvertAppFile::new(self).run()
    }

    /// Translate an application file from binary format to XML format.
    pub fn app_binary_to_xml(&mut self) -> CResult<()> {
        steps::ConvertAppFile::new(self).run()
    }

    /// Compile the HTML documentation.
    pub fn compile_docs(&mut self) -> CResult<()> {
        steps::TableOfContents::new(self).run()?;
        if self.doc {
            steps::CheckHtmlLinks::new(self).run()?;
        }
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // Errors
    ////////////////////////////////////////////////////////////////

    /// Return list of accumulated errors.
    pub fn errors(&self) -> Vec<CompilerException> {
        self.errors.borrow().clone()
    }

    /// Number of warnings so far (`warnings.size()`).
    pub fn num_warnings(&self) -> usize {
        self.warnings.borrow().len()
    }

    /// If there are any acumulated errors, then throw
    /// the first one to end the compiler pipeline.
    pub fn quit_if_errors(&self) -> CResult<()> {
        match self.errors.borrow().first() {
            Some(e) => Err(CompilerError::Compiler(e.clone())),
            None => Ok(()),
        }
    }

    /// Log all the accumulated errors to the log instance.
    /// Return number of errors.
    pub fn log_errors(&self) -> usize {
        let errors = self.errors();
        for e in &errors {
            self.log.error_exception(e);
        }
        errors.len()
    }

    /// `err(String msg)`: create and log a CompilerException.
    pub fn err(&mut self, msg: &str) -> CompilerException {
        self.err_exception(CompilerException::new(msg, None))
    }

    /// `err(String msg, Location loc)`
    pub fn err_loc(&mut self, msg: &str, loc: Option<Location>) -> CompilerException {
        self.err_exception(CompilerException::new(msg, loc))
    }

    /// `err(String msg, String loc)`
    pub fn err_str(&mut self, msg: &str, loc: &str) -> CompilerException {
        self.err_exception(CompilerException::new(msg, Some(Location::from_string(loc))))
    }

    /// `CompilerSupport.err(String msg, File loc)`: `String.valueOf(loc)` is the path as
    /// given (not absolute), or "null".
    pub fn err_file(&mut self, msg: &str, loc: Option<&Path>) -> CompilerException {
        let s = match loc {
            Some(p) => p.to_string_lossy().into_owned(),
            None => "null".to_string(),
        };
        self.err_str(msg, &s)
    }

    /// `err(String msg, Location loc, Throwable e)`.  The original passes `null` instead of
    /// `loc` to the exception, so the location is dropped; kept.  `cause` is the throwable's
    /// `toString()`.
    pub fn err_loc_cause(&mut self, msg: &str, loc: Option<Location>, cause: &str) -> CompilerException {
        let _ = loc;
        self.err_exception(CompilerException::with_cause(msg, None, Some(cause.to_string())))
    }

    /// `err(String msg, String loc, Throwable e)`
    pub fn err_str_cause(&mut self, msg: &str, loc: &str, cause: &str) -> CompilerException {
        self.err_exception(CompilerException::with_cause(msg, Some(Location::from_string(loc)), Some(cause.to_string())))
    }

    /// `err(CompilerException err)`: add an error to the errors list and return it.
    pub fn err_exception(&mut self, err: CompilerException) -> CompilerException {
        self.errors.borrow_mut().push(err.clone());
        err
    }

    /// `throw err(XException)`: record the converted error and return it as thrown.  An
    /// `XException` without a location makes the original throw a `NullPointerException`
    /// (nothing recorded); that is returned instead.
    pub fn err_x(&mut self, err: &XException) -> CompilerError {
        match CompilerException::from_xexception(err) {
            Ok(e) => CompilerError::Compiler(self.err_exception(e)),
            Err(npe) => CompilerError::Java(npe),
        }
    }

    /// `warn(String msg)`
    pub fn warn(&mut self, msg: &str) {
        self.log.warn(&format!("[WARNING] {}", msg));
        self.warnings.borrow_mut().push(msg.to_string());
    }

    /// `warn(String msg, Location loc)`
    pub fn warn_loc(&mut self, msg: &str, loc: Option<&Location>) {
        match loc {
            Some(loc) => self.warn(&format!("{}: {}", loc, msg)),
            None => self.warn(msg),
        }
    }

    /// Create a new fresh compiler instance which
    /// inherits all the environment configuration (and shares the log, error and warning
    /// lists).
    pub fn spawn(&self) -> Compiler {
        let mut c = Compiler::with_log(Rc::clone(&self.log));
        c.doc = self.doc;
        c.md = self.md;
        c.dump_layout = self.dump_layout;
        c.errors = Rc::clone(&self.errors);
        c.warnings = Rc::clone(&self.warnings);
        c.out_dir = self.out_dir.clone();
        c.kit_version = self.kit_version.clone();
        c.optimize = self.optimize;
        c.www = self.www;
        c
    }
}

impl Default for Compiler {
    fn default() -> Self {
        Compiler::new()
    }
}
