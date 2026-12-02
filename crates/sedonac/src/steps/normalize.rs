//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   8 Mar 07  Brian Frank  Creation
//

//! Port of `sedonac.steps.Normalize`.

use super::instance_init::add_init_stmt;
use crate::ast::ast_visitor::walk_ast;
use crate::ast::{expr, stmt, AstVisitor, Block, ExprId, ExprKind, SlotDefId, SlotDefKind, Stmt, StmtKind, TypeDefId, WALK_TO_SLOTS};
use crate::compiler::Compiler;
use crate::compiler_exception::CResult;
use crate::compiler_step::{CompilerStep, StepState};
use crate::location::Location;
use crate::ast::LiteralValue;
use crate::namespace::slot::INSTANCE_INIT;
use crate::namespace::{throw, ArrayLen, Namespace, SlotRef, TypeRef};
use crate::parser::token::{self, Token};

/// Normalize fixes up the AST:
///   - check for unsized array length assignment in constructor
///   - add return if no return explicit statement
///   - map field inits to instance/static initializers
pub struct Normalize<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
}

impl<'a> Normalize<'a> {
    pub fn new(c: &'a mut Compiler) -> Normalize<'a> {
        Normalize { c, step: StepState::default() }
    }
}

impl CompilerStep for Normalize<'_> {
    fn run(&mut self) -> CResult<()> {
        let kit = self.c.ast.unwrap_or_else(|| throw("java.lang.NullPointerException", "compiler.ast"));
        walk_ast(self, kit, WALK_TO_SLOTS)?;
        self.c.quit_if_errors()
    }
}

impl AstVisitor for Normalize<'_> {
    fn ns(&mut self) -> &mut Namespace {
        &mut self.c.ns
    }

    //////////////////////////////////////////////////////////////////////////
    // Type
    //////////////////////////////////////////////////////////////////////////

    fn enter_type(&mut self, t: TypeDefId) -> CResult<()> {
        self.step.enter_type(t);
        if let Some(ctor) = self.c.ns.t(TypeRef::Def(t)).slot(INSTANCE_INIT) {
            let ctor = match ctor {
                SlotRef::Def(m) if matches!(self.c.ns.ast.slot(m).kind, SlotDefKind::Method(_)) => m,
                _ => throw("java.lang.ClassCastException", "cannot be cast to sedonac.ast.MethodDef"),
            };
            self.process_ctor(ctor);
        }
        Ok(())
    }

    fn exit_type(&mut self, _t: TypeDefId) -> CResult<()> {
        self.step.exit_type();
        Ok(())
    }

    //////////////////////////////////////////////////////////////////////////
    // Field
    //////////////////////////////////////////////////////////////////////////

    fn enter_field(&mut self, f: SlotDefId) -> CResult<()> {
        self.step.enter_field(&self.c.ns, f);
        let ns = &self.c.ns;
        let fs = SlotRef::Def(f);
        if let (Some(init), false) = (ns.ast.field(f).init, ns.s(fs).is_define()) {
            match ns.ast.expr(init).id {
                expr::INIT_ARRAY => self.init_field_array(f),
                expr::STR_LITERAL => {
                    self.init_field_instance(f);
                    self.init_field_str(f);
                }
                expr::BUF_LITERAL => self.init_field_buf(f),
                _ => self.init_field_expr(f),
            }
        } else if ns.s(fs).is_inline() && !ns.t(ns.ast.field(f).ty).is_array() {
            self.init_field_instance(f);
        }
        Ok(())
    }

    //////////////////////////////////////////////////////////////////////////
    // Method
    //////////////////////////////////////////////////////////////////////////

    fn enter_method(&mut self, m: SlotDefId) -> CResult<()> {
        self.step.enter_method(&self.c.ns, m);
        self.check_return(m);
        Ok(())
    }

    fn exit_method(&mut self, _m: SlotDefId) -> CResult<()> {
        self.step.exit_method();
        Ok(())
    }
}

impl Normalize<'_> {
    fn cur_type(&self) -> TypeDefId {
        self.step.cur_type.unwrap_or_else(|| throw("java.lang.NullPointerException", "curType"))
    }

    fn process_ctor(&mut self, m: SlotDefId) {
        self.check_array_length_assignment(m);
    }

    fn check_array_length_assignment(&mut self, m: SlotDefId) {
        let code = self.c.ns.ast.method(m).code.unwrap_or_else(|| throw("java.lang.NullPointerException", "MethodDef.code"));

        // scan the statements looking for:
        //   {this}.array.length = param
        let mut i = 0;
        while i < self.c.ns.ast.block(code).stmts.len() {
            let ns = &self.c.ns;
            let s = ns.ast.block(code).stmts[i];
            i += 1;

            // skip if not assignment statement
            let e = match &ns.ast.stmt(s).kind {
                StmtKind::ExprStmt { expr } if ns.ast.stmt(s).id == stmt::EXPR_STMT => *expr,
                _ => continue,
            };
            let assign = ns.ast.expr(e);
            if assign.id != expr::ASSIGN && assign.id != expr::PROP_ASSIGN {
                continue;
            }
            let (lhs, rhs) = match &assign.kind {
                ExprKind::Binary { lhs, rhs, .. } => (*lhs, *rhs),
                other => throw("java.lang.ClassCastException", other.class_name()),
            };
            let assign_loc = assign.loc.clone();

            // skip if lhs is assigment to "something.length"
            if ns.ast.expr(lhs).id != expr::NAME {
                continue;
            }
            let lhs_name = name_of(ns, lhs);
            let lhs_target = match lhs_name.target {
                Some(t) if lhs_name.name == "length" => t,
                _ => continue,
            };

            // check if the "something" target is an array field
            if ns.ast.expr(lhs_target).id != expr::NAME {
                continue;
            }
            let target = name_of(ns, lhs_target);
            let f = match ns.t(TypeRef::Def(self.cur_type())).slot(&target.name) {
                Some(SlotRef::Def(f)) if matches!(ns.ast.slot(f).kind, SlotDefKind::Field(_)) => f,
                _ => continue,
            };
            if !ns.t(ns.ast.field(f).ty).is_array() {
                continue;
            }

            // sanity checking
            if ns.s(SlotRef::Def(f)).is_static() {
                self.c.err_loc("Cannot specify length of static field", Some(assign_loc));
                continue;
            }
            if let Some(tt) = target.target {
                if ns.ast.expr(tt).id != expr::THIS {
                    self.c.err_loc("Cannot specify length of field not owned by this instance", Some(assign_loc));
                    continue;
                }
            }

            // now check that the right hand side is a parameter name
            if ns.ast.expr(rhs).id == expr::NAME {
                let rhs_name = name_of(ns, rhs).name;
                let params = ns.ast.method(m).params.clone();
                for (j, p) in params.iter().enumerate() {
                    // if we found a match, then this statement
                    // is a compile-time directive to match the
                    // parameter to the inline array allocation
                    if ns.ast.param(*p).name == rhs_name {
                        self.c.ns.ast.field_mut(f).ctor_length_param = j as i32 + 1; // 0 is implicit this
                        self.c.ns.ast.block_mut(code).stmts.remove(i - 1);
                        return;
                    }
                }
            }
            self.c.err_loc("Right hand side of array length assignment must be parameter", Some(assign_loc));
        }
    }

    fn init_field_expr(&mut self, f: SlotDefId) {
        // append "field = f.init"
        let ns = &mut self.c.ns;
        let rhs = ns.ast.field(f).init.unwrap_or_else(|| throw("java.lang.NullPointerException", "FieldDef.init"));
        let loc = ns.ast.expr(rhs).loc.clone();
        let lhs = to_field_expr(ns, loc.clone(), f);
        let assign = ns.new_binary(loc.clone(), Token::new(loc, token::ASSIGN), lhs, rhs);

        let stmt = ns.expr_to_stmt(assign);
        self.add_to_init_method(f, stmt);
    }

    fn init_field_buf(&mut self, f: SlotDefId) {
        let ns = &self.c.ns;
        let ty = ns.ast.field(f).ty;
        let init = ns.ast.field(f).init.unwrap_or_else(|| throw("java.lang.NullPointerException", "FieldDef.init"));

        // sanity check - bail and catch later in CheckErrors
        if !ns.t(ty).is_buf() || ns.ast.expr(init).id != expr::BUF_LITERAL {
            return;
        }

        if ns.s(SlotRef::Def(f)).is_static() {
            // Buf literal: static Buf literalA = 0x[cafe babe]
            self.init_field_expr(f);
        } else if ns.s(SlotRef::Def(f)).is_inline() {
            // inlined Buf: inline Buf(4) buf = 0x[cafe babe]
            self.init_field_instance(f);

            let ns = &mut self.c.ns;
            let loc = ns.ast.expr(init).loc.clone();
            let arg0 = ctor_arg0(ns, f);
            let len = ns.expr_to_int_literal(arg0);
            if len.is_none() {
                return;
            }
            let copy_from_buf = ns.t(ty).slot("copyFromBuf").unwrap_or_else(|| throw("java.lang.NullPointerException", "copyFromBuf"));
            let target = to_field_expr(ns, loc.clone(), f);
            let call = ns.new_call(loc, Some(target), copy_from_buf, vec![init]);

            let stmt = ns.expr_to_stmt(call);
            self.add_to_init_method(f, stmt);
        }
    }

    fn init_field_str(&mut self, f: SlotDefId) {
        let ns = &mut self.c.ns;
        let ty = ns.ast.field(f).ty;
        let init = ns.ast.field(f).init.unwrap_or_else(|| throw("java.lang.NullPointerException", "FieldDef.init"));

        // sanity check - bail and catch later in CheckErrors
        if !(ns.t(ty).is_buf() || ns.t(ty).is_str()) || !ns.s(SlotRef::Def(f)).is_inline() || ns.ast.expr(init).id != expr::STR_LITERAL {
            return;
        }

        let loc = ns.ast.expr(init).loc.clone();

        match ns.ast.field(f).ctor_args {
            None => return,
            Some(l) if ns.ast.expr_list(l).is_empty() => return,
            _ => {}
        }

        let copy_from_str = ns.t(ty).slot("copyFromStr").unwrap_or_else(|| throw("java.lang.NullPointerException", "copyFromStr"));
        let call = if ns.t(ty).is_buf() {
            let target = to_field_expr(ns, loc.clone(), f);
            ns.new_call(loc, Some(target), copy_from_str, vec![init])
        } else {
            let max = ctor_arg0(ns, f);
            let target = to_field_expr(ns, loc.clone(), f);
            ns.new_call(loc, Some(target), copy_from_str, vec![init, max])
        };

        let stmt = ns.expr_to_stmt(call);
        self.add_to_init_method(f, stmt);
    }

    fn init_field_array(&mut self, f: SlotDefId) {
        let ns = &self.c.ns;
        let ty = ns.ast.field(f).ty;

        // if not array of refs just bail - we'll catch later in CheckErrors
        if !ns.t(ty).is_array() || !ns.t(ns.t(ty).array_of()).is_ref() {
            return;
        }

        let init = ns.ast.field(f).init.unwrap_or_else(|| throw("java.lang.NullPointerException", "FieldDef.init"));
        let loc = ns.ast.expr(init).loc.clone();
        let of = ns.t(ty).array_of();
        let array_len = ns.t(ty).array_length();
        let of_init = ns.t(of).slot(INSTANCE_INIT);
        let of_init = of_init.unwrap_or_else(|| throw("java.lang.NullPointerException", "ofInit"));

        // take into account implicit 'this' parameter
        if ns.s(of_init).num_params() > 1 {
            let msg = format!("Cannot create an initialized field array of type '{}' because its constructor takes arguments", ns.t(of));
            let floc = ns.ast.slot(f).loc().clone();
            self.c.err_loc(&msg, Some(floc));
            return;
        }

        // append "ArrayInit field length sizeof(of)"
        let ns = &mut self.c.ns;
        if !matches!(ns.ast.expr(init).kind, ExprKind::InitArray { .. }) {
            throw("java.lang.ClassCastException", "cannot be cast to sedonac.ast.Expr$InitArray");
        }
        let field = to_field_expr(ns, loc.clone(), f);
        set_init_array(ns, init, Some(field), None);
        let length = match array_len.map(|l| ns.array_len(l).clone()) {
            Some(ArrayLen::Literal(val)) => ns.new_literal(loc.clone(), expr::INT_LITERAL, LiteralValue::Int(val)),
            Some(ArrayLen::Define(Some(field))) => ns.new_field_expr(loc.clone(), None, field, false),
            Some(ArrayLen::Define(None)) | None => throw("java.lang.NullPointerException", "DefineLen.field"),
            Some(ArrayLen::Unresolved(_)) => {
                throw("java.lang.ClassCastException", "sedonac.namespace.ArrayType$UnresolvedLen cannot be cast to sedonac.namespace.ArrayType$DefineLen")
            }
        };
        set_init_array(ns, init, Some(field), Some(length));

        // append "foreach(Type _item : array) _item._iInit()"
        let local = ns.ast.add_stmt(Stmt::new_local_def(loc.clone(), of, "_item", None));
        let array = to_field_expr(ns, loc.clone(), f);
        let block = ns.ast.add_block(Block::new(loc.clone()));
        let item = ns.new_local_expr(loc.clone(), local);
        let call = ns.new_call(loc.clone(), Some(item), of_init, Vec::new());
        let call_stmt = ns.expr_to_stmt(call);
        ns.ast.block_mut(block).add(call_stmt);
        let lp = ns.ast.add_stmt(Stmt::new(loc, StmtKind::Foreach { local, array, length: None, block }));

        // append two statements
        let init_stmt = ns.expr_to_stmt(init);
        self.add_to_init_method(f, init_stmt);
        self.add_to_init_method(f, lp);
    }

    fn init_field_instance(&mut self, f: SlotDefId) {
        // append "field._iInit()"
        let ns = &mut self.c.ns;
        let loc = ns.ast.slot(f).loc().clone();
        let ty = ns.ast.field(f).ty;

        // lookup instance initializer method
        let i_init = match ns.t(ty).slot(INSTANCE_INIT) {
            Some(m) => m,
            None => {
                // Java: System.out.println.  The compiler log writes to stdout too (CompilerLog
                // is only ever given another stream by tests), so going through it keeps the
                // output identical and lets the differential tests capture the line.
                let msg = format!("WARNING: missing instance init: {}", ns.t(ty));
                self.c.log.println(&msg);
                return;
            }
        };
        if !ns.s(i_init).is_method() {
            throw("java.lang.ClassCastException", "cannot be cast to sedonac.namespace.Method");
        }

        let target = to_field_expr(ns, loc.clone(), f);
        let args = match ns.ast.field(f).ctor_args {
            Some(l) => l,
            None => ns.ast.add_expr_list(Vec::new()),
        };
        let call = ns.new_call_with_list(loc, expr::CALL, Some(target), i_init, args);

        let stmt = ns.expr_to_stmt(call);
        self.add_to_init_method(f, stmt);
    }

    /// `makeInitMethod(f)` then `m.code.add(m.initStmtIndex++, stmt)`
    fn add_to_init_method(&mut self, f: SlotDefId, stmt: crate::ast::StmtId) {
        let t = self.cur_type();
        let ns = &mut self.c.ns;
        let m = if ns.s(SlotRef::Def(f)).is_static() { ns.make_static_init(t) } else { ns.make_instance_init(t) };
        add_init_stmt(ns, m, stmt);
    }

    fn check_return(&mut self, m: SlotDefId) {
        let ns = &mut self.c.ns;
        let code = match ns.ast.method(m).code {
            None => return,
            Some(c) => c,
        };
        if ns.ast.block_is_exit(code) {
            return;
        }
        let loc = ns.ast.slot(m).loc().clone();
        let ret = ns.ast.add_stmt(Stmt::new(loc, StmtKind::Return { expr: None, foreach_depth: 0 }));
        ns.ast.block_mut(code).add(ret);
    }
}

/// The fields of an `Expr.Name` (a `ClassCastException` for another kind).
fn name_of(ns: &Namespace, e: ExprId) -> crate::ast::NameExpr {
    match &ns.ast.expr(e).kind {
        ExprKind::Name(n) => n.clone(),
        other => throw("java.lang.ClassCastException", format!("{} cannot be cast to sedonac.ast.Expr$Name", other.class_name())),
    }
}

/// `f.ctorArgs[0]`
fn ctor_arg0(ns: &Namespace, f: SlotDefId) -> ExprId {
    let list = ns.ast.field(f).ctor_args.unwrap_or_else(|| throw("java.lang.NullPointerException", "FieldDef.ctorArgs"));
    match ns.ast.expr_list(list).first() {
        Some(e) => *e,
        None => throw("java.lang.ArrayIndexOutOfBoundsException", "Index 0 out of bounds for length 0"),
    }
}

fn set_init_array(ns: &mut Namespace, init: ExprId, f: Option<ExprId>, l: Option<ExprId>) {
    if let ExprKind::InitArray { field, length } = &mut ns.ast.expr_mut(init).kind {
        *field = f;
        if l.is_some() {
            *length = l;
        }
    }
}

/// `toFieldExpr(loc, f)`
fn to_field_expr(ns: &mut Namespace, loc: Location, f: SlotDefId) -> ExprId {
    let target = if ns.s(SlotRef::Def(f)).is_static() { None } else { Some(ns.new_this(loc.clone())) };
    ns.new_field_expr(loc, target, SlotRef::Def(f), false)
}
