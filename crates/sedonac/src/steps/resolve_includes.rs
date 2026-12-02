//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   15 Dec 08  Matthew Giannini Creation
//

//! Port of `sedonac.steps.ResolveIncludes`.
//!
//! Extends `ResolveDepends` in Java: reuse [`super::resolve_depends`] / [`super::read_kits`].

use super::resolve_depends::{resolve_depend, resolve_recursive};
use crate::ast::{KitDefId, TypeDefId};
use crate::compiler::Compiler;
use crate::compiler_exception::{CResult, CompilerError};
use crate::compiler_step::{CompilerStep, StepState};
use crate::ir::IrKitId;
use crate::location::Location;
use crate::namespace::{throw, KitRef};
use crate::parser::Parser;
use sedona::util::zip::ZipFile;

/// Resolves all kits referenced in an {@code <include>} directive, and then
/// resolves the included types from those kits and puts them in the
/// compiler.ast.types list.
pub struct ResolveIncludes<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
}

impl<'a> ResolveIncludes<'a> {
    pub fn new(c: &'a mut Compiler) -> ResolveIncludes<'a> {
        ResolveIncludes { c, step: StepState::default() }
    }
}

impl CompilerStep for ResolveIncludes<'_> {
    fn run(&mut self) -> CResult<()> {
        let c = &mut *self.c;
        let ast = c.ast.unwrap_or_else(|| throw("java.lang.NullPointerException", "compiler.ast"));
        let n = c.ns.ast.kit(ast).includes.len();
        if n == 0 {
            c.ns.ast.kit_mut(ast).types = Vec::new();
            return Ok(());
        }

        c.log.debug("  ResolveIncludes");

        // Resolve IrKit for each included kit
        for i in 0..n {
            let inc = &c.ns.ast.kit(ast).includes[i];
            let (loc, depend) = (inc.loc.clone(), inc.depend.clone());
            let source_kit = resolve_depend(c, &loc, &depend, false)?;
            c.ns.ast.kit_mut(ast).includes[i].source_kit = source_kit;
        }

        c.quit_if_errors()?;

        for i in 0..n {
            let source_kit = source_kit(c, ast, i);
            resolve_recursive(c, source_kit, None)?;

            // Do not allow includes from kits that contain natives
            let has_natives = c.ns.ir.kit(source_kit).manifest.as_ref().map(|m| m.has_natives).unwrap_or_else(|| throw("java.lang.NullPointerException", "IrKit.manifest"));
            if has_natives {
                let file = kit_file_string(c, source_kit);
                c.err(&format!("Cannot include types from kits that have natives: {}", file));
            }
        }

        c.quit_if_errors()?;

        // Resolve included types from each included kit
        let mut include_types: Vec<TypeDefId> = Vec::new();
        for i in 0..n {
            auto_include(c, ast, i);
            resolve_types(c, ast, i, &mut include_types)?;
        }

        c.quit_if_errors()?;

        c.ns.ast.kit_mut(ast).types = include_types;
        Ok(())
    }
}

/// `includes[i].sourceKit` (null only after a recorded error).
fn source_kit(c: &Compiler, ast: KitDefId, i: usize) -> IrKitId {
    c.ns.ast.kit(ast).includes[i].source_kit.unwrap_or_else(|| throw("java.lang.NullPointerException", "IncludeDef.sourceKit"))
}

/// `String.valueOf(sourceKit.file)`: the kit file name.
fn kit_file_string(c: &Compiler, kit: IrKitId) -> String {
    match &c.ns.ir.kit(kit).file {
        Some(f) => f.to_string(),
        None => "null".to_string(),
    }
}

/// Auto-include any types from the source kit that are implicitly depended
/// on - even if they are not explicitly mentioned in the <include> directive.
fn auto_include(c: &mut Compiler, ast: KitDefId, i: usize) {
    // Get list of type names in this <include> element
    let type_names = c.ns.ast.kit(ast).includes[i].type_to_source.keys();

    // For each type, check for dependencies on other types and auto-include them
    for name in &type_names {
        recursively_auto_include(c, ast, i, name);
    }
}

fn recursively_auto_include(c: &mut Compiler, ast: KitDefId, i: usize, type_name: &str) {
    let kit = source_kit(c, ast, i);
    let t = match c.ns.k(KitRef::Ir(kit)).type_(type_name) {
        Some(t) => t,
        None => return, // We'll catch this error later
    };
    let base = c.ns.t(t).base().unwrap_or_else(|| throw("java.lang.NullPointerException", "Type.base()"));

    let qname = c.ns.t(base).qname();
    let colon = qname.find(':').unwrap_or_else(|| throw("java.lang.StringIndexOutOfBoundsException", "begin 0, end -1"));
    let base_kit = &qname[..colon];
    let base_type_name = qname.get(colon + 2..).unwrap_or_else(|| throw("java.lang.StringIndexOutOfBoundsException", &qname)).to_string();

    let include = &c.ns.ast.kit(ast).includes[i];
    if base_kit == include.depend.name() && !include.type_to_source.contains_key(&base_type_name) {
        let msg = format!(
            "Auto-Including '{}' from kit {}. '{}' depends on it.",
            c.ns.t(base),
            kit_file_string(c, kit),
            type_name
        );
        c.warn(&msg);

        c.ns.ast.kit_mut(ast).includes[i].type_to_source.put(&base_type_name, None);
        recursively_auto_include(c, ast, i, &base_type_name);
    }
}

fn resolve_types(c: &mut Compiler, ast: KitDefId, i: usize, types: &mut Vec<TypeDefId>) -> CResult<()> {
    let kit = source_kit(c, ast, i);
    let source_kit = match &c.ns.ir.kit(kit).file {
        Some(f) => f.file.clone(),
        None => throw("java.lang.NullPointerException", "IrKit.file"),
    };
    let mut zip_loc: Option<Location> = None;
    match resolve_types_in_zip(c, ast, i, kit, &source_kit, types, &mut zip_loc) {
        Ok(()) => Ok(()),
        // Fail immediately since we shouldn't have compile exceptions from
        // kit source files.
        Err(CompilerError::Compiler(e)) => Err(c.err_loc_cause("Failed to compile source from kit", zip_loc, &e.to_java_string()).into()),
        Err(CompilerError::Java(e)) => {
            // e.printStackTrace()
            eprintln!("{}", e.to_java_string());
            Err(c.err_loc_cause("Cannot import types from kit file", Some(Location::from_file(Some(&source_kit))), &e.to_java_string()).into())
        }
    }
}

/// The `try` block of `ResolveIncludes.resolveTypes`.
fn resolve_types_in_zip(
    c: &mut Compiler,
    ast: KitDefId,
    i: usize,
    kit: IrKitId,
    source_kit: &std::path::Path,
    types: &mut Vec<TypeDefId>,
    zip_loc: &mut Option<Location>,
) -> CResult<()> {
    let zip = ZipFile::open(source_kit)?;
    let mut has_source = false;
    for entry in zip.entries() {
        if entry.is_directory() || !entry.name.ends_with(".sedona") {
            continue;
        }

        // Entry is a Sedona source file. Parse it to get its types.
        has_source = true;
        let loc = Location::from_zip_entry(source_kit, &entry.name);
        *zip_loc = Some(loc.clone());
        let bytes = zip.read(entry)?;
        let mut input: &[u8] = &bytes;
        let ast_types = Parser::from_stream(c, &loc, &mut input)?.parse()?;

        for t in ast_types {
            let name = c.ns.ast.type_def(t).name.clone();
            if c.ns.ast.kit(ast).includes[i].type_to_source.contains_key(&name) {
                // This TypeDef is one that should be included in the compiled kit.
                // Map the type to the source file entry that defines it, and then
                // store this TypeDef so we can add it to the AST type list later.
                c.ns.ast.kit_mut(ast).includes[i].type_to_source.put(&name, Some(entry.name.clone()));
                types.push(t);
                let file_name = source_kit.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                c.log.debug(&format!("      Include '{}' from: {}|{}", name, file_name, entry.name));
            }
        }
    }

    if !has_source {
        let name = c.ns.ir.kit(kit).name.clone();
        c.err(&format!("<include> error: Kit '{}' does not include source files.", name));
    }

    // Accumulate errors for any types that were not resolved.
    let unresolved: Vec<String> = c.ns.ast.kit(ast).includes[i]
        .type_to_source
        .iter()
        .filter(|(_, v)| v.is_none())
        .map(|(k, _)| k.to_string())
        .collect();
    for key in unresolved {
        let file = kit_file_string(c, kit);
        c.err(&format!("<include> error: type '{}' was not defined in any source files from kit '{}'", key, file));
    }
    Ok(())
}
