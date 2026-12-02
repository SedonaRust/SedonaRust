//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   30 Mar 07  Brian Frank  Creation
//

//! Port of `sedonac.steps.ResolveDepends`.
//!
//! Extends `ReadKits` in Java (and is extended by `ResolveIncludes`): call the shared functions
//! of [`super::read_kits`] rather than duplicating them.

use super::read_kits::read_kit;
use crate::compiler::Compiler;
use crate::compiler_exception::{CResult, CompilerError};
use crate::compiler_step::{CompilerStep, StepState};
use crate::ir::{IrKit, IrKitId};
use crate::location::Location;
use crate::namespace::{throw, KitRef};
use sedona::kit::KitDb;
use sedona::Depend;

/// ResolveDepends
pub struct ResolveDepends<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
}

impl<'a> ResolveDepends<'a> {
    pub fn new(c: &'a mut Compiler) -> ResolveDepends<'a> {
        ResolveDepends { c, step: StepState::default() }
    }
}

impl CompilerStep for ResolveDepends<'_> {
    fn run(&mut self) -> CResult<()> {
        let c = &mut *self.c;
        // if no depends set compiler kits to empty and return
        let ast = c.ast.unwrap_or_else(|| throw("java.lang.NullPointerException", "compiler.ast"));
        let depends: Vec<(Location, Depend)> = c.ns.ast.kit(ast).depends.iter().map(|d| (d.loc.clone(), d.depend.clone())).collect();
        if depends.is_empty() {
            c.kits = Vec::new();
            return Ok(());
        }

        c.log.debug("  ResolveDepends");

        let mut kits = Vec::with_capacity(depends.len());
        for (loc, depend) in &depends {
            // a null entry (a failed depend) always comes with a recorded error, so the
            // quitIfErrors below throws before anyone sees it
            if let Some(k) = resolve_depend(c, loc, depend, true)? {
                kits.push(k);
            }
        }
        c.kits = kits.clone();

        c.quit_if_errors()?;

        for k in kits {
            resolve_recursive(c, k, None)?;
        }

        c.quit_if_errors()
    }
}

/// `ResolveDepends.resolveDepend(DependDef d)`: find the best kit file and read it
/// (mounting it if `auto_mount`).  A `CompilerException` while reading is ignored until
/// all dependencies have been tried (`None`).
pub(crate) fn resolve_depend(c: &mut Compiler, loc: &Location, depend: &Depend, auto_mount: bool) -> CResult<Option<IrKitId>> {
    let kit_file = match KitDb::global().match_best(depend)? {
        Some(f) => f,
        None => {
            c.err_loc(&format!("Missing kit dependency '{}'", depend), Some(loc.clone()));
            return Ok(None);
        }
    };

    c.log.debug(&format!("    Resolve '{}' -> {}", depend, kit_file));

    let kit = c.ns.ir.add_kit(IrKit::from_file(Some(loc.clone()), kit_file));
    match read_kit(c, kit, auto_mount) {
        Ok(()) => Ok(Some(kit)),
        // ignore until we've tried all the dependencies
        Err(CompilerError::Compiler(_)) => Ok(None),
        Err(e) => Err(e),
    }
}

/// Recursion depth at which [`resolve_recursive`] gives up with Java's `StackOverflowError`.
///
/// The original recurses without limit, so a dependency cycle between installed kits
/// (`a` depends on `b`, `b` on `a`) overflows the JVM stack; `Main` catches the
/// `StackOverflowError` (`catch (Throwable)`) and reports an internal compiler error.  A
/// Rust stack overflow aborts the process instead, so the port counts the depth and throws
/// the same error.  Without a cycle the depth is bounded by the number of installed kits,
/// far below this limit; the exact depth at which the JVM overflows is not observable in
/// the output.
const MAX_RECURSION: usize = 1000;

/// `ResolveDepends.resolveRecursive(kit, path)`: check that every dependency of the kit
/// (transitively) is mounted.
pub(crate) fn resolve_recursive(c: &mut Compiler, kit: IrKitId, path: Option<&str>) -> CResult<()> {
    resolve_recursive_depth(c, kit, path, 0)
}

fn resolve_recursive_depth(c: &mut Compiler, kit: IrKitId, path: Option<&str>, depth: usize) -> CResult<()> {
    if depth >= MAX_RECURSION {
        // a StackOverflowError has no message
        panic!("java.lang.StackOverflowError");
    }
    let depends: Vec<Depend> = match &c.ns.ir.kit(kit).manifest {
        Some(m) => m.depends.clone(),
        None => throw("java.lang.NullPointerException", "IrKit.manifest"),
    };
    let kit_name = c.ns.ir.kit(kit).name.clone();
    for d in &depends {
        let x = match c.ns.resolve_kit(d.name()) {
            None => None,
            Some(KitRef::Ir(x)) => Some(x),
            Some(KitRef::Def(_)) => throw("java.lang.ClassCastException", "sedonac.ast.KitDef cannot be cast to sedonac.ir.IrKit"),
        };
        let this_path = match path {
            None => kit_name.clone(),
            Some(p) => format!("{}->{}", p, kit_name),
        };
        match x {
            None => {
                let loc = Location::from_file(c.input.as_deref());
                c.err_loc(&format!("Dependency on '{}' required through '{}'", d.name(), this_path), Some(loc));
            }
            Some(x) => resolve_recursive_depth(c, x, Some(&this_path), depth + 1)?,
        }
    }
    Ok(())
}
