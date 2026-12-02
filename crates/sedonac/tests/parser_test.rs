//! Port of `sedonac/test/ParserTest.java`.
//!
//! Same checks in the same order; the number of verifies must match the Java run recorded
//! in `testdata/golden/sedonac-test.out` (`ParserTest.testExpr [219 verifies]`).

use sedonac::ast::{expr, ExprId, ExprKind, LiteralValue};
use sedonac::compiler::Compiler;
use sedonac::parser::Parser;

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

#[test]
fn test_expr() {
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

    // testdata/golden/sedonac-test.out: "-- sedonac.test.ParserTest.testExpr [219 verifies]"
    assert_eq!(t.verified, 219);
}

/// The `Parse` step: types of every source file appended to the kit, `@testonly` added for
/// test sources, a missing file skipped without a recorded error (the original's
/// `Tokenizer.readFile` throws a `CompilerException` it never records), parse errors
/// collected and then thrown by `quitIfErrors`.
#[test]
fn parse_step() {
    use sedonac::ast::KitDef;
    use sedonac::compiler_step::CompilerStep;
    use sedonac::location::Location;
    use sedonac::source_file::SourceFile;
    use sedonac::steps::parse::Parse;

    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("parse_step");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("A.sedona"), "class A { int x }\nclass B extends A { }\n").unwrap();
    std::fs::write(dir.join("T.sedona"), "class T { void f() { } }\n").unwrap();
    std::fs::write(dir.join("Bad.sedona"), "class Bad { int x = }\n").unwrap();

    let setup = |files: &[(&str, bool)]| {
        let mut c = Compiler::new();
        let mut k = KitDef::new(Location::from_string("kit.xml"));
        k.name = "foo".to_string();
        c.ast = Some(c.ns.ast.add_kit(k));
        c.source_files = files.iter().map(|(f, t)| SourceFile { file: dir.join(f), test_only: *t }).collect();
        c
    };

    let mut c = setup(&[("A.sedona", false), ("Missing.sedona", false), ("T.sedona", true)]);
    Parse::new(&mut c).run().unwrap();
    let kit = c.ast.unwrap();
    let types = c.ns.ast.kit(kit).types.clone();
    let names: Vec<&str> = types.iter().map(|t| c.ns.ast.type_def(*t).qname.as_str()).collect();
    assert_eq!(names, ["foo::A", "foo::B", "foo::T"]);
    assert!(c.errors().is_empty());
    let facets: Vec<&str> = types.iter().flat_map(|t| c.ns.ast.type_def(*t).node.facet_defs.iter().map(|f| f.name.as_str())).collect();
    assert_eq!(facets, ["testonly"]);
    let t = c.ns.ast.type_def(types[2]);
    let f = &t.node.facet_defs[0];
    assert_eq!(f.loc, t.node.loc);
    assert_eq!(c.ns.expr_to_string(f.val), "true");

    let mut c = setup(&[("Bad.sedona", false), ("A.sedona", false)]);
    let err = Parse::new(&mut c).run().unwrap_err();
    assert_eq!(err.message(), Some("Expected expression, not '}'"));
    let errs = c.errors();
    assert_eq!(errs.len(), 1);
    assert_eq!(errs[0].location.as_ref().unwrap().line, 1);
    assert_eq!(errs[0].location.as_ref().unwrap().col, 21);
    // quitIfErrors threw before the types were stored
    assert!(c.ns.ast.kit(c.ast.unwrap()).types.is_empty());
}

/// The remaining `write(AstWriter)` methods: `FacetDef`, `Expr`, `ParamDef`, `NativeDef`,
/// `Stmt.Case` (expected text follows the Java bodies: `@name=` + `val.write`, `out.w(this)`,
/// `out.w(toString()).nl()`, `indent "case:" label nl` + block).
#[test]
fn ast_writer_small_nodes() {
    use sedonac::ast::{AstWriter, KitDef, StmtKind};
    use sedonac::compiler_step::CompilerStep;
    use sedonac::location::Location;
    use sedonac::source_file::SourceFile;
    use sedonac::steps::parse::Parse;

    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("ast_writer_small_nodes");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("W.sedona"),
        "@summary=\"hi\" @tag class W { void f(int a, Str b) { switch (a) { case 1: return } } }\n",
    )
    .unwrap();
    let mut c = Compiler::new();
    let mut k = KitDef::new(Location::from_string("kit.xml"));
    k.name = "foo".to_string();
    c.ast = Some(c.ns.ast.add_kit(k));
    c.source_files = vec![SourceFile { file: dir.join("W.sedona"), test_only: false }];
    Parse::new(&mut c).run().unwrap();
    let t = c.ns.ast.kit(c.ast.unwrap()).types[0];
    let ns = &c.ns;

    let mut out = AstWriter::new();
    for f in &ns.ast.type_def(t).node.facet_defs {
        ns.write_facet_def(&mut out, f);
        out.w(" ");
    }
    assert_eq!(out.out, "@summary=\"hi\" @tag=true ");

    let m = match ns.ast.type_def(t).slots[0] {
        sedonac::namespace::SlotRef::Def(s) => s,
        _ => panic!(),
    };
    let md = match &ns.ast.slot(m).kind {
        sedonac::ast::SlotDefKind::Method(md) => md,
        _ => panic!(),
    };
    let mut out = AstWriter::new();
    for p in &md.params {
        ns.write_param_def(&mut out, *p);
        out.w(";");
    }
    assert_eq!(out.out, "int a;Str b;");

    let sw = ns.ast.block(md.code.unwrap()).stmts[0];
    let StmtKind::Switch { cond, cases, .. } = &ns.ast.stmt(sw).kind else { panic!() };
    let mut out = AstWriter::new();
    ns.write_expr(&mut out, *cond);
    out.indent += 1;
    out.nl();
    ns.write_case(&mut out, &cases[0]);
    assert_eq!(out.out, "a\n  case:1\n    return \n");

    let n = sedonac::ast::NativeDef::new(
        Location::from_string("kit.xml"),
        "sys::Sys.ticks",
        sedonac::namespace::NativeId::parse(None, "2::7").unwrap(),
    );
    let mut out = AstWriter::new();
    ns.write_native_def(&mut out, &n);
    assert_eq!(out.out, "native sys::Sys.ticks = 2::7\n");
}
