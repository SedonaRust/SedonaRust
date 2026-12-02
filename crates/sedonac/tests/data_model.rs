//! Tests of the shared data model (namespace queries, arenas, walker semantics), written
//! against hand-built graphs so they do not depend on the parser or the IR reader.

use sedona::Facets;
use sedonac::ast::{self, expr, AstVisitor, Block, ExprId, LiteralValue, Stmt, StmtKind};
use sedonac::compiler_exception::CResult;
use sedonac::ir::IrKit;
use sedonac::namespace::{type_util, ArrayLen, KitRef, Namespace, TypeRef};
use sedonac::Location;
use std::collections::HashMap;

/// A tiny `sys` kit in IR: Obj, Component, Virtual, Buf, Str, Log, Slot, Sys, Type, plus
/// `Test`.
fn sys_ir(ns: &mut Namespace) -> KitRef {
    let kit = ns.ir.add_kit(IrKit::new(None, "sys"));
    let mut by_name = HashMap::new();
    let mut add = |ns: &mut Namespace, name: &str, base: Option<TypeRef>| {
        let t = ns.new_ir_type(kit, 0, name, Facets::new());
        ns.ir.type_mut(t).base = base;
        ns.ir.type_mut(t).slots = Some(Vec::new());
        ns.ir.type_mut(t).slots_by_name = Some(HashMap::new());
        ns.ir.kit_mut(kit).types.push(t);
        by_name.insert(name.to_string(), t);
        TypeRef::Ir(t)
    };
    let obj = add(ns, "Obj", None);
    let virt = add(ns, "Virtual", Some(obj));
    let comp = add(ns, "Component", Some(virt));
    for n in ["Buf", "Str", "Log", "Slot", "Sys", "Type", "Test"] {
        add(ns, n, Some(obj));
    }
    let _ = comp;
    ns.ir.kit_mut(kit).types_by_name = Some(by_name);
    KitRef::Ir(kit)
}

#[test]
fn stubs_are_replaced_when_sys_is_mounted() {
    let mut ns = Namespace::new();
    assert_eq!(ns.t(ns.obj_type).qname(), "sys::Obj");
    assert!(matches!(ns.obj_type, TypeRef::Stub(_)));
    assert!(ns.t(ns.str_type).is_str());
    assert!(ns.t(ns.str_type).kit().is_none());

    let sys = sys_ir(&mut ns);
    ns.mount(sys).unwrap();
    assert!(matches!(ns.obj_type, TypeRef::Ir(_)));
    assert_eq!(ns.t(ns.comp_type).qname(), "sys::Component");
    assert!(ns.mount(sys).unwrap_err().msg.unwrap().contains("duplicate kit: sys"));

    let comp = ns.resolve_type("sys::Component").unwrap().unwrap();
    assert_eq!(comp, ns.comp_type);
    assert!(ns.t(comp).isa_component());
    assert!(ns.t(comp).isa_virtual());
    assert!(ns.t(comp).is(ns.obj_type));
    assert!(!ns.t(ns.obj_type).is(comp));
    assert!(ns.t(comp).is_reflective());
    assert!(ns.resolve_type("sys::Nope").unwrap().is_none());
    assert!(ns.resolve_type("nope::Obj").unwrap().is_none());
    assert_eq!(ns.resolve_type("int").unwrap(), Some(ns.int_type));
    assert!(ns.resolve_type("Foo").is_err());
    assert_eq!(ns.resolve_type_by_simple_name("Buf"), vec![ns.buf_type]);
    assert!(type_util::isa_test(&ns, ns.resolve_type("sys::Test").unwrap().unwrap()));
}

#[test]
fn primitives_and_arrays() {
    let mut ns = Namespace::new();
    let (b, i, f) = (ns.byte_type, ns.int_type, ns.float_type);
    assert!(ns.t(b).is(i), "all integers are compatible");
    assert!(!ns.t(f).is(i));
    assert!(ns.t(f).is_nullable());
    assert_eq!(ns.t(ns.double_type).sizeof(), 8);
    assert_eq!(ns.t(ns.error).name(), "error");
    assert_eq!(ns.t(ns.error).id(), 0);
    assert_eq!(ns.predefined().len(), 9);

    let len4 = ns.new_array_len(ArrayLen::Literal(4));
    let len4b = ns.new_array_len(ArrayLen::Literal(4));
    let bytes4 = ns.new_array_type(None, b, Some(len4), false);
    let bytes4b = ns.new_array_type(None, b, Some(len4b), false);
    let bytes = ns.new_array_type(None, b, None, false);
    let ints4 = ns.new_array_type(None, i, Some(len4), false);
    let const_bytes = ns.new_array_type(None, b, None, true);
    assert_ne!(bytes4, bytes4b, "every new ArrayType is a distinct object");
    assert!(ns.t(bytes4).equals(bytes4b), "but equal by signature");
    assert_eq!(ns.t(bytes4).signature(), "byte[4]");
    assert_eq!(ns.t(bytes4).qname(), "byte[]");
    assert_eq!(ns.t(const_bytes).to_string(), "const byte[]");
    assert_eq!(ns.t(bytes4).sizeof(), 4);
    assert!(ns.t(bytes4).is(bytes), "bounded is unbounded");
    assert!(!ns.t(bytes).is(bytes4), "unbounded is not bounded");
    assert!(!ns.t(ints4).is(bytes4), "primitive arrays must match exactly");
    assert!(!ns.t(const_bytes).is(bytes));
    assert!(ns.t(bytes).is_final());

    // ArrayType is mutable in place (ResolveTypes / IrFlat.postResolve)
    if let TypeRef::Array(id) = bytes {
        let len2 = ns.new_array_len(ArrayLen::Literal(2));
        ns.array_mut(id).len = Some(len2);
    }
    assert_eq!(ns.t(bytes).signature(), "byte[2]");

    // Len.equals: identity first, so a shared UnresolvedLen equals itself; two distinct
    // UnresolvedLens throw (UnsupportedOperationException)
    let u = ns.new_array_len(ArrayLen::Unresolved("Foo.max".to_string()));
    let u2 = ns.new_array_len(ArrayLen::Unresolved("Foo.max".to_string()));
    let a = ns.new_array_type(None, b, Some(u), false);
    let a_const = ns.new_array_type(None, b, Some(u), false);
    assert!(ns.t(a).is(a_const));
    let a2 = ns.new_array_type(None, b, Some(u2), false);
    assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| ns.t(a).is(a2))).is_err());
}

#[test]
fn shared_ctor_args_list() {
    use sedonac::ast::{AstVisitor, ExprId, ExprKind, LiteralValue};
    use sedonac::ast::expr::{INT_LITERAL, NAME};
    use sedonac::compiler_exception::CResult;

    // Normalize.initFieldInstance: the _iInit call's args *is* the field's ctorArgs array;
    // a replacement made while walking one holder is seen by the other
    let mut ns = Namespace::new();
    let name = ns.new_name(Location::default(), None, "x");
    let list = ns.ast.add_expr_list(vec![name]);
    let call_a = ns.new_call_named(Location::default(), None, "a", Vec::new());
    if let ExprKind::Call { args, .. } = &mut ns.ast.expr_mut(call_a).kind {
        *args = list;
    }
    let call_b = ns.new_call_named(Location::default(), None, "b", Vec::new());
    if let ExprKind::Call { args, .. } = &mut ns.ast.expr_mut(call_b).kind {
        *args = list;
    }

    struct Replace<'n> {
        ns: &'n mut Namespace,
        made: u32,
    }
    impl AstVisitor for Replace<'_> {
        fn ns(&mut self) -> &mut Namespace {
            self.ns
        }
        fn expr(&mut self, e: ExprId) -> CResult<ExprId> {
            if self.ns.ast.expr(e).id == NAME {
                self.made += 1;
                return Ok(self.ns.new_literal(Location::default(), INT_LITERAL, LiteralValue::Int(7)));
            }
            Ok(e)
        }
    }
    let mut v = Replace { ns: &mut ns, made: 0 };
    sedonac::ast::ast_visitor::walk_expr(&mut v, call_a).unwrap();
    sedonac::ast::ast_visitor::walk_expr(&mut v, call_b).unwrap();
    assert_eq!(v.made, 1, "the second holder walks the replacement, not the original");
    let replaced = ns.ast.expr_list(list)[0];
    assert!(ns.ast.expr(replaced).is_literal());
}

#[test]
fn unresolved_types() {
    let mut ns = Namespace::new();
    let u = ns.new_unresolved_type(Some(Location::with_line(Some("a.sedona"), 3)), "Foo");
    let q = ns.new_unresolved_type(None, "kit::Foo");
    assert_eq!(ns.t(u).to_string(), "Foo");
    assert_eq!(ns.t(q).qname(), "kit::Foo");
    assert!(!ns.t(u).is_int());
    let err = std::panic::catch_unwind(|| ns.t(u).signature()).unwrap_err();
    let msg = err.downcast_ref::<String>().unwrap();
    assert_eq!(msg, "java.lang.IllegalStateException: Type is unresolved 'Foo': a.sedona:3");
}

/// Replaces every int literal by a new literal with the value + 100 and counts visits.
struct Bump<'a> {
    ns: &'a mut Namespace,
    visits: usize,
}

impl AstVisitor for Bump<'_> {
    fn ns(&mut self) -> &mut Namespace {
        self.ns
    }

    fn expr(&mut self, e: ExprId) -> CResult<ExprId> {
        self.visits += 1;
        let x = self.ns.ast.expr(e);
        if x.id == expr::INT_LITERAL {
            let v = x.as_int();
            let loc = x.loc.clone();
            return Ok(self.ns.new_literal(loc, expr::INT_LITERAL, LiteralValue::Int(v + 100)));
        }
        Ok(e)
    }
}

#[test]
fn walker_replaces_children_and_visits_shared_nodes_twice() {
    let mut ns = Namespace::new();
    let loc = Location::default();
    let one = ns.new_literal(loc.clone(), expr::INT_LITERAL, LiteralValue::Int(1));
    let shared = ns.new_literal(loc.clone(), expr::INT_LITERAL, LiteralValue::Int(2));
    let tok = sedonac::parser::Token::new(loc.clone(), sedonac::parser::token::PLUS);
    let sum = ns.new_binary(loc.clone(), tok, one, shared);
    assert_eq!(ns.ast.expr(sum).ty, Some(ns.int_type), "Binary takes the lhs type");
    assert_eq!(ns.ast.expr(sum).id, expr::ADD);

    let s1 = ns.expr_to_stmt(sum);
    let s2 = ns.expr_to_stmt(shared);
    let mut block = Block::new(loc.clone());
    block.add(s1);
    block.add(s2);
    let b = ns.ast.add_block(block);

    let mut v = Bump { ns: &mut ns, visits: 0 };
    ast::ast_visitor::walk_block(&mut v, b).unwrap();
    assert_eq!(v.visits, 4);

    let StmtKind::ExprStmt { expr: e1 } = ns.ast.stmt(s1).kind.clone() else { panic!() };
    assert_eq!(e1, sum, "the binary itself is not replaced");
    let ast::ExprKind::Binary { lhs, rhs, .. } = ns.ast.expr(sum).kind.clone() else { panic!() };
    assert_eq!(ns.ast.expr(lhs).as_int(), 101);
    assert_eq!(ns.ast.expr(rhs).as_int(), 102);
    let StmtKind::ExprStmt { expr: e2 } = ns.ast.stmt(s2).kind.clone() else { panic!() };
    assert_ne!(e2, rhs, "the shared node was replaced separately in each parent");
    assert_eq!(ns.ast.expr(e2).as_int(), 102);
    assert_eq!(ns.ast.expr(shared).as_int(), 2, "the original node is untouched");

    // a return makes the block an exit
    let ret = ns.ast.add_stmt(Stmt::new(loc, StmtKind::Return { expr: None, foreach_depth: 0 }));
    assert!(!ns.ast.block_is_exit(b));
    ns.ast.block_mut(b).add(ret);
    assert!(ns.ast.block_is_exit(b));
}

#[test]
fn literals() {
    let mut ns = Namespace::new();
    let loc = Location::default();
    let l = ns.new_literal(loc.clone(), expr::LONG_LITERAL, LiteralValue::Long(i64::MIN));
    assert_eq!(ns.expr_to_code_string(l).unwrap(), "0x8000_0000_0000_0000L");
    let n = ns.literal_negate(l);
    assert_eq!(ns.ast.expr(n).as_long(), i64::MIN, "Java negation wraps");
    let f = ns.new_literal(loc.clone(), expr::FLOAT_LITERAL, LiteralValue::Float(0.5));
    assert_eq!(ns.expr_to_code_string(f).unwrap(), "0.5F");
    let s = ns.new_literal(loc.clone(), expr::STR_LITERAL, LiteralValue::Str("a\nb".into()));
    assert_eq!(ns.expr_to_code_string(s).unwrap(), "\"a\\nb\"");
    let t = ns.new_literal(loc.clone(), expr::TIME_LITERAL, LiteralValue::Long(5));
    assert_eq!(ns.expr_to_code_string(t).unwrap(), "5ns");
    let null = ns.new_literal(loc, expr::NULL_LITERAL, LiteralValue::Null);
    assert!(ns.expr_is_null_literal(null, ns.float_type));
    assert_eq!(ns.ast.expr(null).ty, Some(ns.float_type));
    assert!(matches!(ns.literal_to_value(null).unwrap(), sedona::Value::Float(v) if v.is_nan()));
}
