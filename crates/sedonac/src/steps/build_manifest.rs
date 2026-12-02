//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   10 May 07  Brian Frank  Creation
//

//! Port of `sedonac.steps.BuildManifest`.

use crate::ast::{KitDefId, SlotDefId, SlotDefKind, TypeDefId};
use crate::compiler::Compiler;
use crate::compiler_exception::CResult;
use crate::compiler_step::{CompilerStep, StepState};
use crate::namespace::{illegal_state, SlotRef, TypeRef};
use sedona::manifest::{KitChecksum, KitManifest, SlotManifest, TypeManifest};
use sedona::util::Abstime;
use sedona::Value;

/// BuildManifest uses the compile representation of the Kit, Types, and Slots
/// to define a runtime representation using the sedona.* APIs.  This represents
/// the information we encode into an XML document for the kit's manifest file.
pub struct BuildManifest<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
    is_sys: bool,
}

impl<'a> BuildManifest<'a> {
    pub fn new(c: &'a mut Compiler) -> BuildManifest<'a> {
        BuildManifest { c, step: StepState::default(), is_sys: false }
    }
}

impl CompilerStep for BuildManifest<'_> {
    fn run(&mut self) -> CResult<()> {
        self.c.log.debug("  BuildManifest");
        let ast = self.ast();
        self.is_sys = self.c.ns.ast.kit(ast).name == "sys";
        self.find_reflective_types()?;
        let manifest = self.to_kit_manifest(ast)?;
        self.c.manifest = Some(manifest);
        Ok(())
    }
}

impl BuildManifest<'_> {
    fn ast(&self) -> KitDefId {
        self.c.ast.unwrap_or_else(|| crate::namespace::throw("java.lang.NullPointerException", "compiler.ast"))
    }

    ////////////////////////////////////////////////////////////////
    // Find Reflective Types
    ////////////////////////////////////////////////////////////////

    fn find_reflective_types(&mut self) -> CResult<()> {
        let mut nontests: Vec<TypeRef> = Vec::new();

        if self.is_sys {
            let predefined = self.c.ns.predefined();
            for (i, p) in predefined.into_iter().enumerate() {
                nontests.push(p);
                if self.c.ns.t(p).id() != i as i32 {
                    illegal_state();
                }
            }
        }

        let mut tests: Vec<TypeDefId> = Vec::new();
        let mut manifest_id = nontests.len() as i32;
        let types = self.c.ns.ast.kit(self.ast()).types.clone();
        for t in types {
            if self.c.ns.t(TypeRef::Def(t)).isa_component() {
                self.find_reflective_slots(t);
                let testonly = self.c.ns.ast.type_def(t).node.facets().getb_or("testonly", false)?;
                if !testonly {
                    self.c.ns.ast.type_def_mut(t).id = manifest_id;
                    manifest_id += 1;
                    nontests.push(TypeRef::Def(t));
                } else {
                    // Tests ids get set after we have set ids for all nontests.
                    tests.push(t);
                }
            }
        }

        // Assign ids for tests now
        for t in &tests {
            self.c.ns.ast.type_def_mut(*t).id = manifest_id;
            manifest_id += 1;
        }

        // force tests to be at the end
        nontests.extend(tests.into_iter().map(TypeRef::Def));
        let ast = self.ast();
        self.c.ns.ast.kit_mut(ast).reflective_types = nontests;
        Ok(())
    }

    fn find_reflective_slots(&mut self, t: TypeDefId) {
        let mut acc = Vec::new();
        for s in self.c.ns.ast.slot_defs(t) {
            if self.c.ns.s(SlotRef::Def(s)).is_reflective() {
                self.c.ns.ast.slot_mut(s).declared_id = acc.len() as i32;
                acc.push(s);
            }
        }
        self.c.ns.ast.type_def_mut(t).reflective_slots = Some(acc);
    }

    ////////////////////////////////////////////////////////////////
    // AST -> Manifest
    ////////////////////////////////////////////////////////////////

    fn to_kit_manifest(&mut self, ast: KitDefId) -> CResult<KitManifest> {
        let k = self.c.ns.ast.kit(ast);
        let mut manifest = KitManifest::new(&k.name);

        manifest.vendor = Some(k.vendor.clone());
        manifest.version = k.version.clone();
        manifest.description = Some(k.description.clone());
        manifest.has_natives = !k.natives.is_empty();
        manifest.doc = k.doc;
        manifest.build_host = Some(sedona::env::hostname().to_string());
        manifest.build_time = Some(Abstime::now());

        manifest.depends = k.depends.iter().map(|d| d.depend.clone()).collect();

        let reflective = k.reflective_types.clone();
        let mut types = Vec::with_capacity(reflective.len());
        for t in reflective {
            types.push(self.to_type_manifest(&manifest.name, t)?);
        }
        manifest.types = types;

        manifest.checksum = KitChecksum::new().compute(&manifest)?;

        Ok(manifest)
    }

    fn to_type_manifest(&mut self, kit_name: &str, t: TypeRef) -> CResult<TypeManifest> {
        let ns = &self.c.ns;
        let v = ns.t(t);
        let base = match v.base() {
            Some(b) if ns.t(b).isa_component() => Some(ns.t(b).qname()),
            _ => None,
        };
        let mut manifest = TypeManifest::new(kit_name, v.id(), v.name(), Some(v.facets().clone()), base.as_deref(), v.sizeof(), v.flags());

        if let TypeRef::Def(td) = t {
            let reflective_slots = ns.ast.type_def(td).reflective_slots.clone().unwrap_or_default();
            let qname = manifest.qname.clone();
            let mut slots = Vec::with_capacity(reflective_slots.len());
            for s in reflective_slots {
                slots.push(self.to_slot_manifest(&qname, s)?);
            }
            manifest.slots = slots;
        } else {
            manifest.slots = Vec::new();
        }

        Ok(manifest)
    }

    fn to_slot_manifest(&mut self, parent_qname: &str, ast: SlotDefId) -> CResult<SlotManifest> {
        let ty;
        let mut def: Option<Value> = None;
        match &self.c.ns.ast.slot(ast).kind {
            SlotDefKind::Field(f) => {
                ty = f.ty;
                if let Some(init_expr) = f.init {
                    match self.c.ns.try_expr_to_literal(init_expr)? {
                        None => {
                            let msg = format!("Invalid slot default literal: {}", self.c.ns.expr_to_string(init_expr));
                            let loc = self.c.ns.ast.expr(init_expr).loc.clone();
                            return Err(self.c.err_loc(&msg, Some(loc)).into());
                        }
                        Some(init) => def = Some(self.c.ns.literal_to_value(init)?),
                    }
                }
            }
            SlotDefKind::Method(m) => {
                ty = match m.params.first() {
                    None => self.c.ns.void_type,
                    Some(p) => self.c.ns.ast.param(*p).ty,
                };
            }
        }

        let ns = &self.c.ns;
        let s = ns.ast.slot(ast);
        let rt_flags = ns.s(SlotRef::Def(ast)).rt_flags();
        Ok(SlotManifest::new(parent_qname, s.declared_id, &s.name, Some(s.node.facets().clone()), &ns.t(ty).qname(), rt_flags, def))
    }
}
