//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   4 Mar 07  Brian Frank  Creation
//

//! Port of `sedonac.steps.WriteKit`.

use crate::compiler::Compiler;
use crate::compiler_exception::CResult;
use crate::compiler_step::{CompilerStep, StepState};
use crate::ir::{IrTypeId, IrWriter};
use crate::location::Location;
use crate::namespace::{throw, type_util, TypeRef};
use sedona::kit::KitDb;
use sedona::manifest::ManifestDb;
use sedona::util::zip::ZipOutputStream;
use sedona::util::Exception;
use sedona::KitPart;
use std::path::{Path, PathBuf};

/// WriteKit writes the IR data structure from memory into a zip file.
pub struct WriteKit<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
}

impl<'a> WriteKit<'a> {
    pub fn new(c: &'a mut Compiler) -> WriteKit<'a> {
        WriteKit { c, step: StepState::default() }
    }
}

impl CompilerStep for WriteKit<'_> {
    fn run(&mut self) -> CResult<()> {
        self.write_kit()?;
        self.write_manifest()
    }
}

fn npe(what: &str) -> ! {
    throw("java.lang.NullPointerException", what)
}

impl WriteKit<'_> {
    ////////////////////////////////////////////////////////////////
    // Write Kit
    ////////////////////////////////////////////////////////////////

    fn write_kit(&mut self) -> CResult<()> {
        let kit = self.c.ir.unwrap_or_else(|| npe("compiler.ir"));
        let manifest = self.c.manifest.as_ref().unwrap_or_else(|| npe("compiler.manifest"));
        let kit_name = self.c.ns.ir.kit(kit).name.clone();
        let mut file = KitDb::global().to_file(&kit_name, manifest.checksum, manifest.version.as_ref());
        let mut dir = file.parent().map(Path::to_path_buf).unwrap_or_default();

        if let Some(out_dir) = &self.c.out_dir {
            // write kit in <outDir>/kits/<kitname>/
            let parent_name = dir.file_name().map(|n| n.to_os_string()).unwrap_or_default();
            dir = out_dir.join("kits").join(parent_name);
            let name = file.file_name().map(|n| n.to_os_string()).unwrap_or_default();
            file = dir.join(name);
        }

        self.c.log.info(&format!("  WriteKit [{}]", file.display()));

        match self.write_kit_zip(kit, &dir, &file) {
            Ok(()) => Ok(()),
            Err(e) => {
                // e.printStackTrace()
                eprintln!("{}", e.to_java_string());
                Err(self.c.err_loc("Cannot write kit file", Some(Location::from_file(Some(&file)))).into())
            }
        }
    }

    fn write_kit_zip(&self, kit: crate::ir::IrKitId, dir: &Path, file: &Path) -> Result<(), Exception> {
        // dir.mkdirs() (its result is ignored)
        let _ = std::fs::create_dir_all(dir);

        // new FileOutputStream(file): the kit file is opened (created / truncated) before
        // any entry is written, so a later failure leaves no previous kit behind.  The
        // original then leaves whatever its unflushed BufferedOutputStream had passed on;
        // here the file stays empty (the zip is built in memory and written on success).
        let mut out = std::fs::File::create(file).map_err(|e| sedona::util::file_not_found(file, &e))?;
        let mut zout = ZipOutputStream::new();

        // manifest
        let manifest = self.c.manifest.as_ref().unwrap_or_else(|| npe("compiler.manifest"));
        zout.put_entry("manifest.xml", &manifest.encode_xml_bytes()?)?;

        // IR files
        for t in &self.c.ns.ir.kit(kit).types {
            self.write_type(&mut zout, *t)?;
        }

        // write source
        let ast = self.c.ast.unwrap_or_else(|| npe("compiler.ast"));
        if self.c.ns.ast.kit(ast).include_source {
            self.write_source(&mut zout)?;
        }

        let bytes = zout.finish();
        std::io::Write::write_all(&mut out, &bytes).map_err(|e| Exception::io(io_reason(&e)))?;
        Ok(())
    }

    fn write_type(&self, zout: &mut ZipOutputStream, t: IrTypeId) -> Result<(), Exception> {
        let ns = &self.c.ns;
        let prefix = if type_util::isa_test(ns, TypeRef::Ir(t)) { "test/" } else { "" };
        let mut out = IrWriter::new(ns);
        out.write_type(t);
        zout.put_entry(&format!("{}{}.ir", prefix, ns.ir.type_(t).name), out.out.as_bytes())
    }

    fn write_source(&self, zout: &mut ZipOutputStream) -> Result<(), Exception> {
        // write kit.xml (as SourceFile so we can re-use writeSource(zout, SourceFile)
        let input = self.c.input.clone().unwrap_or_else(|| npe("compiler.input"));
        self.write_source_file(zout, &input)?;

        // write source
        for f in &self.c.source_files {
            self.write_source_file(zout, &f.file)?;
        }
        Ok(())
    }

    fn write_source_file(&self, zout: &mut ZipOutputStream, source: &Path) -> Result<(), Exception> {
        // get relative path to source file from kit file directory
        // InitKitCompile step gaurantees src is subdirectory of root
        let input = self.c.input.as_ref().unwrap_or_else(|| npe("compiler.input"));
        let root = input.parent().unwrap_or_else(|| npe("getParentFile()"));
        let root_path = canonical(root)?;
        let src_path = canonical(source)?;
        // do not include leading '/'
        let rel_path = match src_path.get(root_path.len() + 1..) {
            Some(r) => r.to_string(),
            None => throw("java.lang.StringIndexOutOfBoundsException", format!("begin {}, length {}", root_path.len() + 1, src_path.len())),
        };

        let data = std::fs::read(source).map_err(|e| Exception::new("java.io.FileNotFoundException", format!("{} ({})", source.display(), e)))?;
        zout.put_entry(&format!("source/{}", rel_path), &data)
    }

    ////////////////////////////////////////////////////////////////
    // Write Manifest
    ////////////////////////////////////////////////////////////////

    fn write_manifest(&mut self) -> CResult<()> {
        // As part of kit compilation, always write the kit manifest.
        // By default, we write it to the ManifestDb location, but if
        // an "-outDir" command-line option was used, we write it to
        // <outdir>/manifests/<kit>/<manifest>
        let manifest = self.c.manifest.as_ref().unwrap_or_else(|| npe("compiler.manifest"));
        let part = KitPart::new(&manifest.name, manifest.checksum);
        let mut file = ManifestDb::global().to_file(&part);

        if let Some(out_dir) = &self.c.out_dir {
            let name = file.file_name().map(|n| n.to_os_string()).unwrap_or_default();
            file = out_dir.join("manifests").join(&part.name).join(name);
        }

        self.c.log.info(&format!("  WriteManifest [{}]", file.display()));
        if let Some(parent) = file.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let result = manifest
            .encode_xml_bytes()
            .and_then(|bytes| std::fs::write(&file, bytes).map_err(|e| Exception::io(format!("{} ({})", file.display(), e))));
        if let Err(e) = result {
            eprintln!("{}", e.to_java_string());
            return Err(self.c.err_loc("Cannot write kit manifest", Some(Location::from_file(Some(&file)))).into());
        }
        Ok(())
    }
}

/// `File.getCanonicalPath()`
fn canonical(p: &Path) -> Result<String, Exception> {
    let c: PathBuf = std::fs::canonicalize(p).map_err(|e| Exception::io(format!("{} ({})", p.display(), e)))?;
    Ok(c.to_string_lossy().into_owned())
}

/// The JDK's message for an I/O error: the OS reason without Rust's ` (os error N)`.
fn io_reason(e: &std::io::Error) -> String {
    let text = e.to_string();
    match text.rfind(" (os error ") {
        Some(i) if e.raw_os_error().is_some() => text[..i].to_string(),
        _ => text,
    }
}
