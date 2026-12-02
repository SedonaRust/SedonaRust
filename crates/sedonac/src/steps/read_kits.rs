//
// Copyright (c) 2006 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   4 Mar 07  Brian Frank  Creation
//

//! Port of `sedonac.steps.ReadKits`.
//!
//! Subclassed in Java by `ResolveDepends` (and, through it, `ResolveIncludes`): the shared
//! kit-reading logic is [`read_kit`], with `autoMountKitIntoNamespace` as a parameter.

use crate::compiler::Compiler;
use crate::compiler_exception::{CResult, CompilerError};
use crate::compiler_step::{CompilerStep, StepState};
use crate::ir::{IrKitId, IrReader, IrTypeId};
use crate::location::Location;
use crate::namespace::{throw, KitRef};
use sedona::manifest::KitManifest;
use sedona::util::zip::ZipFile;
use sedona::xml::XParser;
use std::collections::HashMap;

/// ReadKits reads a list of kits into memory as IR data structures.
pub struct ReadKits<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
}

impl<'a> ReadKits<'a> {
    pub fn new(c: &'a mut Compiler) -> ReadKits<'a> {
        ReadKits { c, step: StepState::default() }
    }
}

impl CompilerStep for ReadKits<'_> {
    fn run(&mut self) -> CResult<()> {
        self.c.log.info(&format!("  ReadKits [{} kits]", self.c.kits.len()));
        for kit in self.c.kits.clone() {
            read_kit(self.c, kit, true)?;
        }
        Ok(())
    }
}

/// `ReadKits.readKit(kit)`: read the manifest and every `.ir` entry of the kit's zip file,
/// then mount the kit into the namespace if `auto_mount`.
pub(crate) fn read_kit(c: &mut Compiler, kit: IrKitId, auto_mount: bool) -> CResult<()> {
    // find kit file
    let kit_file = match &c.ns.ir.kit(kit).file {
        Some(f) => f.clone(),
        None => throw("java.lang.IllegalStateException", "Must set IrKit.file before reading"),
    };
    if !kit_file.exists() {
        let loc = c.ns.ir.kit(kit).loc.clone();
        return Err(c.err_loc(&format!("Cannot find kit '{}'", kit_file), loc).into());
    }
    let file = kit_file.file.clone();

    match read_zip(c, kit, &file) {
        Ok(()) => {}
        Err(CompilerError::Compiler(e)) => return Err(CompilerError::Compiler(e)),
        Err(CompilerError::Java(e)) => {
            // e.printStackTrace()
            eprintln!("{}", e.to_java_string());
            return Err(c.err_loc_cause("Cannot read kit file", Some(Location::from_file(Some(&file))), &e.to_java_string()).into());
        }
    }

    if auto_mount {
        c.ns.mount(KitRef::Ir(kit))?;
    }
    Ok(())
}

/// The `try` block of `readKit`.
fn read_zip(c: &mut Compiler, kit: IrKitId, file: &std::path::Path) -> CResult<()> {
    // open kit file as a zip file
    let zip = ZipFile::open(file)?;

    // read manifest
    let manifest = match zip.get_entry("manifest.xml") {
        Some(m) => m.clone(),
        None => return Err(c.err_loc("Missing 'manifest.xml' manifest", Some(Location::from_file(Some(file)))).into()),
    };
    let bytes = zip.read(&manifest)?;
    read_manifest(c, Location::from_zip_entry(file, &manifest.name), kit, bytes)?;

    // read types
    let mut acc: Vec<IrTypeId> = Vec::new();
    let mut map: HashMap<String, IrTypeId> = HashMap::new();
    for entry in zip.entries() {
        if entry.name.ends_with(".ir") {
            let bytes = zip.read(entry)?;
            let t = read_type(c, Location::from_zip_entry(file, &entry.name), kit, bytes)?;
            map.insert(c.ns.ir.type_(t).name.clone(), t);
            acc.push(t);
        }
    }
    let k = c.ns.ir.kit_mut(kit);
    k.types = acc;
    k.types_by_name = Some(map);
    Ok(())
}

fn read_manifest(c: &mut Compiler, loc: Location, kit: IrKitId, bytes: Vec<u8>) -> CResult<()> {
    let filename = loc.file.clone().unwrap_or_else(|| "null".to_string());
    let name = c.ns.ir.kit(kit).name.clone();
    let parsed = XParser::from_bytes(&filename, bytes).parse().and_then(|xml| {
        let mut manifest = KitManifest::new(&name);
        manifest.decode_xml(&xml)?;
        Ok(manifest)
    });
    match parsed {
        Ok(manifest) => {
            let k = c.ns.ir.kit_mut(kit);
            k.version = manifest.version.clone();
            k.manifest = Some(manifest);
            Ok(())
        }
        Err(e) if e.class == "sedona.xml.XException" => match c.err_x(&e) {
            CompilerError::Compiler(ce) => Err(CompilerError::Compiler(ce)),
            // the NullPointerException of an XException without location is caught by
            // the outer catch (Exception) of readKit
            CompilerError::Java(npe) => Err(CompilerError::Java(npe)),
        },
        Err(e) => {
            // e.printStackTrace()
            eprintln!("{}", e.to_java_string());
            Err(c.err_loc_cause("Cannot read kit.xml manifest", Some(loc), &e.to_java_string()).into())
        }
    }
}

fn read_type(c: &mut Compiler, loc: Location, kit: IrKitId, bytes: Vec<u8>) -> CResult<IrTypeId> {
    let mut input: &[u8] = &bytes;
    let r = IrReader::new(c, &loc, &mut input).and_then(|mut r| r.read_type(kit));
    match r {
        Ok(t) => Ok(t),
        Err(CompilerError::Compiler(e)) => Err(CompilerError::Compiler(e)),
        Err(CompilerError::Java(e)) => {
            // e.printStackTrace()
            eprintln!("{}", e.to_java_string());
            Err(c.err_loc_cause("Cannot read kit.xml manifest", Some(loc), &e.to_java_string()).into())
        }
    }
}
