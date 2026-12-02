//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   15 Feb 07  Brian Frank  Creation
//

//! Ports of `sedonac.CompilerStep` and `sedonac.CompilerSupport`.
//!
//! * `CompilerSupport`'s helpers (`err`, `warn`, `quitIfErrors`, and the `log` / `ns` /
//!   `flat` fields) are methods and fields of [`crate::Compiler`], reached through the
//!   step's `c: &mut Compiler`.  (`CompilerSupport.flat` is `compiler.flat` captured when
//!   the step is constructed; every step is constructed right before it runs, so reading
//!   `c.flat` is the same -- except in `OrderIrTypes`, which creates `compiler.flat`.)
//! * `CompilerStep` is the [`CompilerStep`] trait plus [`StepState`] for the
//!   `curType` / `curMethod` / `inStatic` bookkeeping of its visitor overrides.
//!
//! A step is a struct holding `c: &'a mut Compiler` (plus its own state) with a `new`
//! constructor and a `run`; steps that walk the AST also implement
//! [`crate::ast::AstVisitor`].  See `DESIGN.md`, "Steps".

use crate::ast::{SlotDefId, TypeDefId};
use crate::compiler_exception::CResult;
use crate::namespace::Namespace;

/// `CompilerStep.run()`.
pub trait CompilerStep {
    fn run(&mut self) -> CResult<()>;
}

/// The state that `CompilerStep`'s visitor overrides maintain.
///
/// In Java, `CompilerStep` itself overrides `enterType`, `exitType`, `enterField`,
/// `enterMethod` and `exitMethod`; `AstVisitor`'s Rust defaults do nothing.  So a step
/// that walks the AST must, for each of those five callbacks:
///
/// * if the Java step does **not** override it: implement it as just the matching
///   `StepState` call (`self.step.exit_method()`), so `cur_type` / `cur_method` /
///   `in_static` change exactly when they do in Java;
/// * if the Java step overrides it: mirror the override's `super.xxx(..)` call exactly --
///   its position (first in most steps; **last** in `UnusedCodeAnalysis.exitMethod`) and
///   its absence (`ResolveExpr.exitMethod` never calls super, so `curMethod` stays set
///   after the method ends, through later field initializers and into the next type;
///   `ResolveExpr.resolveVar` then sees the previous method's parameters).
///
/// The same applies to helper visitors that extend another step in Java.
#[derive(Debug, Clone, Default)]
pub struct StepState {
    pub cur_type: Option<TypeDefId>,
    pub cur_method: Option<SlotDefId>,
    pub in_static: bool,
}

impl StepState {
    /// `CompilerStep.enterType(t)`
    pub fn enter_type(&mut self, t: TypeDefId) {
        self.cur_type = Some(t);
    }

    /// `CompilerStep.exitType(t)`
    pub fn exit_type(&mut self) {
        self.cur_type = None;
    }

    /// `CompilerStep.enterField(f)`
    pub fn enter_field(&mut self, ns: &Namespace, f: SlotDefId) {
        self.in_static = ns.ast.slot(f).is_static();
    }

    /// `CompilerStep.enterMethod(m)`
    pub fn enter_method(&mut self, ns: &Namespace, m: SlotDefId) {
        self.cur_method = Some(m);
        self.in_static = ns.ast.slot(m).is_static();
    }

    /// `CompilerStep.exitMethod(m)`
    pub fn exit_method(&mut self) {
        self.cur_method = None;
    }
}
