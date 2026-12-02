//
// Original Work:
//   Copyright (c) 2006, Brian Frank and Andy Frank
//
// Derivative Work:
//   Copyright (c) 2007 Tridium, Inc.
//   Licensed under the Academic Free License version 3.0
//
// History:
//   8 Mar 07  Brian Frank  Creation
//

//! Port of `sedonac.steps.CheckErrors`.

use crate::ast::ast_visitor::walk_ast;
use crate::ast::expr::rethrow;
use crate::ast::{expr, AstVisitor, ExprId, ExprKind, LiteralValue, SlotDefId, StmtId, StmtKind, TypeDefId, WALK_TO_EXPRS};
use crate::compiler::Compiler;
use crate::compiler_exception::CResult;
use crate::compiler_step::{CompilerStep, StepState};
use crate::location::Location;
use crate::namespace::{throw, type_util, Namespace, SlotRef, TypeRef};
use crate::parser::token::Token;
use crate::scode::scode;
use std::collections::HashSet;

/// CheckErrors is used to walk the entire AST down to leaf expressions
/// and perform as much of the error checking as possible in one single
/// step for batch error reporting.  A non-complete list of some of the
/// things we do in this step:
///  - flag checking for types and slots
///  - type checking
///  - coercion of null as bool, float
pub struct CheckErrors<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
    has_unsized_inline_array: bool,
    is_sys: bool,
}

impl<'a> CheckErrors<'a> {
    pub fn new(c: &'a mut Compiler) -> CheckErrors<'a> {
        let kit = c.ast.unwrap_or_else(|| throw("java.lang.NullPointerException", "compiler.ast"));
        let is_sys = c.ns.ast.kit(kit).name == "sys";
        CheckErrors { c, step: StepState::default(), has_unsized_inline_array: false, is_sys }
    }
}

impl CompilerStep for CheckErrors<'_> {
    fn run(&mut self) -> CResult<()> {
        self.c.log.debug("  CheckErrors");
        let kit = self.c.ast.unwrap_or_else(|| throw("java.lang.NullPointerException", "compiler.ast"));
        walk_ast(self, kit, WALK_TO_EXPRS)?;
        self.c.quit_if_errors()
    }
}

fn npe(what: &str) -> ! {
    throw("java.lang.NullPointerException", what)
}

fn cce(kind: &ExprKind, to: &str) -> ! {
    // Java 21's message; both classes are in the compiler's unnamed module
    let (from, to) = (kind.class_name(), format!("sedonac.ast.Expr${}", to));
    throw(
        "java.lang.ClassCastException",
        format!("class {from} cannot be cast to class {to} ({from} and {to} are in unnamed module of loader 'app')"),
    )
}

impl AstVisitor for CheckErrors<'_> {
    fn ns(&mut self) -> &mut Namespace {
        &mut self.c.ns
    }

    ////////////////////////////////////////////////////////////////
    // Type
    ////////////////////////////////////////////////////////////////

    fn enter_type(&mut self, t: TypeDefId) -> CResult<()> {
        self.step.enter_type(t);
        self.has_unsized_inline_array = false;
        self.check_type_flags(t);
        self.check_base(t);
        self.check_abstract_methods(t);
        Ok(())
    }

    fn exit_type(&mut self, _t: TypeDefId) -> CResult<()> {
        self.step.exit_type();
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // Field
    ////////////////////////////////////////////////////////////////

    fn enter_field(&mut self, f: SlotDefId) -> CResult<()> {
        self.step.enter_field(&self.c.ns, f);
        self.check_protection_flags(f);
        self.check_field_flags(f);
        self.check_field_init(f);
        self.check_field_define(f);
        self.check_field_prop(f);
        self.check_field_array(f);
        self.check_field_ctor(f);
        self.check_field_depend(f);
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // Method
    ////////////////////////////////////////////////////////////////

    fn enter_method(&mut self, m: SlotDefId) -> CResult<()> {
        self.step.enter_method(&self.c.ns, m);
        self.check_protection_flags(m);
        self.check_method_flags(m);
        self.check_method_max(m);
        self.check_method_valid_vars(m);
        self.check_method_action(m);
        self.check_method_ctor(m);
        self.check_method_depend(m);
        Ok(())
    }

    fn exit_method(&mut self, _m: SlotDefId) -> CResult<()> {
        self.step.exit_method();
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // Statements
    ////////////////////////////////////////////////////////////////

    fn enter_stmt(&mut self, s: StmtId) -> CResult<()> {
        let kind = self.c.ns.ast.stmt(s).kind.clone();
        match kind {
            StmtKind::ExprStmt { expr } => self.check_expr_stmt(expr),
            StmtKind::LocalDef(_) => self.check_local_def(s),
            StmtKind::If { cond, .. } => self.check_cond(cond, "If condition"),
            StmtKind::For { cond, .. } => {
                if let Some(cond) = cond {
                    self.check_cond(cond, "For condition");
                }
            }
            StmtKind::Foreach { local, array, length, .. } => self.check_foreach(local, array, length),
            StmtKind::While { cond, .. } => self.check_cond(cond.unwrap_or_else(|| npe("While.cond")), "While condition"),
            StmtKind::DoWhile { cond, .. } => self.check_cond(cond.unwrap_or_else(|| npe("DoWhile.cond")), "Do/while condition"),
            // use of break / continue inside a loop checked in CodeAsm
            StmtKind::Break | StmtKind::Continue => {}
            StmtKind::Return { expr, .. } => self.check_return(s, expr),
            StmtKind::Assert { cond } => self.check_cond(cond, "Assert condition"),
            StmtKind::Switch { cond, cases, .. } => {
                let labels: Vec<ExprId> = cases.iter().map(|c| c.label).collect();
                self.check_switch(cond, labels);
            }
            StmtKind::Goto { .. } => {}
        }
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // Expr
    ////////////////////////////////////////////////////////////////

    fn expr(&mut self, e: ExprId) -> CResult<ExprId> {
        match self.c.ns.ast.expr(e).id {
            expr::TYPE_LITERAL => self.check_type_literal(e),
            expr::NEGATE => self.check_numeric_unary(e),
            expr::COND_NOT => self.check_bool(e),
            expr::BIT_NOT => self.check_integer_or_long_unary(e),
            expr::PRE_INCR | expr::PRE_DECR | expr::POST_INCR | expr::POST_DECR => self.check_incr(e),
            expr::COND_OR | expr::COND_AND => self.check_bools(e),
            expr::EQ | expr::NOT_EQ => self.check_equality(e),
            expr::GT | expr::GT_EQ | expr::LT | expr::LT_EQ => self.check_compare(e),
            expr::BIT_OR | expr::BIT_XOR | expr::BIT_AND => self.check_bool_or_bitwise(e),
            expr::LSHIFT | expr::RSHIFT => self.check_shift(e),
            expr::MUL | expr::DIV | expr::MOD | expr::ADD | expr::SUB => self.check_math(e),

            expr::PROP_ASSIGN | expr::ASSIGN => {
                self.check_assign(e);
                self.check_prop_assign(e);
            }
            expr::ASSIGN_ADD | expr::ASSIGN_SUB | expr::ASSIGN_MUL | expr::ASSIGN_DIV | expr::ASSIGN_MOD => {
                self.check_math(e);
                self.check_prop_assign(e);
                let lhs = self.bin(e).1;
                self.check_assignable_expr(lhs);
            }
            expr::ASSIGN_BIT_OR | expr::ASSIGN_BIT_XOR | expr::ASSIGN_BIT_AND => {
                self.check_bool_or_bitwise(e);
                self.check_prop_assign(e);
                let lhs = self.bin(e).1;
                self.check_assignable_expr(lhs);
            }
            expr::ASSIGN_LSHIFT | expr::ASSIGN_RSHIFT => {
                self.check_shift(e);
                self.check_prop_assign(e);
                let lhs = self.bin(e).1;
                self.check_assignable_expr(lhs);
            }
            expr::ELVIS => self.check_elvis(e),
            expr::TERNARY => self.check_ternary(e),
            expr::THIS => self.check_this_super(e, "this"),
            expr::SUPER => self.check_this_super(e, "super"),
            expr::FIELD => self.check_field(e),
            expr::INDEX => self.check_index(e),
            expr::CAST => self.check_cast(e),
            expr::CALL => self.check_call(e),
            expr::INTERPOLATION => self.check_interpolation(e),
            expr::NEW | expr::DELETE => self.check_heap(e),
            _ => {}
        }
        Ok(e)
    }
}

impl CheckErrors<'_> {
    ////////////////////////////////////////////////////////////////
    // Helpers
    ////////////////////////////////////////////////////////////////

    fn err(&mut self, msg: String, loc: &Location) {
        self.c.err_loc(&msg, Some(loc.clone()));
    }

    fn warn(&mut self, msg: &str, loc: &Location) {
        self.c.warn_loc(msg, Some(loc));
    }

    /// `Display` of a type (`Type.toString()`).
    fn ts(&self, t: TypeRef) -> String {
        self.c.ns.t(t).to_string()
    }

    /// `expr.type` (a null type is an NPE wherever the original dereferences it).
    fn ty(&self, e: ExprId) -> TypeRef {
        self.c.ns.ast.expr(e).ty.unwrap_or_else(|| npe("Expr.type"))
    }

    /// `String.valueOf(expr.type)`
    fn ty_str(&self, e: ExprId) -> String {
        match self.c.ns.ast.expr(e).ty {
            None => "null".to_string(),
            Some(t) => self.ts(t),
        }
    }

    fn loc_of(&self, e: ExprId) -> Location {
        self.c.ns.ast.expr(e).loc.clone()
    }

    fn cur_type(&self) -> TypeDefId {
        self.step.cur_type.unwrap_or_else(|| npe("curType"))
    }

    /// `Unary`: (op, operand)
    fn unary(&self, e: ExprId) -> (Token, ExprId) {
        match &self.c.ns.ast.expr(e).kind {
            ExprKind::Unary { op, operand } => (op.clone(), *operand),
            other => cce(other, "Unary"),
        }
    }

    /// `Binary`: (op, lhs, rhs)
    fn bin(&self, e: ExprId) -> (Token, ExprId, ExprId) {
        match &self.c.ns.ast.expr(e).kind {
            ExprKind::Binary { op, lhs, rhs } => (op.clone(), *lhs, *rhs),
            other => cce(other, "Binary"),
        }
    }

    fn is_null_literal(&mut self, e: ExprId, t: TypeRef) -> bool {
        self.c.ns.expr_is_null_literal(e, t)
    }

    fn kit_name_of(&self, t: TypeRef) -> String {
        let k = self.c.ns.t(t).kit().unwrap_or_else(|| npe("Type.kit()"));
        self.c.ns.k(k).name().to_string()
    }

    fn cur_kit_name(&self) -> String {
        let ct = self.cur_type();
        let kit = self.c.ns.ast.type_def(ct).kit;
        self.c.ns.ast.kit(kit).name.clone()
    }

    ////////////////////////////////////////////////////////////////
    // Type
    ////////////////////////////////////////////////////////////////

    fn check_type_flags(&mut self, t: TypeDefId) {
        let loc = self.c.ns.ast.type_def(t).loc().clone();
        let v = self.c.ns.t(TypeRef::Def(t));
        if v.is_abstract() && v.is_final() {
            self.err("Invalid combination of 'abstract' and 'final' modifiers".to_string(), &loc);
        }
    }

    fn check_base(&mut self, t: TypeDefId) {
        let base = match self.c.ns.ast.type_def(t).base {
            None => return,
            Some(b) => b,
        };
        let loc = self.c.ns.ast.type_def(t).loc().clone();

        if self.c.ns.t(base).is_final() {
            self.err(format!("Cannot extend final class '{}'", self.ts(base)), &loc);
        }

        if self.c.ns.t(base).is_internal() && self.kit_name_of(base) != self.kit_name_of(TypeRef::Def(t)) {
            self.err(format!("Cannot extend internal class '{}'. Not in same kit.", self.ts(base)), &loc);
        }

        self.check_depend(base, &loc);
    }

    fn check_abstract_methods(&mut self, t: TypeDefId) {
        let tr = TypeRef::Def(t);
        if self.c.ns.t(tr).is_abstract() {
            return;
        }

        // if not abstract make sure all methods are concrete
        let slots = self.c.ns.t(tr).slots();
        let (name, loc) = {
            let td = self.c.ns.ast.type_def(t);
            (td.name.clone(), td.loc().clone())
        };
        for slot in slots {
            let sv = self.c.ns.s(slot);
            if !sv.is_abstract() {
                continue;
            }
            if sv.parent() == tr {
                self.err(format!("Class '{}' must be abstract since it contains abstract methods", name), &loc);
                return;
            } else {
                let q = sv.qname().to_string();
                self.err(format!("Concrete class '{}' must override '{}'", name, q), &loc);
            }
        }
    }

    fn is_test_only(&self, t: TypeRef) -> bool {
        type_util::is_test_only(&self.c.ns, t).unwrap_or_else(|e| rethrow(e))
    }

    fn check_depend(&mut self, used_type: TypeRef, loc: &Location) {
        let cur = TypeRef::Def(self.cur_type());
        if !self.is_test_only(cur) && self.is_test_only(used_type) {
            let msg = format!(
                "Runtime class '{}' cannot depend on test class '{}'",
                self.c.ns.t(cur).qname(),
                self.c.ns.t(used_type).qname()
            );
            self.err(msg, loc);
        }
    }

    ////////////////////////////////////////////////////////////////
    // Field
    ////////////////////////////////////////////////////////////////

    fn check_field_flags(&mut self, f: SlotDefId) {
        let ty = self.c.ns.ast.field(f).ty;
        let loc = self.c.ns.ast.slot(f).loc().clone();
        let v = self.c.ns.s(SlotRef::Def(f));
        let (is_abstract, is_virtual, is_native, is_override, is_action) =
            (v.is_abstract(), v.is_virtual(), v.is_native(), v.is_override(), v.is_action());
        let (is_define, is_inline, is_property, is_static, is_const, is_public) =
            (v.is_define(), v.is_inline(), v.is_property(), v.is_static(), v.is_const(), v.is_public());

        if is_abstract {
            self.err("Cannot use 'abstract' modifier on field".to_string(), &loc);
        } else if is_virtual {
            self.err("Cannot use 'virtual' modifier on field".to_string(), &loc);
        }
        if is_native {
            self.err("Cannot use 'native' modifier on field".to_string(), &loc);
        }
        if is_override {
            self.err("Cannot use 'override' modifier on field".to_string(), &loc);
        }
        if is_action {
            self.err("Cannot use 'action' modifier on field".to_string(), &loc);
        }

        if is_define && is_inline {
            self.err("Cannot use 'inline' modifier on define".to_string(), &loc);
        }

        if is_property {
            if is_static {
                self.err("Cannot use 'static' modifier on property".to_string(), &loc);
            }
            if is_const {
                self.err("Cannot use 'const' modifier on property".to_string(), &loc);
            }
            if !is_public {
                self.err("Properties must be public".to_string(), &loc);
            }
        }

        if is_const && !is_define && self.cur_kit_name() != "sys" {
            self.err("Only sys types may use 'const' modifier".to_string(), &loc);
        }

        if is_inline && self.c.ns.t(ty).is_abstract() {
            self.err("Cannot inline fields whose type is abstract".to_string(), &loc);
        }

        if is_inline && self.cur_kit_name() != "sys" {
            if self.c.ns.t(ty).is_primitive() {
                self.err(format!("Cannot use 'inline' modifier on '{}' field", self.ts(ty)), &loc);
            } else if self.c.ns.t(ty).is_const() {
                self.err(format!("Cannot use 'inline' modifier with const type '{}'", self.ts(ty)), &loc);
            }
        }
    }

    fn check_field_init(&mut self, f: SlotDefId) {
        let init = match self.c.ns.ast.field(f).init {
            None => return,
            Some(i) => i,
        };
        let ty = self.c.ns.ast.field(f).ty;
        let floc = self.c.ns.ast.slot(f).loc().clone();
        let is_inline = self.c.ns.s(SlotRef::Def(f)).is_inline();
        let init_id = self.c.ns.ast.expr(init).id;

        if init_id == expr::INIT_ARRAY {
            if !is_inline {
                self.err("Cannot use '{...}' initializer on non-inline field".to_string(), &floc);
            } else if !self.c.ns.t(ty).is_array() {
                self.err("Cannot use '{...}' initializer on non-array type field".to_string(), &floc);
            } else if !self.c.ns.t(self.c.ns.t(ty).array_of()).is_ref() {
                self.err(format!("Cannot use '{{...}}' initializer on '{}' field", self.ts(ty)), &floc);
            }
        }

        if init_id == expr::ARRAY_LITERAL {
            let iloc = self.loc_of(init);
            let array: Vec<LiteralValue> = self.c.ns.ast.expr(init).as_array().to_vec();
            if array.is_empty() {
                self.err("Cannot create empty array literal".to_string(), &iloc);
            }
            if !self.c.ns.t(ty).is_array() {
                self.err("Cannot use array literal with non-array type".to_string(), &iloc);
            }
            let of = self.c.ns.t(ty).array_of();
            for v in &array {
                if !self.is_array_literal_value_ok(of, v) {
                    let msg = format!(
                        "Invalid literal value {} for {} array literal",
                        type_util::to_code_string_safe(&self.c.ns, v),
                        self.ts(ty)
                    );
                    self.err(msg, &iloc);
                    break;
                }
            }
        }

        if self.c.ns.t(ty).is_buf() && is_inline {
            // Note: checkCall() will report this error.
            let args = match self.c.ns.ast.field(f).ctor_args {
                None => return,
                Some(l) => self.c.ns.ast.expr_list(l).clone(),
            };
            if args.is_empty() {
                return;
            }

            let max = self.c.ns.expr_to_int_literal(args[0]).unwrap_or_else(|| npe("Integer.intValue()"));
            let ns = &self.c.ns;
            let too_small = match init_id {
                // Note: STR_LITERAL check makes sure there is room for the null terminator
                expr::BUF_LITERAL => {
                    let lit = ns.expr_to_literal(init).unwrap_or_else(|| npe("toLiteral()"));
                    ns.ast.expr(lit).as_buf().size as i64 > max as i64
                }
                expr::STR_LITERAL => {
                    let lit = ns.expr_to_literal(init).unwrap_or_else(|| npe("toLiteral()"));
                    let s = ns.ast.expr(lit).as_string().unwrap_or_else(|| npe("asString()"));
                    sedona::util::java::string_length(s) as i64 >= max as i64
                }
                _ => false,
            };
            if too_small {
                let msg = format!("Buf is too small to hold initial value: {}", self.c.ns.slot_def_to_string(f));
                let iloc = self.loc_of(init);
                self.err(msg, &iloc);
            }
        }
    }

    fn is_array_literal_value_ok(&self, of: TypeRef, val: &LiteralValue) -> bool {
        let t = self.c.ns.t(of);
        if matches!(val, LiteralValue::Null) {
            return false;
        }
        if t.is_byte() || t.is_short() || t.is_integer() {
            return matches!(val, LiteralValue::Int(_));
        }
        if t.is_long() {
            return matches!(val, LiteralValue::Long(_));
        }
        if t.is_float() {
            return matches!(val, LiteralValue::Float(_));
        }
        if t.is_double() {
            return matches!(val, LiteralValue::Double(_));
        }
        if t.is_str() {
            return matches!(val, LiteralValue::Str(_));
        }
        false
    }

    fn check_field_define(&mut self, f: SlotDefId) {
        if !self.c.ns.s(SlotRef::Def(f)).is_define() {
            return;
        }
        let (qname, name, loc) = {
            let s = self.c.ns.ast.slot(f);
            (s.qname.clone(), s.name.clone(), s.loc().clone())
        };
        let ty = self.c.ns.ast.field(f).ty;
        let init = self.c.ns.ast.field(f).init;

        match init {
            None => {
                if !self.c.ns.t(ty).is_log() {
                    self.err(format!("Define '{}' missing value definition", qname), &loc);
                }
            }
            Some(i) => {
                let x = self.c.ns.ast.expr(i);
                if !x.is_literal() && x.id != expr::ARRAY_LITERAL {
                    self.err(format!("Define '{}' must be defined as literal", qname), &loc);
                }
            }
        }

        if !self.is_valid_define_type(ty) {
            self.err(format!("Unsupported type '{}' for define field", self.ts(ty)), &loc);
        }

        if let Some(i) = init {
            if !self.c.ns.t(ty).is_array() {
                // Check for init type compatibility (coercing null to correct type as needed)
                // NOTE: array type checking is done in checkFieldInit
                let equal = match self.c.ns.ast.expr(i).ty {
                    None => false,
                    Some(it) => self.c.ns.t(ty).equals(it),
                };
                if !equal && !self.is_null_literal(i, ty) {
                    let msg = format!(
                        "Define field '{}' has type '{}', but is initialized with expression of type '{}'",
                        name,
                        self.ts(ty),
                        self.ty_str(i)
                    );
                    self.err(msg, &loc);
                }
            }
        }
    }

    fn is_valid_define_type(&self, t: TypeRef) -> bool {
        let v = self.c.ns.t(t);
        if v.is_array() {
            let of = self.c.ns.t(v.array_of());
            of.is_byte() || of.is_short() || of.is_int() || of.is_long() || of.is_float() || of.is_double() || of.is_str()
        } else {
            v.is_bool() || v.is_int() || v.is_long() || v.is_float() || v.is_double() || v.is_str() || v.is_log()
        }
    }

    fn check_field_prop(&mut self, f: SlotDefId) {
        let (qname, name, loc) = {
            let s = self.c.ns.ast.slot(f);
            (s.qname.clone(), s.name.clone(), s.loc().clone())
        };
        let v = self.c.ns.s(SlotRef::Def(f));
        if !v.is_property() {
            let facets = v.facets();
            if facets.getb("config").unwrap_or_else(|e| rethrow(e)) {
                self.err(format!("Field '{}' is marked @config, but is not a property", name), &loc);
            } else if facets.getb("asStr").unwrap_or_else(|e| rethrow(e)) {
                self.err(format!("Field '{}' is marked @asStr, but is not a property", name), &loc);
            }
            return;
        }

        let ty = self.c.ns.ast.field(f).ty;
        let t = self.c.ns.t(ty);
        if !t.is_bool() && !t.is_byte() && !t.is_short() && !t.is_int() && !t.is_long() && !t.is_float() && !t.is_double() && !t.is_buf() {
            self.err(format!("Unsupported type '{}' for property '{}'", self.ts(ty), qname), &loc);
        }
    }

    fn check_field_array(&mut self, f: SlotDefId) {
        let ty = self.c.ns.ast.field(f).ty;
        if !self.c.ns.t(ty).is_array() {
            return;
        }
        let (name, loc) = {
            let s = self.c.ns.ast.slot(f);
            (s.name.clone(), s.loc().clone())
        };
        let v = self.c.ns.s(SlotRef::Def(f));
        let (is_inline, is_const) = (v.is_inline(), v.is_const());
        let ctor_length_param = self.c.ns.ast.field(f).ctor_length_param;

        if is_inline && self.c.ns.t(ty).array_length().is_none() {
            // make special exception for sys const arrays
            if self.cur_kit_name() == "sys" && is_const {
                // ok
            } else if self.has_unsized_inline_array {
                let tn = self.c.ns.ast.type_def(self.cur_type()).name.clone();
                self.err(format!("The class '{}' can only have have one unsized array", tn), &loc);
            } else {
                self.has_unsized_inline_array = true;
                if ctor_length_param <= 0 {
                    self.err(format!("Unsized array '{}' must have length assigned in constructor", name), &loc);
                }
            }
        } else if ctor_length_param > 0 {
            self.err(format!("Cannot specify length of non-inline field '{}'", name), &loc);
        }
    }

    fn check_field_ctor(&mut self, f: SlotDefId) {
        let list = match self.c.ns.ast.field(f).ctor_args {
            None => return,
            Some(l) => l,
        };
        let (name, loc) = {
            let s = self.c.ns.ast.slot(f);
            (s.name.clone(), s.loc().clone())
        };

        // can't use a constructor on a non-inline field
        if !self.c.ns.s(SlotRef::Def(f)).is_inline() {
            self.err(format!("Cannot use constructor on non-inline field '{}'", name), &loc);
        }

        // NOTE: because the ctor calls are automatically
        // inlined into my ctor by Normalize, the normal
        // checkArgs() methods will do normal arg checking

        let args = self.c.ns.ast.expr_list(list).clone();
        if !args.is_empty() {
            let ty = self.c.ns.ast.field(f).ty;
            if let Some(unsized_field) = type_util::get_unsized_array_field(&self.c.ns, ty) {
                let i = self.c.ns.s(unsized_field).ctor_length_param() - 1;
                if i < 0 || i as usize >= args.len() {
                    throw("java.lang.ArrayIndexOutOfBoundsException", format!("Index {} out of bounds for length {}", i, args.len()));
                }
                let ctor_arg = args[i as usize];
                if !self.c.ns.ast.expr(ctor_arg).is_literal() && !self.c.ns.expr_is_define(ctor_arg) {
                    let aloc = self.loc_of(ctor_arg);
                    self.err("Constructor argument must be literal or define".to_string(), &aloc);
                }
                // if this is a Buf (or asStr) property, then
                // map the length to the "max" facet
                else if self.c.ns.s(SlotRef::Def(f)).is_property() {
                    if let Some(max) = self.c.ns.expr_to_int_literal(ctor_arg) {
                        self.c.ns.ast.slot_mut(f).node.set_facet("max", max).unwrap_or_else(|e| rethrow(e));
                    }
                }
            }
        }
    }

    fn check_field_depend(&mut self, f: SlotDefId) {
        let ty = self.c.ns.ast.field(f).ty;
        let loc = self.c.ns.ast.slot(f).loc().clone();
        self.check_depend(ty, &loc);
    }

    ////////////////////////////////////////////////////////////////
    // Method
    ////////////////////////////////////////////////////////////////

    fn check_method_flags(&mut self, m: SlotDefId) {
        let loc = self.c.ns.ast.slot(m).loc().clone();
        let v = self.c.ns.s(SlotRef::Def(m));
        let (is_inline, is_const, is_property, is_native, is_abstract, is_virtual, is_override, is_action, is_static, is_public) = (
            v.is_inline(),
            v.is_const(),
            v.is_property(),
            v.is_native(),
            v.is_abstract(),
            v.is_virtual(),
            v.is_override(),
            v.is_action(),
            v.is_static(),
            v.is_public(),
        );
        let parent = v.parent();

        if is_inline {
            self.err("Cannot use 'inline' modifier on method".to_string(), &loc);
        }
        if is_const {
            self.err("Cannot use 'const' modifier on method".to_string(), &loc);
        }
        if is_property {
            self.err("Cannot use 'property' modifier on method".to_string(), &loc);
        }

        if is_native {
            if is_abstract {
                self.err("Invalid combination of 'native' and 'abstract' modifiers".to_string(), &loc);
            } else if is_virtual {
                self.err("Invalid combination of 'native' and 'virtual' modifiers".to_string(), &loc);
            }
            if is_override {
                self.err("Invalid combination of 'native' and 'override' modifiers".to_string(), &loc);
            }
        }

        if is_action {
            if is_static {
                self.err("Cannot use 'static' modifier on action".to_string(), &loc);
            }
            if !is_public {
                self.err("Actions must be public".to_string(), &loc);
            }
        }

        if is_static {
            if is_abstract {
                self.err("Invalid combination of 'static' and 'abstract' modifiers".to_string(), &loc);
            } else if is_virtual {
                self.err("Invalid combination of 'static' and 'virtual' modifiers".to_string(), &loc);
            }
            if is_override {
                self.err("Invalid combination of 'static' and 'override' modifiers".to_string(), &loc);
            }
        }

        if is_abstract && is_override {
            self.err("Invalid combination of 'abstract' and 'override' modifiers".to_string(), &loc);
        }

        if is_virtual && !self.c.ns.t(parent).isa_virtual() {
            self.err("Virtual methods can only be used on sys::Virtual subclasses".to_string(), &loc);
        }
    }

    fn check_method_max(&mut self, m: SlotDefId) {
        let loc = self.c.ns.ast.slot(m).loc().clone();
        let md = self.c.ns.ast.method(m);
        let (nparams, max_locals) = (md.params.len() as i32, md.max_locals);

        // check max param
        if nparams > scode::vmMaxParams {
            self.err("Too many parameters".to_string(), &loc);
        }

        // check max local
        if max_locals > scode::vmMaxLocals {
            self.err("Too many locals".to_string(), &loc);
        }
    }

    fn check_method_valid_vars(&mut self, m: SlotDefId) {
        let loc = self.c.ns.ast.slot(m).loc().clone();
        let (ret, params) = {
            let md = self.c.ns.ast.method(m);
            (md.ret, md.params.clone())
        };

        // cannot use byte, short for return
        self.check_valid_var("Return", ret, &loc);

        // cannot use byte, short for parameters
        for p in params {
            let (ty, ploc) = {
                let pd = self.c.ns.ast.param(p);
                (pd.ty, pd.loc.clone())
            };
            self.check_valid_var("Parameter", ty, &ploc);
        }
    }

    fn check_valid_var(&mut self, kind: &str, ty: TypeRef, loc: &Location) {
        let t = self.c.ns.t(ty);
        if t.is_integer() && !t.is_int() {
            self.err(format!("{} type must be int, not {}", kind, self.ts(ty)), loc);
        }
    }

    fn check_method_action(&mut self, m: SlotDefId) {
        if !self.c.ns.s(SlotRef::Def(m)).is_action() {
            return;
        }
        let (qname, loc) = {
            let s = self.c.ns.ast.slot(m);
            (s.qname.clone(), s.loc().clone())
        };
        let (ret, params) = {
            let md = self.c.ns.ast.method(m);
            (md.ret, md.params.clone())
        };

        if !self.c.ns.t(ret).is_void() {
            self.err(format!("Action '{}' must be have void return type", qname), &loc);
        }

        if !params.is_empty() {
            let arg_type = self.c.ns.ast.param(params[0]).ty;
            let a = self.c.ns.t(arg_type);
            if !a.is_bool() && !a.is_int() && !a.is_long() && !a.is_float() && !a.is_double() && !a.is_buf() {
                self.err(format!("Unsupported argument type '{}' for action '{}'", self.ts(arg_type), qname), &loc);
            }

            if params.len() > 1 {
                self.err(format!("Action '{}' can't have more than one parameter", qname), &loc);
            }
        }
    }

    fn check_method_ctor(&mut self, m: SlotDefId) {
        if !self.c.ns.s(SlotRef::Def(m)).is_instance_init() {
            return;
        }
        let ct = self.cur_type();
        let (tname, tloc) = {
            let td = self.c.ns.ast.type_def(ct);
            (td.name.clone(), td.loc().clone())
        };
        let synthetic = self.c.ns.ast.slot(m).synthetic;
        let nparams = self.c.ns.ast.method(m).params.len();

        if !synthetic && !self.c.ns.t(TypeRef::Def(ct)).is_final() {
            self.err(format!("Class '{}' must be final since it declares constructor", tname), &tloc);
        }

        if self.c.ns.t(TypeRef::Def(ct)).isa_component() && nparams > 0 {
            self.err(format!("Component class '{}' must have a no argument constructor", tname), &tloc);
        }
    }

    fn check_method_depend(&mut self, m: SlotDefId) {
        let loc = self.c.ns.ast.slot(m).loc().clone();
        let (ret, params) = {
            let md = self.c.ns.ast.method(m);
            (md.ret, md.params.clone())
        };
        self.check_depend(ret, &loc);
        for p in params {
            let (ty, ploc) = {
                let pd = self.c.ns.ast.param(p);
                (pd.ty, pd.loc.clone())
            };
            self.check_depend(ty, &ploc);
        }
    }

    ////////////////////////////////////////////////////////////////
    // Protection
    ////////////////////////////////////////////////////////////////

    fn check_protection_flags(&mut self, s: SlotDefId) {
        let loc = self.c.ns.ast.slot(s).loc().clone();
        let v = self.c.ns.s(SlotRef::Def(s));
        let (is_public, is_protected, is_private, is_internal, is_abstract, is_virtual) =
            (v.is_public(), v.is_protected(), v.is_private(), v.is_internal(), v.is_abstract(), v.is_virtual());
        if is_public {
            if is_protected {
                self.err("Invalid combination of 'public' and 'protected' modifiers".to_string(), &loc);
            }
            if is_private {
                self.err("Invalid combination of 'public' and 'private' modifiers".to_string(), &loc);
            }
            if is_internal {
                self.err("Invalid combination of 'public' and 'internal' modifiers".to_string(), &loc);
            }
        } else if is_protected {
            if is_private {
                self.err("Invalid combination of 'protected' and 'private' modifiers".to_string(), &loc);
            }
            if is_internal {
                self.err("Invalid combination of 'protected' and 'internal' modifiers".to_string(), &loc);
            }
        } else if is_private {
            if is_internal {
                self.err("Invalid combination of 'private' and 'internal' modifiers".to_string(), &loc);
            }
            if is_abstract {
                self.err("Invalid combination of 'private' and 'abstract' modifiers".to_string(), &loc);
            } else if is_virtual {
                self.err("Invalid combination of 'private' and 'virtual' modifiers".to_string(), &loc);
            }
        }
    }

    ////////////////////////////////////////////////////////////////
    // Statements
    ////////////////////////////////////////////////////////////////

    fn check_expr_stmt(&mut self, e: ExprId) {
        if !self.c.ns.ast.expr(e).is_stmt() {
            let loc = self.loc_of(e);
            self.err("Not a statement".to_string(), &loc);
        }
    }

    fn check_local_def(&mut self, s: StmtId) {
        let (ty, init) = {
            let l = self.c.ns.ast.local_def(s);
            (l.ty, l.init)
        };
        let loc = self.c.ns.ast.stmt(s).loc.clone();

        self.check_valid_var("Local variable", ty, &loc);

        self.check_depend(ty, &loc);

        if let Some(init) = init {
            self.check_assignable_to(ty, init, &loc);
        }
    }

    /// `checkIf`, `checkFor`, `checkWhile`, `checkDoWhile`, `checkAssert`
    fn check_cond(&mut self, cond: ExprId, what: &str) {
        let t = self.ty(cond);
        if !self.c.ns.t(t).is_bool() {
            let loc = self.loc_of(cond);
            self.err(format!("{} must be bool, not '{}'", what, self.ts(t)), &loc);
        }
    }

    fn check_foreach(&mut self, local: StmtId, array: ExprId, length: Option<ExprId>) {
        let local_type = self.c.ns.ast.local_def(local).ty;
        let array_type = self.ty(array);
        let aloc = self.loc_of(array);

        if !self.c.ns.t(array_type).is_array() {
            self.err(format!("Foreach requires array type, not '{}'", self.ts(array_type)), &aloc);
            return;
        }

        match length {
            None => {
                if self.c.ns.t(array_type).array_length().is_none() {
                    self.err("Foreach without length requires bounded array type".to_string(), &aloc);
                }
            }
            Some(len) => {
                let lt = self.ty(len);
                if !self.c.ns.t(lt).is_integer() {
                    let lloc = self.loc_of(len);
                    self.err(format!("Foreach length must be int, not type'{}'", self.ts(lt)), &lloc);
                }
            }
        }

        let of = self.c.ns.t(array_type).array_of();
        if !self.c.ns.t(local_type).is(of) {
            let lloc = self.c.ns.ast.stmt(local).loc.clone();
            self.err(format!("Invalid type '{}' to iterator '{}'", self.ts(local_type), self.ts(array_type)), &lloc);
        }
    }

    fn check_return(&mut self, s: StmtId, e: Option<ExprId>) {
        let cm = self.step.cur_method.unwrap_or_else(|| npe("curMethod"));
        let ret = self.c.ns.ast.method(cm).ret;
        match e {
            None => {
                if !self.c.ns.t(ret).is_void() {
                    let loc = self.c.ns.ast.stmt(s).loc.clone();
                    self.err("Must return a value from non-void method".to_string(), &loc);
                }
            }
            Some(e) => {
                if self.is_null_literal(e, ret) {
                    // ok
                } else {
                    let et = self.ty(e);
                    if !self.c.ns.t(et).is(ret) {
                        let loc = self.loc_of(e);
                        self.err(format!("Cannot return '{}' as '{}'", self.ts(et), self.ts(ret)), &loc);
                    }
                }
            }
        }
    }

    fn check_switch(&mut self, cond: ExprId, labels: Vec<ExprId>) {
        // `HashMap dups` (only looked up)
        let mut dups: HashSet<i32> = HashSet::new();

        let ct = self.ty(cond);
        if !self.c.ns.t(ct).is_integer() {
            let loc = self.loc_of(cond);
            self.err(format!("Switch condition must be int, not '{}'", self.ts(ct)), &loc);
        }

        for label in labels {
            let lloc = self.loc_of(label);
            match self.c.ns.expr_to_int_literal(label) {
                None => self.err("Case label not an int literal".to_string(), &lloc),
                Some(literal) => {
                    if dups.contains(&literal) {
                        self.err("Duplicate case label".to_string(), &lloc);
                    }
                    dups.insert(literal);
                }
            }
        }
    }

    ////////////////////////////////////////////////////////////////
    // Expr
    ////////////////////////////////////////////////////////////////

    fn check_type_literal(&mut self, e: ExprId) {
        let t = self.c.ns.ast.expr(e).as_type();
        if !self.c.ns.t(t).is_reflective() {
            let loc = self.loc_of(e);
            self.err(format!("Cannot use type literal for non-reflective type '{}'", self.ts(t)), &loc);
        }
    }

    fn check_bool(&mut self, e: ExprId) {
        let (op, _) = self.unary(e);
        let t = self.ty(e);
        if !self.c.ns.t(t).is_bool() {
            let loc = self.loc_of(e);
            self.err(format!("Cannot apply '{}' operator to '{}'", op, self.ts(t)), &loc);
        }
    }

    fn check_bools(&mut self, e: ExprId) {
        let (op, operands) = match &self.c.ns.ast.expr(e).kind {
            ExprKind::Cond { op, operands } => (op.clone(), operands.clone()),
            other => cce(other, "Cond"),
        };
        let loc = self.loc_of(e);
        for operand in operands {
            let t = self.ty(operand);
            if !self.c.ns.t(t).is_bool() {
                let msg = format!("Cannot apply '{}' operator to '{}'", op, self.ty_str(e));
                self.err(msg, &loc);
            }
        }
    }

    fn check_integer_or_long_unary(&mut self, e: ExprId) {
        let (op, operand) = self.unary(e);
        let t = self.ty(operand);
        let v = self.c.ns.t(t);
        if !v.is_integer() & !v.is_long() {
            let loc = self.loc_of(e);
            self.err(format!("Cannot apply '{}' operator to '{}'", op, self.ts(t)), &loc);
        }
    }

    fn check_numeric_unary(&mut self, e: ExprId) {
        let (op, operand) = self.unary(e);
        let t = self.ty(operand);
        if !self.c.ns.t(t).is_numeric() {
            let loc = self.loc_of(e);
            self.err(format!("Cannot apply '{}' operator to '{}'", op, self.ts(t)), &loc);
        }
    }

    fn check_incr(&mut self, e: ExprId) {
        self.check_numeric_unary(e);
        let (_, operand) = self.unary(e);
        self.check_assignable_expr(operand);

        // Discourage use of pre/postfix ops with properties
        if let ExprKind::Field { field, .. } = &self.c.ns.ast.expr(operand).kind {
            if self.c.ns.s(*field).is_property() {
                let loc = self.loc_of(e);
                self.warn("Should use ':=' assignment operator for properties", &loc);
            }
        }
    }

    fn check_equality(&mut self, e: ExprId) {
        let (op, l, r) = self.bin(e);
        let lhs = self.ty(l);
        let rhs = self.ty(r);

        if self.is_null_literal(l, rhs) {
            return;
        }

        if self.is_null_literal(r, lhs) {
            return;
        }

        if !self.c.ns.t(lhs).is(rhs) && !self.c.ns.t(rhs).is(lhs) {
            let loc = self.loc_of(e);
            self.err(format!("Type mismatch: {} {} {}", self.ts(lhs), op, self.ts(rhs)), &loc);
        }
    }

    fn check_compare(&mut self, e: ExprId) {
        self.check_match(e);
        self.check_numeric_binary(e);
    }

    fn check_bool_or_bitwise(&mut self, e: ExprId) {
        self.check_match(e);
        let (_, l, r) = self.bin(e);
        let (lt, rt) = (self.ty(l), self.ty(r));
        if !self.c.ns.t(lt).is_bool() || !self.c.ns.t(rt).is_bool() {
            self.check_integer_or_long_binary(e);
        }
    }

    fn check_shift(&mut self, e: ExprId) {
        let (op, l, r) = self.bin(e);
        let (lt, rt) = (self.ty(l), self.ty(r));
        let loc = self.loc_of(e);
        if !self.c.ns.t(lt).is_integer() && !self.c.ns.t(lt).is_long() {
            self.err(format!("Cannot apply '{}' operator to '{}' and '{}'", op, self.ts(lt), self.ts(rt)), &loc);
        }
        if !self.c.ns.t(rt).is_integer() {
            self.err(format!("Cannot apply '{}' operator to '{}' and '{}'", op, self.ts(lt), self.ts(rt)), &loc);
        }
    }

    fn check_math(&mut self, e: ExprId) {
        let (op, l, r) = self.bin(e);
        let lt = self.ty(l);
        if self.c.ns.t(lt).is_array() {
            // checkPointerArithmetic
            let rt = self.ty(r);
            let loc = self.loc_of(e);
            self.err(format!("Cannot apply '{}' operator to '{}' and '{}'", op, self.ts(lt), self.ts(rt)), &loc);
        } else {
            self.check_match(e);
            self.check_numeric_binary(e);
        }
    }

    fn check_assign(&mut self, e: ExprId) {
        let (_, l, r) = self.bin(e);
        self.check_assignable_expr(l);
        let lt = self.ty(l);
        let loc = self.loc_of(e);
        self.check_assignable_to(lt, r, &loc);
    }

    fn check_elvis(&mut self, e: ExprId) {
        let (_, l, r) = self.bin(e);
        let lt = self.ty(l);
        if !self.c.ns.t(lt).is_ref() {
            let loc = self.loc_of(e);
            self.err(format!("Cannot apply '?:' operator to '{}'", self.ts(lt)), &loc);
        }
        let rloc = self.loc_of(r);
        self.check_assignable_to(lt, r, &rloc);
    }

    /// Checks that prop assignment := is used appropriately
    fn check_prop_assign(&mut self, e: ExprId) {
        let (op, l, _) = self.bin(e);
        let loc = self.loc_of(e);
        if self.c.ns.ast.expr(l).id == expr::FIELD {
            let field = match &self.c.ns.ast.expr(l).kind {
                ExprKind::Field { field, .. } => *field,
                other => cce(other, "Field"),
            };

            // If not using PROP_ASSIGN for a property (except for initializer), compile warning
            if self.c.ns.s(field).is_property() {
                if op.to_binary_expr_id() != expr::PROP_ASSIGN {
                    let cm = self.step.cur_method.unwrap_or_else(|| npe("curMethod"));
                    if !self.c.ns.s(SlotRef::Def(cm)).is_instance_init() {
                        self.warn("Should use ':=' assignment operator for properties", &loc);
                    }
                }
                return;
            }
            // If not property, drop through to error below
        }

        // If using PROP_ASSIGN for a non-property, compile error
        if op.to_binary_expr_id() == expr::PROP_ASSIGN {
            self.err("Cannot apply ':=' operator to non-property".to_string(), &loc);
        }
    }

    fn check_ternary(&mut self, e: ExprId) {
        let (cond, t, f) = match &self.c.ns.ast.expr(e).kind {
            ExprKind::Ternary { cond, true_expr, false_expr } => (*cond, *true_expr, *false_expr),
            other => cce(other, "Ternary"),
        };
        let loc = self.loc_of(e);
        let ct = self.ty(cond);
        if !self.c.ns.t(ct).is_bool() {
            self.err(format!("Ternary cond must be bool, not '{}'", self.ts(ct)), &loc);
        }
        let (tt, ft) = (self.c.ns.ast.expr(t).ty, self.c.ns.ast.expr(f).ty);
        if tt != ft {
            let msg = format!("Cannot apply ternary operator to '{}' and '{}'", self.ty_str(t), self.ty_str(f));
            self.err(msg, &loc);
        }
    }

    /// `checkThis`, `checkSuper`
    fn check_this_super(&mut self, e: ExprId, what: &str) {
        if self.step.in_static {
            let loc = self.loc_of(e);
            self.err(format!("Cannot access '{}' in static context", what), &loc);
        }
    }

    fn check_field(&mut self, e: ExprId) {
        let (field, target) = match &self.c.ns.ast.expr(e).kind {
            ExprKind::Field { name, field } => (*field, name.target),
            other => cce(other, "Field"),
        };
        let loc = self.loc_of(e);
        self.check_slot_access(field, &loc, "field");
        self.check_slot_target(field, &loc, "access", "field", target);
    }

    fn check_index(&mut self, e: ExprId) {
        let index = match &self.c.ns.ast.expr(e).kind {
            ExprKind::Index { index, .. } => *index,
            other => cce(other, "Index"),
        };
        let it = self.ty(index);
        if !self.c.ns.t(it).is_integer() {
            let loc = self.loc_of(e);
            self.err(format!("Index must be int, not '{}'", self.ts(it)), &loc);
        }
    }

    fn check_cast(&mut self, e: ExprId) {
        let target = match &self.c.ns.ast.expr(e).kind {
            ExprKind::Cast { target } => *target,
            other => cce(other, "Cast"),
        };
        let target = self.ty(target);
        let to = self.ty(e);
        let ns = &self.c.ns;

        // number to number casts are always ok
        if ns.t(target).is_numeric() && ns.t(to).is_numeric() {
            return;
        }

        // let to/from byte[] slide in Sys only
        // (the original's operator precedence: `isSys && target is byte[] || to is byte[]`)
        let kit = self.c.ast.unwrap_or_else(|| npe("compiler.ast"));
        let is_sys = ns.ast.kit(kit).name == "sys";
        if (is_sys && ns.t(target).is_array() && ns.t(ns.t(target).array_of()).is_byte())
            || (ns.t(to).is_array() && ns.t(ns.t(to).array_of()).is_byte())
        {
            return;
        }

        if !ns.t(to).is(target) {
            let loc = self.loc_of(e);
            self.err(format!("Expr type {} cannot be cast as {}", self.ts(target), self.ts(to)), &loc);
        }
    }

    fn check_call(&mut self, e: ExprId) {
        let (method, target) = match &self.c.ns.ast.expr(e).kind {
            ExprKind::Call { name, method, .. } => (method.unwrap_or_else(|| npe("Call.method")), name.target),
            other => cce(other, "Call"),
        };
        let loc = self.loc_of(e);
        self.check_illegal_calls(method, &loc);
        self.check_slot_access(method, &loc, "method");
        self.check_slot_target(method, &loc, "call", "method", target);
        self.check_args(e, method);
    }

    fn check_illegal_calls(&mut self, method: SlotRef, loc: &Location) {
        let qname = self.c.ns.s(method).qname().to_string();

        if qname == "sys::Sys.malloc" {
            self.err("Must use new operator instead of Sys.malloc".to_string(), loc);
        }

        if qname == "sys::Sys.free" {
            self.err("Must use delete operator instead of Sys.free".to_string(), loc);
        }
    }

    fn check_interpolation(&mut self, e: ExprId) {
        let (parts, call_ok) = match &self.c.ns.ast.expr(e).kind {
            ExprKind::Interpolation { parts, call_ok, .. } => (parts.clone(), *call_ok),
            other => cce(other, "Interpolation"),
        };
        let loc = self.loc_of(e);
        if !call_ok {
            self.err("Cannot use str interpolation here".to_string(), &loc);
        }

        let mut print_methods: Vec<Option<SlotRef>> = vec![None; parts.len()];
        self.set_print_methods(e, print_methods.clone());
        for (i, &part) in parts.iter().enumerate().skip(1) {
            let pt = self.ty(part);
            let print_method = type_util::to_print_method(&self.c.ns, pt).unwrap_or_else(|e| rethrow(e));
            match print_method {
                None => {
                    let ploc = self.loc_of(part);
                    self.err(format!("Cannot use str interpolation with '{}'", self.ts(pt)), &ploc);
                }
                Some(m) => {
                    print_methods[i] = Some(m);
                    self.set_print_methods(e, print_methods.clone());
                }
            }
        }
    }

    fn set_print_methods(&mut self, e: ExprId, v: Vec<Option<SlotRef>>) {
        if let ExprKind::Interpolation { print_methods, .. } = &mut self.c.ns.ast.expr_mut(e).kind {
            *print_methods = Some(v);
        }
    }

    fn check_heap(&mut self, e: ExprId) {
        // only allow heap management in sys for right now
        if !self.is_sys {
            let loc = self.loc_of(e);
            self.err("Heap operators only allowed in sys kit".to_string(), &loc);
        }
    }

    fn check_slot_access(&mut self, slot: SlotRef, loc: &Location, kind: &str) {
        let ns = &self.c.ns;
        let sv = ns.s(slot);
        let qname = sv.qname().to_string();
        let parent = sv.parent();
        let cur = TypeRef::Def(self.cur_type());

        if sv.is_private() {
            if !ns.t(cur).equals(parent) {
                self.err(format!("Private {} '{}' not accessible", kind, qname), loc);
            }
        } else if sv.is_protected() {
            if !ns.t(cur).is(parent) {
                self.err(format!("Protected {} '{}' not accessible", kind, qname), loc);
            }
        } else if sv.is_internal() {
            let kit1 = self.cur_kit_name();
            let kit2 = self.kit_name_of(parent);
            if kit1 != kit2 {
                self.err(format!("Internal {} '{}' not accessible", kind, qname), loc);
            }
        }

        self.check_depend(parent, loc);
    }

    fn check_slot_target(&mut self, slot: SlotRef, loc: &Location, verb: &str, kind: &str, target: Option<ExprId>) {
        let sv = self.c.ns.s(slot);
        let qname = sv.qname().to_string();
        if sv.is_static() {
            let target = match target {
                None => return,
                Some(t) => t,
            };
            if self.c.ns.ast.expr(target).id != expr::STATIC_TYPE {
                self.err(format!("Cannot {} static {} '{}' on instance", verb, kind, qname), loc);
            }
        } else if target.map_or(true, |t| self.c.ns.ast.expr(t).id == expr::STATIC_TYPE) {
            self.err(format!("Cannot {} instance {} '{}' in static context", verb, kind, qname), loc);
        }
    }

    ////////////////////////////////////////////////////////////////
    // Check Args
    ////////////////////////////////////////////////////////////////

    fn check_args(&mut self, call: ExprId, method: SlotRef) {
        let (mut name, args) = match &self.c.ns.ast.expr(call).kind {
            ExprKind::Call { name, args, .. } => (name.name.clone(), self.c.ns.ast.expr_list(*args).clone()),
            other => cce(other, "Call"),
        };
        let params = self.c.ns.s(method).param_types();
        let mut is_err = false;

        // use friendly name for constructor
        if self.c.ns.s(method).is_instance_init() {
            let p = self.c.ns.s(method).parent();
            name = self.c.ns.t(p).name().to_string();
        }

        // if params don't match args - always an error
        if params.len() != args.len() {
            is_err = true;
        }
        // check each arg against each parameter
        else {
            let mut i = 0;
            while i < args.len() && !is_err {
                let arg = args[i];
                let param = params[i];
                i += 1;

                if self.is_null_literal(arg, param) {
                    continue;
                }

                let at = self.ty(arg);
                is_err = !self.c.ns.t(at).is(param);
            }
        }

        if !is_err {
            return;
        }

        let mut s = String::new();
        s.push_str(&format!("Invalid args for {}(", name));
        for (i, p) in params.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            s.push_str(&self.ts(*p));
        }
        s.push_str("), not (");
        for (i, a) in args.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            s.push_str(&self.ty_str(*a));
        }
        s.push(')');
        let loc = self.loc_of(call);
        self.err(s, &loc);
    }

    fn check_numeric_binary(&mut self, e: ExprId) {
        let (op, l, r) = self.bin(e);
        let (lt, rt) = (self.ty(l), self.ty(r));
        let loc = self.loc_of(e);
        if !self.c.ns.t(lt).is_numeric() {
            self.err(format!("Cannot apply '{}' operator to '{}'", op, self.ts(lt)), &loc);
        }
        if !self.c.ns.t(rt).is_numeric() {
            self.err(format!("Cannot apply '{}' operator to '{}'", op, self.ts(rt)), &loc);
        }
    }

    fn check_integer_or_long_binary(&mut self, e: ExprId) {
        let (op, l, r) = self.bin(e);
        let (lt, rt) = (self.ty(l), self.ty(r));
        let loc = self.loc_of(e);
        if !self.c.ns.t(lt).is_integer() && !self.c.ns.t(lt).is_long() {
            self.err(format!("Cannot apply '{}' operator to '{}'", op, self.ts(lt)), &loc);
        }
        if !self.c.ns.t(rt).is_integer() && !self.c.ns.t(rt).is_long() {
            self.err(format!("Cannot apply '{}' operator to '{}'", op, self.ts(rt)), &loc);
        }
    }

    fn check_assignable_expr(&mut self, e: ExprId) {
        let loc = self.loc_of(e);
        if !self.c.ns.expr_is_assignable(e) {
            let mut x = e;
            if self.c.ns.ast.expr(x).id == expr::INDEX {
                x = match &self.c.ns.ast.expr(x).kind {
                    ExprKind::Index { target, .. } => *target,
                    other => cce(other, "Index"),
                };
            }
            if self.c.ns.ast.expr(x).id == expr::FIELD {
                let f = match &self.c.ns.ast.expr(x).kind {
                    ExprKind::Field { field, .. } => *field,
                    other => cce(other, "Field"),
                };
                let fv = self.c.ns.s(f);
                let kind = if fv.is_inline() {
                    "Inline field"
                } else if fv.is_define() {
                    "Define field"
                } else if fv.is_const() {
                    "Const field"
                } else {
                    "Field"
                };
                let msg = format!("{} '{}' is not assignable", kind, fv.qname());
                self.err(msg, &loc);
            } else {
                self.err("Not assignable".to_string(), &loc);
            }
        }

        // check that nothing in chain is safe navigation
        let mut x = Some(e);
        while let Some(xe) = x {
            let (safe_nav, target, nloc) = match self.c.ns.ast.expr(xe).kind.name_expr() {
                None => break,
                Some(n) => (n.safe_nav, n.target, self.c.ns.ast.expr(xe).loc.clone()),
            };
            if safe_nav {
                self.err("Cannot use ?. on left hand side of assignment".to_string(), &nloc);
            }
            x = target;
        }
    }

    fn check_assignable_to(&mut self, lhs: TypeRef, rhs: ExprId, loc: &Location) {
        // assigning null to lhs
        if self.is_null_literal(rhs, lhs) {
            return;
        }

        let rt = self.ty(rhs);
        if !self.c.ns.t(rt).is(lhs) {
            self.err(format!("'{}' is not assignable to '{}'", self.ts(rt), self.ts(lhs)), loc);
        }
    }

    fn check_match(&mut self, e: ExprId) {
        let (op, l, r) = self.bin(e);
        let (lhs, rhs) = (self.ty(l), self.ty(r));

        if !self.c.ns.t(rhs).is(lhs) {
            let loc = self.loc_of(e);
            self.err(format!("Type mismatch: {} {} {}", self.ts(lhs), op, self.ts(rhs)), &loc);
        }
    }
}
