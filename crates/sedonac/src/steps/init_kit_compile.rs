//
// Copyright (c) 2006 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   4 Mar 07  Brian Frank  Creation
//

//! Port of `sedonac.steps.InitKitCompile`.
//!
//! The original wraps `run` in `catch (XException e) { throw err(e); }`; nothing happens
//! between a throw and that catch, so each `XException` is converted with `err_x` where
//! it is thrown.

use crate::ast::{DependDef, IncludeDef, KitDef, NativeDef};
use crate::compiler::Compiler;
use crate::compiler_exception::{CResult, CompilerError};
use crate::compiler_step::{CompilerStep, StepState};
use crate::location::Location;
use crate::namespace::NativeId;
use crate::source_file::SourceFile;
use crate::util::VarResolver;
use sedona::util::{vendor_util, Version};
use sedona::xml::{XElem, XException};
use sedona::Depend;
use std::path::PathBuf;

/// InitKitCompile initializes the compiler to run the pipeline
/// which compiles a directory of source files into a kit.
pub struct InitKitCompile<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
    kit_file: PathBuf,
    xml: XElem,
}

impl<'a> InitKitCompile<'a> {
    pub fn new(c: &'a mut Compiler) -> InitKitCompile<'a> {
        let kit_file = c.input.clone().unwrap_or_else(|| crate::namespace::throw("java.lang.NullPointerException", "compiler.input"));
        let xml = c.xml.clone().unwrap_or_else(|| crate::namespace::throw("java.lang.NullPointerException", "compiler.xml"));
        InitKitCompile { c, step: StepState::default(), kit_file, xml }
    }

    /// `kitFile.getParentFile()`
    fn kit_dir(&self) -> PathBuf {
        self.kit_file.parent().map(|p| p.to_path_buf()).unwrap_or_default()
    }

    /// `throw err(XException)`
    fn x(&mut self, e: XException) -> CompilerError {
        self.c.err_x(&e)
    }

    /// `validateNames()`.
    ///
    /// Locale: the original lowercases with `String.toLowerCase()`, which uses the JVM's
    /// default locale; under a Turkish or Azeri locale `I` lowercases to a dotless `ı`, so
    /// e.g. a kit named `Info` fails the `[a-z0-9_]` check (and the vendor prefix check can
    /// change too).  The port deliberately lowercases locale-independently (Rust's
    /// `to_lowercase`, the same as Java's `Locale.ROOT` / `en_US` result), which is what the
    /// original produces under every other locale; the differential data is recorded with
    /// `-Duser.language=en -Duser.country=US`.
    fn validate_names(&mut self) -> CResult<()> {
        let ast = self.c.ast.unwrap_or_else(|| crate::namespace::throw("java.lang.NullPointerException", "compiler.ast"));
        let loc = Location::from_file(Some(&self.kit_file));
        let name = self.c.ns.ast.kit(ast).name.clone();
        let vendor = self.c.ns.ast.kit(ast).vendor.clone();

        // if vendor is Tridium we don't enforce kit/vendor name
        // rule since Tridium is the vendor of the core kits
        // since Tridium seems stop development of sedona, the community starts to
        // take it over now
        if vendor != "Tridium" && vendor != "Community" {
            if let Err(e) = vendor_util::check_vendor_name(&vendor) {
                return Err(self.c.err_loc(e.message(), Some(loc)).into());
            }

            // we require that the kit name starts with the vendor name
            // to ensure a sane strategy for allowing vendor's to post
            // manifests to the sedonadev.org website
            if !name.to_lowercase().starts_with(&vendor.to_lowercase()) {
                let msg = format!("Kit name '{}' must be prefixed with vendor name '{}'", name, vendor);
                return Err(self.c.err_loc(&msg, Some(loc)).into());
            }
        }

        // kit name can only contain alphanumeric or '_' characters
        let lower = name.to_lowercase();
        for c in lower.encode_utf16() {
            if (u16::from(b'a')..=u16::from(b'z')).contains(&c) {
                continue;
            }
            if (u16::from(b'0')..=u16::from(b'9')).contains(&c) {
                continue;
            }
            if c == u16::from(b'_') {
                continue;
            }
            return Err(self.c.err(&format!("Invalid kit name '{}'. Valid characters: [a-zA-Z0-9_]", name)).into());
        }
        Ok(())
    }

    fn parse_kit_def(&mut self) -> CResult<()> {
        let xml = self.xml.clone();
        let mut kit = KitDef::new(Location::from_file(Some(&self.kit_file)));

        // root attributes
        kit.name = xml.get("name").map_err(|e| self.x(e))?.to_string();
        kit.vendor = xml.get("vendor").map_err(|e| self.x(e))?.to_string();
        kit.description = xml.get("description").map_err(|e| self.x(e))?.to_string();
        kit.include_source = xml.getb_or("includeSource", false).map_err(|e| self.x(e))?;
        kit.doc = xml.getb_or("doc", false).map_err(|e| self.x(e))?;

        // kit version is defined as follows
        //   1) if command line -kitVersion
        //   2) if defined by kit.xml
        //   3) sedona.properties "buildVersion"
        let mut ver = self.c.kit_version.clone();
        if ver.is_none() {
            if let Some(ver_attr) = xml.get_opt("version") {
                let parsed = VarResolver::new().resolve(ver_attr).and_then(|s| Version::parse(&s));
                match parsed {
                    Ok(v) => ver = Some(v),
                    // IllegalArgumentException (NumberFormatException is one) from new Version
                    Err(e) if e.class == "java.lang.IllegalArgumentException" || e.class == "java.lang.NumberFormatException" => {
                        let msg = format!("Invalid attr version = '{}'", ver_attr);
                        return Err(self.x(XException::new(msg, Some(xml.location()))));
                    }
                    Err(_) => {
                        let msg = format!("Could not resolve variable version = '{}'", ver_attr);
                        return Err(self.x(XException::new(msg, Some(xml.location()))));
                    }
                }
            }
        }
        if ver.is_none() {
            ver = Version::parse_opt(sedona::env::get_property("buildVersion"))?;
        }
        if ver.is_none() {
            return Err(self.c.err_loc("Kit version isn't defined", Some(kit.loc.clone())).into());
        }
        kit.version = ver;

        // depends element
        self.parse_depends(&mut kit, &xml.elems_named("depend"))?;

        // includes element
        self.parse_includes(&mut kit, &xml.elems_named("include"))?;

        // natives element
        self.parse_natives(&mut kit, &xml.elems_named("native"))?;

        self.c.ast = Some(self.c.ns.ast.add_kit(kit));
        Ok(())
    }

    fn parse_depends(&mut self, kit: &mut KitDef, xdepends: &[&XElem]) -> CResult<()> {
        // depend elements
        let mut depends = Vec::with_capacity(xdepends.len());
        for x in xdepends {
            let depend = x.get_depend("on").map_err(|e| self.x(e))?;
            depends.push(DependDef::new(Location::from_xelem(x), depend));
        }
        kit.depends = depends;

        // check depend on sys
        let on_sys = kit.name == "sys" || kit.depends.iter().any(|d| d.depend.name() == "sys");
        if !on_sys {
            self.c.err_loc("Must declare dependency on 'sys'", Some(Location::from_xelem(&self.xml)));
        }
        Ok(())
    }

    fn parse_includes(&mut self, kit: &mut KitDef, xincludes: &[&XElem]) -> CResult<()> {
        let depends: Vec<String> = kit.depends.iter().map(|d| d.depend.name().to_string()).collect();

        // include elements
        let mut seen: Vec<Depend> = Vec::new();
        let mut includes = Vec::with_capacity(xincludes.len());
        for xinclude in xincludes {
            let file = self.xml.location().file;
            let xinclude_loc = Location::with_line(file.as_deref(), xinclude.line());
            let depend = xinclude.get_depend("from").map_err(|e| self.x(e))?;
            let mut include = IncludeDef::new(Location::from_xelem(xinclude), depend);

            if depends.iter().any(|d| d == include.depend.name()) {
                let msg = format!("Cannot include and depend on the same kit: '{}'", include.depend.name());
                self.c.err_loc(&msg, Some(xinclude_loc.clone()));
            }
            // HashSet.add: Depend equality is by toString
            if seen.iter().any(|d| d.to_string() == include.depend.to_string()) {
                let msg = format!("Duplicate <include> directive for kit: '{}'", include.depend);
                self.c.err_loc(&msg, Some(xinclude_loc));
            } else {
                seen.push(include.depend.clone());
            }

            // Store the types that we want to include.
            for xtype in xinclude.elems_named("type") {
                let name = xtype.get("name").map_err(|e| self.x(e))?;
                include.type_to_source.put(name, None);
            }
            includes.push(include);
        }
        kit.includes = includes;
        Ok(())
    }

    fn parse_natives(&mut self, kit: &mut KitDef, xnatives: &[&XElem]) -> CResult<()> {
        // native elements
        let mut acc = Vec::new();
        for x in xnatives {
            let qname = x.get("qname").map_err(|e| self.x(e))?.to_string();
            let idstr = x.get("id").map_err(|e| self.x(e))?;
            let id = match NativeId::parse(Some(Location::from_xelem(x)), idstr) {
                Some(id) => id,
                None => return Err(self.x(XException::new("Invalid id format", Some(x.location())))),
            };
            acc.push(NativeDef::new(Location::from_xelem(x), qname, id));
        }
        kit.natives = acc;
        Ok(())
    }

    fn find_source_files(&mut self) -> CResult<()> {
        // find source elements
        let xml = self.xml.clone();
        let sources = xml.elems_named("source");
        if sources.is_empty() {
            return Err(self.c.err_loc("Must specify at least one <source> element", Some(Location::from_xelem(&xml))).into());
        }

        // map each source element to a directory
        let mut acc = Vec::new();
        for s in &sources {
            self.find_source_files_in(&mut acc, s)?;
        }
        self.c.source_files = acc;

        // if verbose dump source files
        if self.c.log.is_debug() {
            for sf in &self.c.source_files {
                self.c.log.debug(&format!("    {}", sf));
            }
        }
        Ok(())
    }

    fn find_source_files_in(&mut self, acc: &mut Vec<SourceFile>, xml: &XElem) -> CResult<()> {
        let dir_name = xml.get("dir").map_err(|e| self.x(e))?.to_string();
        let kit_dir = self.kit_dir();
        // new File(parent, child) appends the child even when it starts with a separator
        let dir = kit_dir.join(dir_name.trim_start_matches('/'));
        if !dir.is_dir() {
            let msg = format!("Unknown source directory '{}'", dir_name);
            return Err(self.c.err_loc(&msg, Some(Location::from_xelem(xml))).into());
        }

        // source must be sub-directory of directory kit.xml is in (an IOException while
        // canonicalizing is silently ignored)
        if let (Ok(d), Ok(k)) = (std::fs::canonicalize(&dir), std::fs::canonicalize(&kit_dir)) {
            // String.startsWith on the paths
            if !d.to_string_lossy().starts_with(k.to_string_lossy().as_ref()) {
                let msg = format!("Source directory must be a sub-directory of {}", kit_dir.display());
                return Err(self.c.err_loc(&msg, Some(Location::from_xelem(xml))).into());
            }
        }

        let test_only = self.is_testonly(xml);

        let list = match std::fs::read_dir(&dir) {
            Ok(l) => l,
            // File.listFiles() returns null: `list.length` throws a NullPointerException
            // (the message is the JVM's helpful NPE text; `list` is local 6)
            Err(_) => crate::namespace::throw(
                "java.lang.NullPointerException",
                "Cannot read the array length because \"<local6>\" is null",
            ),
        };
        for entry in list {
            let f = match entry {
                Ok(e) => e.path(),
                Err(_) => continue,
            };
            let name = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if name.ends_with(".sedona") {
                match java_canonical_file(&f) {
                    Ok(file) => acc.push(SourceFile { file, test_only }),
                    Err(e) => {
                        let msg = format!("Cannot map to canonical filename: {}", f.display());
                        let cause = sedona::util::Exception::from(e).to_java_string();
                        return Err(self.c.err_loc_cause(&msg, Some(Location::from_xelem(xml)), &cause).into());
                    }
                }
            }
        }
        Ok(())
    }

    fn is_testonly(&mut self, xsource: &XElem) -> bool {
        let loc = Location::from_xelem(xsource);
        let mut testonly = false;
        match xsource.getb("testonly") {
            Ok(b) => {
                testonly = b;
                // check to see if both test and testOnly were specified.
                if xsource.getb("test").is_ok() {
                    self.c.err_loc("Attributes 'test' and 'testonly' cannot both be present. Use 'testonly'.", Some(loc));
                }
            }
            Err(_) => {
                // see if deprecated 'test' attribute is used instead
                if let Ok(b) = xsource.getb("test") {
                    testonly = b;
                    self.c.warn_loc("The 'test' attribute is deprecated. Use 'testonly' instead. ", Some(&loc));
                }
            }
        }
        testonly
    }
}

impl CompilerStep for InitKitCompile<'_> {
    fn run(&mut self) -> CResult<()> {
        self.c.log.debug("  InitKitCompile");
        self.parse_kit_def()?;
        self.find_source_files()?;
        self.validate_names()
    }
}

/// `File.getCanonicalFile()` (Unix): `realpath`, and when that fails (a dangling symlink, a
/// missing file), the JDK strips names from the end until some prefix resolves and appends
/// the stripped names unchanged.  So unlike `std::fs::canonicalize` it does not fail for a
/// path that does not resolve.
fn java_canonical_file(f: &std::path::Path) -> std::io::Result<PathBuf> {
    match std::fs::canonicalize(f) {
        Ok(p) => Ok(p),
        Err(e) => {
            let mut prefix = f.to_path_buf();
            let mut rest: Vec<std::ffi::OsString> = Vec::new();
            while let Some(name) = prefix.file_name().map(|n| n.to_os_string()) {
                rest.push(name);
                if !prefix.pop() || prefix.as_os_str().is_empty() {
                    break;
                }
                if let Ok(mut p) = std::fs::canonicalize(&prefix) {
                    for name in rest.iter().rev() {
                        p.push(name);
                    }
                    return Ok(p);
                }
            }
            // nothing resolves: the original reports an IOException only for paths it
            // cannot process at all; keep the error for that case
            Err(e)
        }
    }
}
