//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   16 Aug 06  Brian Frank  Creation
//

//! Port of `sedonac.ast.AstWriter` and of the AST nodes' `write(AstWriter)` / `dump()`
//! methods (debug output of the parser, used by the parser tests), plus the bodies of the
//! nodes' `toString()` and `maxStack()` that need the namespace.
//!
//! `toString()` of an `Expr.Literal` is `toCodeString()`, which throws for some values
//! (e.g. a string holding a control character).  The `try_*` forms return that exception
//! after writing what the Java `PrintWriter` would have printed before it; the plain forms
//! panic with it (the Java exception escaping).

use super::{expr, BlockId, ExprId, ExprKind, KitDefId, SlotDefId, SlotDefKind, StmtId, StmtKind, TypeDefId};
use crate::namespace::{slot, throw, Namespace, SlotRef, TypeRef};
use sedona::util::{text_util, Exception};

/// `AstWriter extends PrintWriter`: collects the text in a `String`.
#[derive(Debug, Default)]
pub struct AstWriter {
    pub out: String,
    pub indent: i32,
}

impl AstWriter {
    pub fn new() -> AstWriter {
        AstWriter::default()
    }

    /// `w(Object)` / `w(boolean)`: `print(s)`.
    pub fn w(&mut self, s: impl std::fmt::Display) -> &mut AstWriter {
        use std::fmt::Write;
        let _ = write!(self.out, "{}", s);
        self
    }

    /// `indent()`: two spaces per level.
    pub fn indent(&mut self) -> &mut AstWriter {
        let spaces = text_util::get_spaces(self.indent * 2);
        self.w(spaces)
    }

    /// `nl()`
    pub fn nl(&mut self) -> &mut AstWriter {
        self.w("\n")
    }
}

type JResult<T> = Result<T, Exception>;

/// Java `"" + obj` of a possibly-null type.
fn type_str(ns: &Namespace, t: Option<TypeRef>) -> String {
    match t {
        Some(t) => ns.t(t).to_string(),
        None => "null".to_string(),
    }
}

impl Namespace {
    ////////////////////////////////////////////////////////////////
    // toString
    ////////////////////////////////////////////////////////////////

    /// `Expr.toString()` as a `Result` (a literal's `toCodeString()` can throw).
    pub fn try_expr_to_string(&self, e: ExprId) -> JResult<String> {
        let x = self.ast.expr(e);
        Ok(match &x.kind {
            ExprKind::Literal { .. } => self.expr_to_code_string(e)?,
            ExprKind::Unary { op, operand } => {
                let op = op.to_string_checked()?;
                let operand = self.try_expr_to_string(*operand)?;
                if x.is_postfix() {
                    operand + &op
                } else {
                    op + &operand
                }
            }
            ExprKind::Binary { op, lhs, rhs } => {
                format!("({} {} {})", self.try_expr_to_string(*lhs)?, op.to_string_checked()?, self.try_expr_to_string(*rhs)?)
            }
            ExprKind::Cond { op, operands } => {
                let mut s = String::from("(");
                for (i, o) in operands.iter().enumerate() {
                    if i > 0 {
                        s.push(' ');
                        s.push_str(&op.to_string_checked()?);
                        s.push(' ');
                    }
                    s.push_str(&self.try_expr_to_string(*o)?);
                }
                s.push(')');
                s
            }
            ExprKind::Ternary { cond, true_expr, false_expr } => format!(
                "({} ? {} : {})",
                self.try_expr_to_string(*cond)?,
                self.try_expr_to_string(*true_expr)?,
                self.try_expr_to_string(*false_expr)?
            ),
            ExprKind::Name(_) | ExprKind::Param { .. } | ExprKind::Local { .. } | ExprKind::Field { .. } => self.name_to_string(e)?,
            ExprKind::Call { args, .. } => {
                let mut s = self.name_to_string(e)?;
                s.push('(');
                for (i, a) in self.ast.expr_list(*args).iter().enumerate() {
                    if i > 0 {
                        s.push_str(", ");
                    }
                    s.push_str(&self.try_expr_to_string(*a)?);
                }
                s.push(')');
                s
            }
            ExprKind::This => "this".to_string(),
            ExprKind::Super => "super".to_string(),
            ExprKind::Index { target, index } => {
                format!("{}[{}]", self.try_expr_to_string(*target)?, self.try_expr_to_string(*index)?)
            }
            ExprKind::Cast { target } => format!("({}){}", type_str(self, x.ty), self.try_expr_to_string(*target)?),
            ExprKind::InitArray { .. } => "{...}".to_string(),
            ExprKind::InitVirt => format!("InitVirt {}", type_str(self, x.ty)),
            ExprKind::InitComp => format!("InitComp {}", type_str(self, x.ty)),
            ExprKind::StaticType => match x.ty {
                Some(t) => self.t(t).to_string(),
                None => return Err(Exception::bare("java.lang.NullPointerException")),
            },
            ExprKind::Interpolation { parts, .. } => {
                let mut s = String::from("\"");
                for part in parts {
                    if self.ast.expr(*part).id == expr::STR_LITERAL {
                        s.push_str(&self.try_expr_to_string(*part)?);
                    } else {
                        s.push_str("${");
                        s.push_str(&self.try_expr_to_string(*part)?);
                        s.push('}');
                    }
                }
                s.push('"');
                s
            }
            ExprKind::New { of, array_length } => {
                let mut s = format!("new {}", self.t(*of));
                match array_length {
                    Some(len) => {
                        s.push('[');
                        s.push_str(&self.try_expr_to_string(*len)?);
                        s.push(']');
                    }
                    None => s.push_str("()"),
                }
                s
            }
            ExprKind::Delete { target } => format!("delete {}", self.try_expr_to_string(*target)?),
        })
    }

    /// `Expr.Name.toString()` (also `Param`, `Local`, `Field` and the start of `Call`).
    fn name_to_string(&self, e: ExprId) -> JResult<String> {
        let n = self.ast.expr(e).kind.name_expr().unwrap_or_else(|| unreachable!());
        Ok(match n.target {
            None => n.name.clone(),
            Some(t) => {
                let t = self.try_expr_to_string(t)?;
                if n.safe_nav {
                    format!("{}?.{}", t, n.name)
                } else {
                    format!("{}.{}", t, n.name)
                }
            }
        })
    }

    /// `FieldDef.toString()` / `MethodDef.toString()` as a `Result`.
    pub fn try_slot_def_to_string(&self, s: SlotDefId) -> JResult<String> {
        let d = self.ast.slot(s);
        let mut out = String::new();
        if (d.flags & slot::STATIC) != 0 {
            out.push_str("static ");
        }
        match &d.kind {
            SlotDefKind::Field(f) => {
                if (d.flags & slot::INLINE) != 0 {
                    out.push_str("inline ");
                }
                out.push_str(&self.t(f.ty).to_string());
                if let Some(args) = f.ctor_args {
                    out.push('(');
                    for (i, a) in self.ast.expr_list(args).iter().enumerate() {
                        if i > 0 {
                            out.push(',');
                        }
                        out.push_str(&self.try_expr_to_string(*a)?);
                    }
                    out.push(')');
                }
                out.push(' ');
                out.push_str(&d.name);
                if let Some(init) = f.init {
                    out.push_str(" = ");
                    out.push_str(&self.try_expr_to_string(init)?);
                }
                if f.ctor_length_param > 0 {
                    out.push_str(" // ctorLengthParam=");
                    out.push_str(&f.ctor_length_param.to_string());
                }
            }
            SlotDefKind::Method(m) => {
                out.push_str(&self.t(m.ret).to_string());
                out.push(' ');
                out.push_str(&d.name);
                out.push('(');
                for (i, p) in m.params.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    out.push_str(&self.param_def_to_string(*p));
                }
                out.push(')');
            }
        }
        Ok(out)
    }

    /// `ParamDef.toString()`: `"<type> <name>"`.
    pub fn param_def_to_string(&self, p: super::ParamDefId) -> String {
        let p = self.ast.param(p);
        format!("{} {}", self.t(p.ty), p.name)
    }

    /// `Stmt.LocalDef.toString()`: `"<type> <name>"`.
    pub fn local_def_to_string(&self, s: StmtId) -> String {
        let l = self.ast.local_def(s);
        format!("{} {}", self.t(l.ty), l.name)
    }

    ////////////////////////////////////////////////////////////////
    // maxStack
    ////////////////////////////////////////////////////////////////

    fn ty_of(&self, e: ExprId) -> TypeRef {
        self.ast.expr(e).ty.unwrap_or_else(|| throw("java.lang.NullPointerException", "Expr.type"))
    }

    fn wide_size(&self, t: TypeRef) -> i32 {
        if self.t(t).is_wide() {
            2
        } else {
            1
        }
    }

    /// `Expr.maxStack()` of every subclass (the body of [`Namespace::expr_max_stack`]).
    pub(crate) fn expr_max_stack_impl(&self, e: ExprId) -> i32 {
        let x = self.ast.expr(e);
        match &x.kind {
            ExprKind::Literal { .. } => self.wide_size(self.ty_of(e)),
            ExprKind::Unary { operand, .. } => {
                let mut s = self.expr_max_stack_impl(*operand);
                if x.id == expr::COND_NOT {
                    s += 1;
                }
                if x.is_incr_decr() {
                    s += if self.t(self.ty_of(e)).is_wide() { 4 } else { 2 };
                }
                s
            }
            ExprKind::Binary { lhs, rhs, .. } => {
                let mut s = self.expr_max_stack_impl(*lhs) + self.expr_max_stack_impl(*rhs);
                if x.is_assign() {
                    s += self.wide_size(self.ty_of(e)); // for x += y assignments
                }
                s
            }
            ExprKind::Cond { operands, .. } => operands.iter().map(|o| self.expr_max_stack_impl(*o)).sum(),
            ExprKind::Ternary { cond, true_expr, false_expr } => self
                .expr_max_stack_impl(*cond)
                .max(self.expr_max_stack_impl(*true_expr).max(self.expr_max_stack_impl(*false_expr))),
            ExprKind::Name(_) => self.name_max_stack(e),
            ExprKind::Param { .. } | ExprKind::Local { .. } => self.wide_size(self.ty_of(e)),
            ExprKind::This | ExprKind::Super => 1,
            ExprKind::Field { .. } => {
                let base = self.name_max_stack(e);
                let t = self.ty_of(e);
                let mut s = self.wide_size(t);
                if self.t(t).is_byte() || self.t(t).is_short() {
                    s += 1; // and mask in Java
                }
                base.max(s)
            }
            ExprKind::Index { target, index } => self.expr_max_stack_impl(*target) + self.expr_max_stack_impl(*index),
            ExprKind::Call { args, method, .. } => {
                let mut stack = self.name_max_stack(e);
                for a in self.ast.expr_list(*args) {
                    stack += self.expr_max_stack_impl(*a);
                }

                if x.id == expr::PROP_SET {
                    // if leave (which gets cleared in CodeAsm)
                    stack += self.wide_size(self.ty_of(e));
                }

                let m: SlotRef = method.unwrap_or_else(|| throw("java.lang.NullPointerException", "Call.method"));
                let ret = self.s(m).return_type();
                if !self.t(ret).is_void() {
                    stack = stack.max(self.wide_size(ret));
                }
                stack
            }
            ExprKind::Cast { target } => {
                let mut s = self.expr_max_stack_impl(*target);
                if self.t(self.ty_of(e)).is_wide() {
                    s = s.max(2);
                }
                s
            }
            ExprKind::InitArray { .. } => 4,
            ExprKind::InitVirt | ExprKind::InitComp => 2,
            ExprKind::StaticType => 0,
            ExprKind::Interpolation { parts, .. } => parts.iter().map(|p| self.expr_max_stack_impl(*p)).sum(),
            ExprKind::New { .. } => 2,
            ExprKind::Delete { target } => self.expr_max_stack_impl(*target),
        }
    }

    /// `Expr.Name.maxStack()`
    fn name_max_stack(&self, e: ExprId) -> i32 {
        let n = self.ast.expr(e).kind.name_expr().unwrap_or_else(|| unreachable!());
        let mut s = match n.target {
            None => 0,
            Some(t) => self.expr_max_stack_impl(t),
        };
        if n.safe_nav {
            s += 1;
        }
        s
    }

    /// `Stmt.maxStack()` of every subclass (the body of [`Namespace::stmt_max_stack`]).
    pub(crate) fn stmt_max_stack_impl(&self, s: StmtId) -> i32 {
        let opt = |e: &Option<ExprId>| e.map(|e| self.expr_max_stack_impl(e)).unwrap_or(0);
        let req = |e: &Option<ExprId>| match e {
            Some(e) => self.expr_max_stack_impl(*e),
            None => throw("java.lang.NullPointerException", "cond"),
        };
        match &self.ast.stmt(s).kind {
            StmtKind::ExprStmt { expr } => self.expr_max_stack_impl(*expr),
            StmtKind::LocalDef(l) => opt(&l.init),
            StmtKind::Return { expr, .. } => opt(expr),
            StmtKind::If { cond, true_block, false_block } => {
                let c = self.expr_max_stack_impl(*cond);
                let t = self.block_max_stack(*true_block);
                let f = false_block.map(|b| self.block_max_stack(b)).unwrap_or(0);
                c.max(t).max(f)
            }
            StmtKind::For { init, cond, update, block } => {
                let i = init.map(|s| self.stmt_max_stack_impl(s)).unwrap_or(0);
                let c = opt(cond);
                let u = opt(update);
                let b = self.block_max_stack(*block);
                i.max(c).max(u.max(b))
            }
            StmtKind::Foreach { array, length, block, .. } => {
                let a = self.expr_max_stack_impl(*array);
                let l = opt(length);
                let b = self.block_max_stack(*block);
                (a + l + 2).max(b)
            }
            StmtKind::While { cond, block } | StmtKind::DoWhile { cond, block } => {
                let c = req(cond);
                let b = self.block_max_stack(*block);
                c.max(b)
            }
            StmtKind::Break | StmtKind::Continue | StmtKind::Goto { .. } => 0,
            StmtKind::Assert { cond } => self.expr_max_stack_impl(*cond),
            StmtKind::Switch { cond, cases, default_block } => {
                let mut x = self.expr_max_stack_impl(*cond);
                for c in cases {
                    x = x.max(c.block.map(|b| self.block_max_stack(b)).unwrap_or(0));
                }
                if let Some(d) = default_block {
                    x = x.max(self.block_max_stack(*d));
                }
                x
            }
        }
    }

    ////////////////////////////////////////////////////////////////
    // write
    ////////////////////////////////////////////////////////////////

    /// `KitDef.write(out)`
    pub fn write_kit_def(&self, out: &mut AstWriter, k: KitDefId) {
        self.try_write_kit_def(out, k).unwrap_or_else(|e| super::expr::rethrow(e))
    }

    pub fn try_write_kit_def(&self, out: &mut AstWriter, k: KitDefId) -> JResult<()> {
        let kit = self.ast.kit(k);
        out.w("kit ").w(&kit.name).nl();
        out.w("  vendor:        ").w(&kit.vendor).nl();
        let version = match &kit.version {
            Some(v) => v.to_string(),
            None => "null".to_string(),
        };
        out.w("  version:       ").w(version).nl();
        out.w("  description:   ").w(&kit.description).nl();
        out.w("  includeSource: ").w(kit.include_source).nl();
        out.w("  doc:           ").w(kit.doc).nl();
        out.nl();
        for t in &kit.types {
            self.try_write_type_def(out, *t)?;
        }
        Ok(())
    }

    /// `TypeDef.write(out)`
    pub fn write_type_def(&self, out: &mut AstWriter, t: TypeDefId) {
        self.try_write_type_def(out, t).unwrap_or_else(|e| super::expr::rethrow(e))
    }

    pub fn try_write_type_def(&self, out: &mut AstWriter, t: TypeDefId) -> JResult<()> {
        let def = self.ast.type_def(t);
        out.w("class ").w(&def.qname).nl();
        out.w("{").nl();
        for (i, s) in def.slots.iter().enumerate() {
            if let SlotRef::Def(s) = s {
                if i > 0 {
                    out.nl();
                }
                out.indent += 1;
                let r = self.try_write_slot_def(out, *s);
                if r.is_err() {
                    return r;
                }
                out.indent -= 1;
            }
        }
        out.w("}").nl();
        Ok(())
    }

    /// `FieldDef.write(out)` / `MethodDef.write(out)`
    pub fn write_slot_def(&self, out: &mut AstWriter, s: SlotDefId) {
        self.try_write_slot_def(out, s).unwrap_or_else(|e| super::expr::rethrow(e))
    }

    pub fn try_write_slot_def(&self, out: &mut AstWriter, s: SlotDefId) -> JResult<()> {
        out.indent();
        let str = self.try_slot_def_to_string(s)?;
        out.w(str).nl();
        if let SlotDefKind::Method(m) = &self.ast.slot(s).kind {
            if let Some(code) = m.code {
                self.try_write_block(out, code, true)?;
            }
        }
        Ok(())
    }

    /// `Block.write(out, braces)`
    pub fn write_block(&self, out: &mut AstWriter, b: BlockId, braces: bool) {
        self.try_write_block(out, b, braces).unwrap_or_else(|e| super::expr::rethrow(e))
    }

    pub fn try_write_block(&self, out: &mut AstWriter, b: BlockId, braces: bool) -> JResult<()> {
        if braces {
            out.indent().w("{").nl();
        }
        out.indent += 1;
        for s in &self.ast.block(b).stmts {
            if let Some(label) = &self.ast.stmt(*s).label {
                out.indent().w(label).w(": ").nl();
            }
            self.try_write_stmt(out, *s)?;
        }
        out.indent -= 1;
        if braces {
            out.indent().w("}").nl();
        }
        Ok(())
    }

    /// `Stmt.write(out)` (each subclass)
    pub fn write_stmt(&self, out: &mut AstWriter, s: StmtId) {
        self.try_write_stmt(out, s).unwrap_or_else(|e| super::expr::rethrow(e))
    }

    pub fn try_write_stmt(&self, out: &mut AstWriter, s: StmtId) -> JResult<()> {
        let es = |e: ExprId| self.try_expr_to_string(e);
        match &self.ast.stmt(s).kind {
            StmtKind::ExprStmt { expr } => {
                out.indent();
                out.w(es(*expr)?).nl();
            }
            StmtKind::LocalDef(l) => {
                out.indent().w(self.t(l.ty)).w(" ").w(&l.name);
                if let Some(init) = l.init {
                    out.w(" = ");
                    out.w(es(init)?);
                }
                out.nl();
            }
            StmtKind::Return { expr, .. } => {
                out.indent().w("return ");
                if let Some(e) = expr {
                    out.w(es(*e)?);
                }
                out.nl();
            }
            StmtKind::If { cond, true_block, false_block } => {
                out.indent().w("if (");
                out.w(es(*cond)?).w(")").nl();
                self.try_write_block(out, *true_block, true)?;
                if let Some(f) = false_block {
                    out.indent().w("else").nl();
                    self.try_write_block(out, *f, true)?;
                }
            }
            StmtKind::For { init, cond, update, block } => {
                out.indent().w("for (");
                // w(init): Stmt.toString() is Object.toString() except for LocalDef
                if let Some(init) = init {
                    out.w(self.stmt_object_string(*init));
                }
                out.w("; ");
                if let Some(c) = cond {
                    out.w(es(*c)?);
                }
                out.w("; ");
                if let Some(u) = update {
                    out.w(es(*u)?);
                }
                out.w(")").nl();
                self.try_write_block(out, *block, true)?;
            }
            StmtKind::Foreach { local, array, length, block } => {
                out.indent().w("foreach (").w(self.local_def_to_string(*local)).w(" : ");
                out.w(es(*array)?);
                if let Some(l) = length {
                    out.w(", ");
                    out.w(es(*l)?);
                }
                out.w(")").nl();
                self.try_write_block(out, *block, true)?;
            }
            StmtKind::While { cond, block } => {
                out.indent().w("while (");
                out.w(self.opt_expr_string(*cond)?).w(")").nl();
                self.try_write_block(out, *block, true)?;
            }
            StmtKind::DoWhile { cond, block } => {
                out.indent().w("do").nl();
                self.try_write_block(out, *block, true)?;
                out.indent().w("while (");
                out.w(self.opt_expr_string(*cond)?).w(")").nl();
            }
            StmtKind::Break => {
                out.indent().w("break").nl();
            }
            StmtKind::Continue => {
                out.indent().w("continue").nl();
            }
            StmtKind::Assert { cond } => {
                out.indent().w("assert (");
                out.w(es(*cond)?).w(")").nl();
            }
            StmtKind::Goto { dest_label, .. } => {
                out.indent().w("goto ").w(dest_label).nl();
            }
            StmtKind::Switch { cond, cases, default_block } => {
                out.indent().w("switch (");
                out.w(es(*cond)?).w(")").nl();
                out.indent().w("{").nl();
                out.indent += 1;

                for c in cases {
                    self.try_write_case(out, c)?;
                }

                if let Some(d) = default_block {
                    out.indent().w("default:").nl();
                    self.try_write_block(out, *d, false)?;
                }

                out.indent -= 1;
                out.indent().w("}").nl();
            }
        }
        Ok(())
    }

    /// `Stmt.Case.write(out)` (also inlined in the `Switch` writer above)
    pub fn write_case(&self, out: &mut AstWriter, c: &super::stmt::Case) {
        self.try_write_case(out, c).unwrap_or_else(|e| super::expr::rethrow(e))
    }

    pub fn try_write_case(&self, out: &mut AstWriter, c: &super::stmt::Case) -> JResult<()> {
        out.indent().w("case:");
        out.w(self.try_expr_to_string(c.label)?).nl();
        if let Some(b) = c.block {
            self.try_write_block(out, b, false)?;
        }
        Ok(())
    }

    /// `Expr.write(out)`: `out.w(this)`
    pub fn write_expr(&self, out: &mut AstWriter, e: ExprId) {
        self.try_write_expr(out, e).unwrap_or_else(|e| super::expr::rethrow(e))
    }

    pub fn try_write_expr(&self, out: &mut AstWriter, e: ExprId) -> JResult<()> {
        out.w(self.try_expr_to_string(e)?);
        Ok(())
    }

    /// `FacetDef.write(out)`: `@name=` then `val.write(out)`
    pub fn write_facet_def(&self, out: &mut AstWriter, f: &super::FacetDef) {
        self.try_write_facet_def(out, f).unwrap_or_else(|e| super::expr::rethrow(e))
    }

    pub fn try_write_facet_def(&self, out: &mut AstWriter, f: &super::FacetDef) -> JResult<()> {
        out.w("@").w(&f.name).w("=");
        self.try_write_expr(out, f.val)
    }

    /// `ParamDef.write(out)`: `out.w(this)`
    pub fn write_param_def(&self, out: &mut AstWriter, p: super::ParamDefId) {
        out.w(self.param_def_to_string(p));
    }

    /// `NativeDef.write(out)`: `out.w(toString()).nl()`
    pub fn write_native_def(&self, out: &mut AstWriter, n: &super::NativeDef) {
        out.w(n).nl();
    }

    /// `AstNode.dump()`: write the node to a fresh `AstWriter` on stdout, e.g.
    /// `ns.dump(|ns, out| ns.write_type_def(out, t))`.
    pub fn dump(&self, write: impl FnOnce(&Namespace, &mut AstWriter)) {
        let mut out = AstWriter::new();
        write(self, &mut out);
        use std::io::Write;
        let stdout = std::io::stdout();
        let mut lock = stdout.lock();
        let _ = lock.write_all(out.out.as_bytes());
        let _ = lock.flush();
    }

    /// `"" + expr` of a possibly-null expression.
    fn opt_expr_string(&self, e: Option<ExprId>) -> JResult<String> {
        match e {
            Some(e) => self.try_expr_to_string(e),
            None => Ok("null".to_string()),
        }
    }

    /// `String.valueOf(stmt)`: `LocalDef` overrides `toString`; the other statements use
    /// `Object.toString()` (`class@identityHash`), which has no reproducible value: the
    /// class name is printed with `@` and the arena index.
    fn stmt_object_string(&self, s: StmtId) -> String {
        match &self.ast.stmt(s).kind {
            StmtKind::LocalDef(_) => self.local_def_to_string(s),
            other => format!("{}@{}", other.class_name(), s.index()),
        }
    }
}
