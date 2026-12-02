//
// Copyright (c) 2009 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   03 June 09  Matthew Giannini  Creation
//

//! Port of `sedonac.steps.StagePlatform`.
//!
//! `natives` is a `HashMap` keyed by slot qname in the original; its values are sorted by
//! native id right away (a consistent comparator that throws on duplicates), so the map's
//! order never reaches the output.

use crate::compiler::Compiler;
use crate::compiler_exception::CResult;
use crate::compiler_step::{CompilerStep, StepState};
use crate::ir::IrSlotId;
use crate::location::Location;
use crate::namespace::{throw, NativeId, SlotRef, TypeRef};
use crate::util::VarResolver;
use sedona::platform::{NativeManifest, PlatformManifest};
use sedona::util::crc32::Crc32;
use sedona::util::properties::Properties;
use sedona::util::zip::ZipOutputStream;
use sedona::util::Exception;
use sedona::xml::XWriter;
use std::collections::HashMap;
use std::path::PathBuf;

/// Creates and stages the platform manifest and sedonaPlatform.h header file.
pub struct StagePlatform<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
    manifest: PlatformManifest,
    manifest_file: PathBuf,
    /// qname -> IrMethod
    natives: HashMap<String, IrSlotId>,
}

impl<'a> StagePlatform<'a> {
    pub fn new(c: &'a mut Compiler) -> StagePlatform<'a> {
        StagePlatform { c, step: StepState::default(), manifest: PlatformManifest::new(None), manifest_file: PathBuf::new(), natives: HashMap::new() }
    }

    fn out_dir(&self) -> PathBuf {
        self.c.out_dir.clone().unwrap_or_else(|| throw("java.lang.NullPointerException", "compiler.outDir"))
    }

    fn make_platform_manifest(&mut self) -> CResult<()> {
        let plat_def = self.c.platform.clone().unwrap_or_else(|| throw("java.lang.NullPointerException", "compiler.platform"));

        // platformManifest root attributes
        let mut manifest = PlatformManifest::new(None);
        manifest.id = plat_def.id_pattern.clone();
        manifest.vendor = plat_def.vendor.clone();
        manifest.endian = plat_def.endian.clone();
        manifest.block_size = plat_def.block_size;
        manifest.ref_size = plat_def.ref_size;
        manifest.arm_double = plat_def.arm_double;
        manifest.debug = plat_def.debug;
        manifest.test = plat_def.test;

        // native kits
        manifest.native_kits = plat_def.native_kits.clone();

        // native methods
        let native_methods = self.find_native_methods();
        let mut nms: Vec<NativeManifest> = native_methods
            .iter()
            .map(|m| {
                let ns = &self.c.ns;
                let id = ns.ir.method(*m).native_id.as_ref().unwrap_or_else(|| throw("java.lang.NullPointerException", "nativeId"));
                NativeManifest::new(&ns.ir.slot(*m).qname, &id.string)
            })
            .collect();
        sort_natives(&mut nms);
        manifest.native_methods = nms;

        // manifest includes
        if let Some(includes) = manifest.manifest_includes.as_mut() {
            for x in &plat_def.manifest_includes {
                includes.add_content(x.clone());
            }
        }

        self.manifest = manifest;
        self.resolve_platform_id()
    }

    fn find_native_methods(&mut self) -> Vec<IrSlotId> {
        let ns = &self.c.ns;
        for k in &self.c.kits {
            let kit = ns.ir.kit(*k);
            let has_natives = kit.manifest.as_ref().unwrap_or_else(|| throw("java.lang.NullPointerException", "kit.manifest")).has_natives;
            if !has_natives {
                continue;
            }
            for t in &kit.types {
                for s in ns.t(TypeRef::Ir(*t)).slots() {
                    if ns.s(s).is_native() {
                        let m = match s {
                            SlotRef::Ir(m) => m,
                            // (IrMethod)nativeSlot
                            SlotRef::Def(_) => throw("java.lang.ClassCastException", "sedonac.ast.MethodDef cannot be cast to sedonac.ir.IrMethod"),
                        };
                        self.natives.insert(ns.s(s).qname().to_string(), m);
                    }
                }
            }
        }
        self.natives.values().copied().collect()
    }

    fn resolve_platform_id(&mut self) -> CResult<()> {
        let id = match &self.manifest.id {
            Some(id) => id.clone(),
            None => return Ok(()),
        };

        let mut vars = Properties::new();
        vars.set_property("stage.nativeChecksum", &self.calc_native_cksum());
        match VarResolver::with_vars(vars).resolve(&id) {
            Ok(id) => {
                self.manifest.id = Some(id);
                Ok(())
            }
            Err(e) => Err(self.c.err_str(e.message(), "id attribute").into()),
        }
    }

    fn calc_native_cksum(&self) -> String {
        // Assumes natives have already been ordered.
        let mut crc = Crc32::new();
        for nm in &self.manifest.native_methods {
            crc.update(nm.qname.as_bytes());
            let m = *self.natives.get(&nm.qname).unwrap_or_else(|| throw("java.lang.NullPointerException", "natives.get"));
            crc.update(self.to_params_string(m).as_bytes());
            crc.update(nm.native_id.as_bytes());
        }
        format!("{:x}", crc.value())
    }

    /// Get a String of the native params for calculating the native checksum.
    fn to_params_string(&self, nm: IrSlotId) -> String {
        let ns = &self.c.ns;
        let m = ns.ir.method(nm);
        let mut sb = String::new();
        for (i, p) in m.params.iter().enumerate() {
            if i > 0 {
                sb.push(',');
            }
            sb.push_str(&ns.t(*p).to_string());
        }
        sb.push(':');
        sb.push_str(&ns.t(m.ret).to_string());
        sb
    }

    fn write_c_headers(&mut self) -> CResult<()> {
        let id = match &self.manifest.id {
            Some(id) => id.clone(),
            None => return Ok(()),
        };

        let file = self.out_dir().join("sedonaPlatform.h");
        self.c.log.debug(&format!("    Writing [ {} ]", file.display()));
        let mut out = String::new();
        out.push_str("//\n");
        out.push_str(&format!("// Generated by sedonac {}\n", sedona::env::version()));
        out.push_str(&format!("// {}\n", sedona::env::timestamp()));
        out.push_str("//\n");
        out.push('\n');
        out.push_str("#ifndef SEDONAC_SEDONA_PLATFORM_H\n");
        out.push_str("#define SEDONAC_SEDONA_PLATFORM_H\n");
        out.push('\n');
        out.push_str(&format!("#define PLATFORM_ID \"{}\"\n", id));
        out.push('\n');
        out.push_str("#endif\n");
        if let Err(e) = std::fs::write(&file, out) {
            let e = Exception::from(e);
            return Err(self.c.err_loc_cause("Cannot write sedonaPlatform.h", Some(Location::from_file(Some(&file))), &e.to_java_string()).into());
        }
        Ok(())
    }

    fn write_manifest(&mut self) -> CResult<()> {
        let par_dir = self.out_dir().join(".par");
        self.manifest_file = par_dir.join("platformManifest.xml");
        let file = self.manifest_file.clone();
        self.c.log.debug(&format!("    Writing [ {} ]", file.display()));
        let r: Result<(), Exception> = (|| {
            let mut out = XWriter::to_file(&file).map_err(Exception::from)?;
            self.manifest.encode_xml(&mut out)?;
            out.close().map_err(Exception::from)?;
            Ok(())
        })();
        if let Err(e) = r {
            return Err(self.c.err_loc_cause("Cannot write platformManifest.xml", Some(Location::from_file(Some(&file))), &e.to_java_string()).into());
        }
        Ok(())
    }

    fn write_c_platform_manifest(&mut self) -> CResult<()> {
        let embed = self.c.platform.as_ref().map(|p| p.embed_manifest).unwrap_or(false);
        if !embed {
            return Ok(());
        }
        let out_dir = self.out_dir();
        let r: Result<(), Exception> = (|| {
            // the platform manifest must be zipped when embedded in an svm
            let data = std::fs::read(&self.manifest_file)?;
            let zip_file = out_dir.join("pm.zip");
            let mut zout = ZipOutputStream::new();
            zout.put_entry("platformManifest.xml", &data)?;
            std::fs::write(&zip_file, zout.finish())?;

            let out = out_dir.join("platformManifest.c");
            crate::util::c_str_gen::to_c_file(&zip_file, &out, "pm")
        })();
        if let Err(e) = r {
            // e.printStackTrace()
            eprintln!("{}", e.to_java_string());
            return Err(self.c.err("Failed to write platformManifest.c").into());
        }
        Ok(())
    }
}

/// `Arrays.sort(manifest.nativeMethods, new NativeComparator())`: by kit id, then method
/// id; two equal native ids throw `IllegalStateException`.
fn sort_natives(nms: &mut [NativeManifest]) {
    let parse = |s: &str| NativeId::parse(None, s).unwrap_or_else(|| throw("java.lang.NullPointerException", "NativeId.parse"));
    nms.sort_by(|a, b| {
        let id1 = parse(&a.native_id);
        let id2 = parse(&b.native_id);
        if id2.to_string() == id1.string {
            throw("java.lang.IllegalStateException", format!("Duplicate nativeIds: {} {}", id1, id2));
        }
        let kit_compare = id1.kit_id.wrapping_sub(id2.kit_id);
        let r = if kit_compare == 0 { id1.method_id.wrapping_sub(id2.method_id) } else { kit_compare };
        r.cmp(&0)
    });
}

impl CompilerStep for StagePlatform<'_> {
    fn run(&mut self) -> CResult<()> {
        self.c.log.info("  StagePlatform");
        self.make_platform_manifest()?;
        self.write_c_headers()?;
        self.write_manifest()?;
        self.write_c_platform_manifest()?;
        self.c.quit_if_errors()
    }
}
