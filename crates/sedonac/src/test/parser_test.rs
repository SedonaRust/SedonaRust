//! Port of `sedonac.test.ParserTest` for `sedonac -test`.
//!
//! The checks are those of the cargo test `tests/parser_test.rs` (the parser track's
//! port), run through the `-test` harness so the verify count shows in its output.

use super::{Test, TestMethod};
use crate::ast::{expr, ExprId, ExprKind, LiteralValue};
use crate::compiler::Compiler;
use crate::parser::Parser;

pub fn methods() -> Vec<TestMethod> {
    vec![("testExpr", test_expr)]
}

struct T {
    c: Compiler,
    verified: usize,
}

impl T {
    #[track_caller]
    fn verify_eq<V: PartialEq + std::fmt::Debug>(&mut self, a: V, b: V) {
        assert_eq!(a, b);
        self.verified += 1;
    }

    /// `expr(s)`: a fresh `Compiler` per expression, like the Java test; the expressions
    /// are kept in this test's compiler so the ids stay valid.
    #[track_caller]
    fn expr(&mut self, s: &str) -> ExprId {
        self.c = Compiler::new();
        let mut p = Parser::from_source(&mut self.c, s);
        p.read_tokens().unwrap_or_else(|e| panic!("{}: {}", s, e));
        p.expr().unwrap_or_else(|e| panic!("{}: {}", s, e))
    }

    fn id(&self, e: ExprId) -> i32 {
        self.c.ns.ast.expr(e).id
    }

    fn kind(&self, e: ExprId) -> ExprKind {
        self.c.ns.ast.expr(e).kind.clone()
    }

    #[track_caller]
    fn verify_literal(&mut self, e: ExprId, id: i32, value: Option<LiteralValue>) {
        let x = self.c.ns.ast.expr(e).clone();
        let v = match &x.kind {
            ExprKind::Literal { value } => value.clone(),
            other => panic!("ClassCastException: {}", other.class_name()),
        };
        self.verify_eq(x.id, id);
        // verifyEq(x.value, value): Object.equals
        let eq = match (&v, &value) {
            (LiteralValue::Null, None) => true,
            (a, Some(b)) => a.java_equals(b),
            _ => false,
        };
        assert!(eq, "{:?} != {:?}", v, value);
        self.verified += 1;
    }

    /// `verifyName(expr, name)`: returns the target.
    #[track_caller]
    fn verify_name(&mut self, e: Option<ExprId>, name: &str) -> Option<ExprId> {
        let e = e.expect("NullPointerException");
        let n = self.kind(e).name_expr().cloned().unwrap_or_else(|| panic!("ClassCastException: not a Name"));
        self.verify_eq(self.id(e), expr::NAME);
        self.verify_eq(n.name.as_str(), name);
        n.target
    }

    #[track_caller]
    fn verify_unary(&mut self, e: ExprId, id: i32) -> Option<ExprId> {
        let operand = match self.kind(e) {
            ExprKind::Unary { operand, .. } => operand,
            other => panic!("ClassCastException: {}", other.class_name()),
        };
        self.verify_eq(self.id(e), id);
        Some(operand)
    }

    #[track_caller]
    fn verify_binary(&mut self, e: ExprId, id: i32) {
        let (lhs, rhs) = match self.kind(e) {
            ExprKind::Binary { lhs, rhs, .. } => (lhs, rhs),
            other => panic!("ClassCastException: {}", other.class_name()),
        };
        self.verify_eq(self.id(e), id);
        self.verify_name(Some(lhs), "a");
        self.verify_name(Some(rhs), "b");
    }

    #[track_caller]
    fn verify_cond(&mut self, e: ExprId, id: i32) {
        let operands = match self.kind(e) {
            ExprKind::Cond { operands, .. } => operands,
            other => panic!("ClassCastException: {}", other.class_name()),
        };
        self.verify_eq(self.id(e), id);
        for (i, o) in operands.iter().enumerate() {
            let name = ((b'a' + i as u8) as char).to_string();
            self.verify_name(Some(*o), &name);
        }
    }

    /// `verifyCall(expr, name, args)`: returns the target.
    #[track_caller]
    fn verify_call(&mut self, e: Option<ExprId>, name: &str, args: Option<&[&str]>) -> Option<ExprId> {
        let e = e.expect("NullPointerException");
        let args = args.unwrap_or(&[]);
        let (n, list) = match self.kind(e) {
            ExprKind::Call { name, args, .. } => (name, args),
            other => panic!("ClassCastException: {}", other.class_name()),
        };
        self.verify_eq(self.id(e), expr::CALL);
        self.verify_eq(n.name.as_str(), name);
        let actual = self.c.ns.ast.expr_list(list).clone();
        self.verify_eq(actual.len(), args.len());
        for (i, a) in args.iter().enumerate() {
            let an = self.kind(actual[i]).name_expr().cloned().unwrap_or_else(|| panic!("ClassCastException"));
            self.verify_eq(an.name.as_str(), *a);
        }
        n.target
    }
}

pub fn test_expr(harness: &mut Test) {
    let mut t = T { c: Compiler::new(), verified: 0 };

    // literals
    let e = t.expr("true");
    t.verify_literal(e, expr::TRUE_LITERAL, Some(LiteralValue::Bool(true)));
    let e = t.expr("false");
    t.verify_literal(e, expr::FALSE_LITERAL, Some(LiteralValue::Bool(false)));
    let e = t.expr("0xab");
    t.verify_literal(e, expr::INT_LITERAL, Some(LiteralValue::Int(0xab)));
    let e = t.expr("2.4");
    t.verify_literal(e, expr::FLOAT_LITERAL, Some(LiteralValue::Float(2.4)));
    let e = t.expr("\"hi\"");
    t.verify_literal(e, expr::STR_LITERAL, Some(LiteralValue::Str("hi".into())));
    let e = t.expr("null");
    t.verify_literal(e, expr::NULL_LITERAL, None);

    // name
    let e = t.expr("foo");
    t.verify_name(Some(e), "foo");
    let e = t.expr("foo.bar");
    let x = t.verify_name(Some(e), "bar");
    t.verify_name(x, "foo");
    let e = t.expr("foo.bar.roo");
    let x = t.verify_name(Some(e), "roo");
    let x = t.verify_name(x, "bar");
    t.verify_name(x, "foo");

    // unary
    for (src, id) in [
        ("-x", expr::NEGATE),
        ("!x", expr::COND_NOT),
        ("~x", expr::BIT_NOT),
        ("++x", expr::PRE_INCR),
        ("--x", expr::PRE_DECR),
        ("x++", expr::POST_INCR),
        ("x--", expr::POST_DECR),
    ] {
        let e = t.expr(src);
        let x = t.verify_unary(e, id);
        t.verify_name(x, "x");
    }

    // binary
    for (src, id) in [
        ("a = b", expr::ASSIGN),
        ("a == b", expr::EQ),
        ("a != b", expr::NOT_EQ),
        ("a > b", expr::GT),
        ("a >= b", expr::GT_EQ),
        ("a < b", expr::LT),
        ("a <= b", expr::LT_EQ),
        ("a | b", expr::BIT_OR),
        ("a ^ b", expr::BIT_XOR),
        ("a & b", expr::BIT_AND),
        ("a << b", expr::LSHIFT),
        ("a >> b", expr::RSHIFT),
        ("a * b", expr::MUL),
        ("a / b", expr::DIV),
        ("a % b", expr::MOD),
        ("a + b", expr::ADD),
        ("a - b", expr::SUB),
    ] {
        let e = t.expr(src);
        t.verify_binary(e, id);
    }

    // cond
    for (src, id) in [
        ("a || b", expr::COND_OR),
        ("a && b", expr::COND_AND),
        ("a && b && c", expr::COND_AND),
        ("a || b || c || d", expr::COND_OR),
    ] {
        let e = t.expr(src);
        t.verify_cond(e, id);
    }

    // ternary
    let e = t.expr("c ? t : f");
    let (cond, te, fe) = match t.kind(e) {
        ExprKind::Ternary { cond, true_expr, false_expr } => (cond, true_expr, false_expr),
        other => panic!("ClassCastException: {}", other.class_name()),
    };
    t.verify_eq(t.id(e), expr::TERNARY);
    t.verify_name(Some(cond), "c");
    t.verify_name(Some(te), "t");
    t.verify_name(Some(fe), "f");

    // call
    let e = t.expr("c()");
    t.verify_call(Some(e), "c", Some(&[]));
    let e = t.expr("c(a)");
    t.verify_call(Some(e), "c", Some(&["a"]));
    let e = t.expr("c(a, b)");
    t.verify_call(Some(e), "c", Some(&["a", "b"]));
    let e = t.expr("c(a, b, c)");
    t.verify_call(Some(e), "c", Some(&["a", "b", "c"]));
    let e = t.expr("c(a, b).foo");
    let x = t.verify_name(Some(e), "foo");
    t.verify_call(x, "c", Some(&["a", "b"]));
    let e = t.expr("x().y().z()");
    let x = t.verify_call(Some(e), "z", None);
    let x = t.verify_call(x, "y", None);
    t.verify_call(x, "x", None);

    // index
    let e = t.expr("x[i][j]");
    let (target, index) = match t.kind(e) {
        ExprKind::Index { target, index } => (target, index),
        other => panic!("ClassCastException: {}", other.class_name()),
    };
    t.verify_eq(t.id(e), expr::INDEX);
    t.verify_name(Some(index), "j");
    t.verify_eq(t.id(target), expr::INDEX);
    let (tt, ti) = match t.kind(target) {
        ExprKind::Index { target, index } => (target, index),
        other => panic!("ClassCastException: {}", other.class_name()),
    };
    t.verify_name(Some(tt), "x");
    t.verify_name(Some(ti), "i");

    // precedence
    let top = t.expr("a+b*c|d&&e*(f+g)");
    let operands = match t.kind(top) {
        ExprKind::Cond { operands, .. } => operands,
        other => panic!("ClassCastException: {}", other.class_name()),
    };
    let bin = |t: &T, e: ExprId| match t.kind(e) {
        ExprKind::Binary { lhs, rhs, .. } => (lhs, rhs),
        other => panic!("ClassCastException: {}", other.class_name()),
    };
    let (abc, d) = bin(&t, operands[0]);
    let (a, bc) = bin(&t, abc);
    t.verify_name(Some(a), "a");
    let (b, c) = bin(&t, bc);
    t.verify_name(Some(b), "b");
    t.verify_name(Some(c), "c");
    t.verify_name(Some(d), "d");
    let (e, fg) = bin(&t, operands[1]);
    t.verify_name(Some(e), "e");
    let (f, g) = bin(&t, fg);
    t.verify_name(Some(f), "f");
    t.verify_name(Some(g), "g");

    harness.verified += t.verified as i32;
}

