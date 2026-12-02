//
// Copyright (c) 2009 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//

//! Port of `sedonac.analysis.UnusedCodeAnalysis`.
//!
//! Its `refs` map is keyed by AST nodes (a `TypeDef` hashes by signature, slots by
//! identity); the warnings are sorted by location, and only nodes with equal locations
//! could expose the map's order.

use crate::ast::ast_visitor::walk_ast;
use crate::ast::{expr, AstVisitor, ExprId, ExprKind, SlotDefId, TypeDefId, WALK_TO_EXPRS};
use crate::compiler::Compiler;
use crate::compiler_exception::CResult;
use crate::compiler_step::{CompilerStep, StepState};
use crate::location::Location;
use crate::namespace::{throw, Namespace, SlotRef, TypeRef};
use std::collections::HashMap;

/// A key of `refs`: a `TypeDef`, `MethodDef` or `FieldDef`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Node {
    Type(TypeDefId),
    Slot(SlotDefId),
}

/// Reports warnings for
///  - Internal types that are not used
///  - Internal or private methods that are not used
///
/// We currently do not report unreferenced fields because reflected slots are
/// set by the vm. Also, certain fields (like `inet::TcpSocket.socket`) are
/// set by native code. There is no way to know this at compile time. We could
/// consider a `@sedonac.unchecked` as a hint to the compiler, but
/// for now we just won't report it.
pub struct UnusedCodeAnalysis<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
    /// `refs`: node -> referenced (`refs.get(node) != null`), in first-insertion order
    refs: Vec<(Node, bool)>,
    /// index into `refs` (only looked up)
    index: HashMap<Node, usize>,
}

impl<'a> UnusedCodeAnalysis<'a> {
    pub fn new(c: &'a mut Compiler) -> UnusedCodeAnalysis<'a> {
        UnusedCodeAnalysis { c, step: StepState::default(), refs: Vec::new(), index: HashMap::new() }
    }
}

impl CompilerStep for UnusedCodeAnalysis<'_> {
    fn run(&mut self) -> CResult<()> {
        self.refs.clear();
        self.index.clear();
        let kit = self.c.ast.unwrap_or_else(|| throw("java.lang.NullPointerException", "compiler.ast"));
        walk_ast(self, kit, WALK_TO_EXPRS)?;
        self.log_unused();
        self.refs.clear();
        self.index.clear();
        Ok(())
    }
}

impl UnusedCodeAnalysis<'_> {
    fn contains_key(&self, n: Node) -> bool {
        self.index.contains_key(&n)
    }

    /// `refs.put(n, referenced ? n : null)`
    fn put(&mut self, n: Node, referenced: bool) {
        match self.index.get(&n) {
            Some(&i) => self.refs[i].1 = referenced,
            None => {
                self.index.insert(n, self.refs.len());
                self.refs.push((n, referenced));
            }
        }
    }

    fn mark_type(&mut self, t: Option<TypeRef>) {
        let t = match t {
            None => return,
            Some(t) => t,
        };
        if !self.c.ns.t(t).is_internal() {
            return;
        }
        if let TypeRef::Def(id) = t {
            self.put(Node::Type(id), true);
        }
    }

    fn mark_method(&mut self, m: Option<SlotRef>) {
        let m = match m {
            None => return,
            Some(m) => m,
        };
        let v = self.c.ns.s(m);
        if v.is_public() || v.is_protected() {
            return;
        }
        if let SlotRef::Def(id) = m {
            self.put(Node::Slot(id), true);
        }
    }

    fn mark_field(&mut self, f: Option<SlotRef>) {
        let f = match f {
            None => return,
            Some(f) => f,
        };
        let v = self.c.ns.s(f);
        if v.is_public() || v.is_protected() {
            return;
        }
        let id = match f {
            SlotRef::Def(id) => id,
            SlotRef::Ir(_) => return,
        };
        if let Some(cm) = self.step.cur_method {
            if self.c.ns.s(SlotRef::Def(cm)).is_instance_init() {
                return;
            }
        }
        self.put(Node::Slot(id), true);
    }

    fn node_loc(&self, n: Node) -> &Location {
        match n {
            Node::Type(t) => self.c.ns.ast.type_def(t).loc(),
            Node::Slot(s) => self.c.ns.ast.slot(s).loc(),
        }
    }

    fn log_unused(&mut self) {
        let mut nodes: Vec<(Node, bool)> = self.refs.clone();
        nodes.sort_by(|a, b| self.node_loc(a.0).compare_to(self.node_loc(b.0)));

        for (node, referenced) in nodes {
            if referenced {
                continue;
            }
            match node {
                Node::Type(t) => {
                    let td = self.c.ns.ast.type_def(t);
                    let msg = format!("internal class '{}' is not used", td.qname);
                    let loc = td.loc().clone();
                    self.c.warn_loc(&msg, Some(&loc));
                }
                Node::Slot(s) => {
                    if !self.c.ns.s(SlotRef::Def(s)).is_method() {
                        continue;
                    }
                    let v = self.c.ns.s(SlotRef::Def(s));
                    let scope = if v.is_internal() { "internal" } else { "private" };
                    let msg = format!("{} method '{}' is not used", scope, v.qname());
                    let loc = self.c.ns.ast.slot(s).loc().clone();
                    self.c.warn_loc(&msg, Some(&loc));
                }
            }
        }
    }
}

impl AstVisitor for UnusedCodeAnalysis<'_> {
    fn ns(&mut self) -> &mut Namespace {
        &mut self.c.ns
    }

    fn enter_type(&mut self, t: TypeDefId) -> CResult<()> {
        self.step.enter_type(t);
        if self.c.ns.t(TypeRef::Def(t)).is_internal() && !self.contains_key(Node::Type(t)) {
            self.put(Node::Type(t), false);
        }
        Ok(())
    }

    fn exit_type(&mut self, _t: TypeDefId) -> CResult<()> {
        self.step.exit_type();
        Ok(())
    }

    fn enter_method(&mut self, m: SlotDefId) -> CResult<()> {
        self.step.enter_method(&self.c.ns, m);
        let v = self.c.ns.s(SlotRef::Def(m));
        let tracked = v.is_internal() || v.is_private();
        let q = v.qname();
        let always = q == "sys::Sys.malloc" || q == "sys::Sys.free";
        if tracked && !self.contains_key(Node::Slot(m)) {
            self.put(Node::Slot(m), false);
        }

        // Always consider these referenced
        if always {
            self.put(Node::Slot(m), true);
        }
        Ok(())
    }

    fn enter_field(&mut self, f: SlotDefId) -> CResult<()> {
        self.step.enter_field(&self.c.ns, f);
        let v = self.c.ns.s(SlotRef::Def(f));
        let tracked = v.is_internal() || v.is_private();
        if tracked && !self.contains_key(Node::Slot(f)) {
            self.put(Node::Slot(f), false);
        }
        let ty = self.c.ns.ast.field(f).ty;
        self.mark_type(Some(ty));
        Ok(())
    }

    fn expr(&mut self, e: ExprId) -> CResult<ExprId> {
        let x = self.c.ns.ast.expr(e);
        let id = x.id;
        match id {
            expr::CALL => {
                let m = match &x.kind {
                    ExprKind::Call { method, .. } => *method,
                    other => throw("java.lang.ClassCastException", other.class_name()),
                };
                self.mark_method(m);
            }
            expr::CAST => {
                let t = x.ty;
                self.mark_type(t);
            }
            expr::FIELD => {
                let f = match &x.kind {
                    ExprKind::Field { field, .. } => *field,
                    other => throw("java.lang.ClassCastException", other.class_name()),
                };
                self.mark_field(Some(f));
            }
            expr::LOCAL => {
                let t = x.ty;
                self.mark_type(t);
            }
            expr::SLOT_LITERAL => {
                let s = x.as_slot();
                let p = self.c.ns.s(s).parent();
                self.mark_type(Some(p));
            }
            expr::STATIC_TYPE => {
                let t = x.ty;
                self.mark_type(t);
            }
            expr::TYPE_LITERAL => {
                let t = x.as_type();
                self.mark_type(Some(t));
            }
            _ => {}
        }
        Ok(e)
    }

    fn exit_method(&mut self, m: SlotDefId) -> CResult<()> {
        // Mark return type and parameter types as referenced
        let ret = self.c.ns.ast.method(m).ret;
        self.mark_type(Some(ret));

        let param_types = self.c.ns.s(SlotRef::Def(m)).param_types();
        for p in param_types {
            self.mark_type(Some(p));
        }

        self.step.exit_method();
        Ok(())
    }
}
