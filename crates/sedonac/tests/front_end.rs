//! Differential tests of the front end (track C1: `MountAstIntoNamespace` .. `ResolveFacets`)
//! against the original sedonac.
//!
//! The expected data under `tests/data/frontend/out` was produced by
//! `tests/java/GenFrontEnd.java` running the original kit pipeline from
//! `reference/sedona/lib/sedonac.jar` (Java 21) up to and including `ResolveFacets`, with the
//! golden kits installed in a temporary Sedona home:
//!
//! ```sh
//! crates/sedonac/tests/java/gen-front-end.sh     # from the repository root
//! ```
//!
//! Inputs: every `src/kits/*/kit.xml` (the resolved AST of every kit must match) and the
//! cases in `tests/data/frontend/cases`: `err-*` are kits with resolve / inherit / normalize
//! / fold / facet errors (the error messages, locations and order must match; for a Java
//! runtime exception, its class and the step that threw it), `fold`, `fold-noopt` (the same
//! source compiled with `-noOptimize`), `misc` and `warn-*` (output on stdout) compile.
//!
//! Track C2 extends this to the whole front end: `tests/data/frontend/static-out` was
//! produced by the same harness with `-Dfrontend.static=true` (`CheckErrors`,
//! `NormalizeExpr`, `ResolveNatives` and `StaticAnalysis` run too; methods also dump their
//! `nativeId`, interpolations their `printMethods`) on every `src/kits` kit, the C1 cases
//! and the C2 corpus `tests/data/frontend/static-cases` (`sa-*`: every check of
//! `CheckErrors`, the errors of `NormalizeExpr` and `ResolveNatives`, the warnings and
//! errors of the analyses):
//!
//! ```sh
//! crates/sedonac/tests/java/gen-front-end-static.sh     # from the repository root
//! ```
//!
//! The dump functions below mirror the Java harness line for line.  Absolute paths are
//! written as `$ROOT` (repository) and `$HOME` (temporary home).

mod common;

use common::{captured_compiler, golden_home, repo_root, SharedBuf};
use sedonac::ast::{BlockId, ExprId, ExprKind, LiteralValue, SlotDefKind, StmtId, StmtKind, TypeDefId, VarRef};
use sedonac::namespace::{type_util, ArrayLen};
use sedonac::steps;
use sedonac::{CResult, Compiler, CompilerError, CompilerStep, Location, SlotRef, TypeRef};
use sedona::util::java;
use sedona::xml::XParser;
use std::path::Path;

struct Norm {
    root: String,
    home: String,
}

impl Norm {
    fn new() -> Norm {
        Norm { root: repo_root().to_string_lossy().into_owned(), home: golden_home().to_string_lossy().into_owned() }
    }
    fn n(&self, s: &str) -> String {
        s.replace(&self.root, "$ROOT").replace(&self.home, "$HOME")
    }
}

type Step = fn(&mut Compiler) -> CResult<()>;

const STEPS: &[(&str, Step)] = &[
    ("InitKitCompile", |c| steps::InitKitCompile::new(c).run()),
    ("ResolveDepends", |c| steps::ResolveDepends::new(c).run()),
    ("ResolveIncludes", |c| steps::ResolveIncludes::new(c).run()),
    ("OrderIrTypes", |c| steps::OrderIrTypes::new(c).run()),
    ("ResolveIR", |c| steps::ResolveIR::new(c).run()),
    ("Parse", |c| steps::Parse::new(c).run()),
    ("MountAstIntoNamespace", |c| steps::MountAstIntoNamespace::new(c).run()),
    ("ResolveTypes", |c| steps::ResolveTypes::new(c).run()),
    ("OrderAstTypes", |c| steps::OrderAstTypes::new(c).run()),
    ("Inherit", |c| steps::Inherit::new(c).run()),
    ("InstanceInit", |c| steps::InstanceInit::new(c).run()),
    ("Normalize", |c| steps::Normalize::new(c).run()),
    ("ResolveExpr", |c| steps::ResolveExpr::new(c).run()),
    ("ConstFolding", |c| steps::ConstFolding::new(c).run()),
    ("ResolveFacets", |c| steps::ResolveFacets::new(c).run()),
];

/// The rest of the front end (track C2), run after [`STEPS`] in "static" mode
/// (`gen-front-end-static.sh`, `-Dfrontend.static=true`).
const STATIC_STEPS: &[(&str, Step)] = &[
    ("CheckErrors", |c| steps::CheckErrors::new(c).run()),
    ("NormalizeExpr", |c| steps::NormalizeExpr::new(c).run()),
    ("ResolveNatives", |c| steps::ResolveNatives::new(c).run()),
    ("StaticAnalysis", |c| steps::StaticAnalysis::new(c).run()),
];

thread_local! {
    /// "static" mode: run [`STATIC_STEPS`] too and dump `nativeId` and `printMethods`.
    static FULL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn full() -> bool {
    FULL.with(|f| f.get())
}

/// `GenFrontEnd.run`
fn run(f: &Path, norm: &Norm) -> String {
    let mut out = String::new();
    let (mut c, buf): (Compiler, SharedBuf) = captured_compiler();
    c.input = Some(f.canonicalize().unwrap());
    c.xml = Some(XParser::from_file(f).and_then(|mut p| p.parse()).unwrap());
    if f.parent().unwrap().file_name().unwrap().to_string_lossy().ends_with("-noopt") {
        c.optimize = false;
    }

    // a panic is a Java runtime exception, which the harness's `catch (Throwable e)` prints
    // as "THROWN <class>"
    // the step that is running, for "THROWN <class> in <step>"
    let mut step_name = "?";
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let extra: &[(&str, Step)] = if full() { STATIC_STEPS } else { &[] };
        for (name, s) in STEPS.iter().chain(extra.iter()) {
            step_name = name;
            s(&mut c)?;
        }
        Ok(())
    }));
    out.push_str(&norm.n(&buf.take()));
    let r: CResult<()> = match r {
        Ok(r) => r,
        Err(p) => {
            let msg = p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()));
            let msg = msg.unwrap_or_default();
            out.push_str(&format!("THROWN {} in {}\n", msg.split(':').next().unwrap_or(""), step_name));
            return out;
        }
    };
    match r {
        Ok(()) => {}
        Err(CompilerError::Compiler(e)) => {
            out.push_str(&format!("FAILED {}\n", norm.n(&e.to_log_string())));
            for e in c.errors() {
                out.push_str(&format!("error {}\n", norm.n(&e.to_log_string())));
            }
            return out;
        }
        Err(CompilerError::Java(e)) => {
            let s = e.to_java_string();
            out.push_str(&format!("THROWN {} in {}\n", s.split(':').next().unwrap_or(""), step_name));
            return out;
        }
    }

    out.push_str("OK\n");
    let kit = c.ast.unwrap();
    for t in c.ns.ast.kit(kit).types.clone() {
        dump_type(&mut out, &c, t);
    }
    for k in &c.kits {
        for t in &c.ns.ir.kit(*k).types {
            let slots: Vec<String> = c.ns.t(TypeRef::Ir(*t)).slots().iter().map(|s| c.ns.s(*s).qname().to_string()).collect();
            out.push_str(&format!("irtype {} slots={}\n", c.ns.ir.type_(*t).qname, slots.join(",")));
        }
    }
    out
}

////////////////////////////////////////////////////////////////
// Dump
////////////////////////////////////////////////////////////////

fn hex(i: i32) -> String {
    java::int_to_hex_string(i)
}

fn loc(l: &Location) -> String {
    format!("{}:{}", l.line, l.col)
}

fn t(c: &Compiler, t: Option<TypeRef>) -> String {
    let t = match t {
        None => return "null".to_string(),
        Some(t) => t,
    };
    let ns = &c.ns;
    match t {
        TypeRef::Array(a) => {
            let a = ns.array(a);
            let len = match a.len {
                None => "none".to_string(),
                Some(l) => match ns.array_len(l) {
                    ArrayLen::Literal(v) => format!("L{}", v),
                    ArrayLen::Define(None) => "Dnull".to_string(),
                    ArrayLen::Define(Some(f)) => format!("D{}", ns.s(*f).qname()),
                    ArrayLen::Unresolved(id) => format!("U{}", id),
                },
            };
            format!("{}[{}{}]", self::t(c, Some(a.of)), len, if a.is_const { ",const" } else { "" })
        }
        TypeRef::Unresolved(u) => format!("Unresolved{{{}}}", ns.unresolved[u.index()].name),
        _ => {
            let kind = match t {
                TypeRef::Ir(_) => "Ir",
                TypeRef::Primitive(_) => "P",
                TypeRef::Stub(_) => "Stub",
                TypeRef::Def(_) => "Def",
                _ => unreachable!(),
            };
            format!("{}@{}", ns.t(t).qname(), kind)
        }
    }
}

fn slot(c: &Compiler, s: Option<SlotRef>) -> String {
    let s = match s {
        None => return "null".to_string(),
        Some(s) => s,
    };
    let kind = match s {
        SlotRef::Ir(_) => {
            if c.ns.s(s).is_field() {
                "IrField"
            } else {
                "IrMethod"
            }
        }
        SlotRef::Def(_) => {
            if c.ns.s(s).is_field() {
                "FieldDef"
            } else {
                "MethodDef"
            }
        }
    };
    format!("{}@{}", c.ns.s(s).qname(), kind)
}

fn exprs(c: &Compiler, a: &[ExprId]) -> String {
    let v: Vec<String> = a.iter().map(|e| expr(c, Some(*e))).collect();
    format!("{{{}}}", v.join(", "))
}

fn var(c: &Compiler, v: VarRef) -> String {
    match v {
        VarRef::Param(p) => {
            let p = c.ns.ast.param(p);
            format!("param {} {}", p.index, p.name)
        }
        VarRef::Local(s) => {
            let l = c.ns.ast.local_def(s);
            format!("local {} {}@{}", l.index, l.name, loc(&c.ns.ast.stmt(s).loc))
        }
    }
}

fn class(name: &str) -> &str {
    &name[name.find('$').map(|i| i + 1).unwrap_or(0)..]
}

fn expr(c: &Compiler, e: Option<ExprId>) -> String {
    let id = match e {
        None => return "null".to_string(),
        Some(e) => e,
    };
    let e = c.ns.ast.expr(id);
    let mut s = format!("{}#{}@{}:{}", class(e.kind.class_name()), e.id, loc(&e.loc), t(c, e.ty));
    if !e.leave {
        s.push_str(" noleave");
    }
    s.push('(');
    match &e.kind {
        ExprKind::Literal { value } => match value {
            LiteralValue::Expr(x) => s.push_str(&expr(c, Some(*x))),
            v => s.push_str(&type_util::to_code_string_safe(&c.ns, v)),
        },
        ExprKind::Unary { operand, .. } => s.push_str(&expr(c, Some(*operand))),
        ExprKind::Binary { lhs, rhs, .. } => s.push_str(&format!("{}, {}", expr(c, Some(*lhs)), expr(c, Some(*rhs)))),
        ExprKind::Cond { operands, .. } => s.push_str(&exprs(c, operands)),
        ExprKind::Ternary { cond, true_expr, false_expr } => {
            s.push_str(&format!("{}, {}, {}", expr(c, Some(*cond)), expr(c, Some(*true_expr)), expr(c, Some(*false_expr))))
        }
        ExprKind::Name(_) | ExprKind::Param { .. } | ExprKind::Local { .. } | ExprKind::Field { .. } | ExprKind::Call { .. } => {
            let n = e.kind.name_expr().unwrap();
            s.push_str(&format!("{}, {}", expr(c, n.target), n.name));
            if n.safe_nav {
                s.push_str(", safeNav");
            }
            match &e.kind {
                ExprKind::Param { def, .. } => s.push_str(&format!(", {}", var(c, VarRef::Param(*def)))),
                ExprKind::Local { def, .. } => s.push_str(&format!(", {}", var(c, VarRef::Local(*def)))),
                ExprKind::Field { field, .. } => s.push_str(&format!(", {}", slot(c, Some(*field)))),
                ExprKind::Call { method, args, .. } => {
                    s.push_str(&format!(", {}, {}", slot(c, *method), exprs(c, c.ns.ast.expr_list(*args))))
                }
                _ => {}
            }
        }
        ExprKind::Index { target, index } => s.push_str(&format!("{}, {}", expr(c, Some(*target)), expr(c, Some(*index)))),
        ExprKind::Cast { target } => s.push_str(&expr(c, Some(*target))),
        ExprKind::InitArray { field, length } => s.push_str(&format!("{}, {}", expr(c, *field), expr(c, *length))),
        ExprKind::Interpolation { parts, call_ok, print_methods } => {
            s.push_str(&exprs(c, parts));
            if *call_ok {
                s.push_str(", callOk");
            }
            if let (true, Some(pm)) = (full(), print_methods) {
                let v: Vec<String> = pm.iter().map(|m| slot(c, *m)).collect();
                s.push_str(&format!(", print={{{}}}", v.join(", ")));
            }
        }
        ExprKind::New { of, array_length } => s.push_str(&format!("{}, {}", t(c, Some(*of)), expr(c, *array_length))),
        ExprKind::Delete { target } => s.push_str(&expr(c, Some(*target))),
        ExprKind::This | ExprKind::Super | ExprKind::InitVirt | ExprKind::InitComp | ExprKind::StaticType => {}
    }
    s.push(')');
    s
}

fn block(out: &mut String, c: &Compiler, indent: &str, b: Option<BlockId>) {
    let b = match b {
        None => {
            out.push_str(&format!("{}null\n", indent));
            return;
        }
        Some(b) => c.ns.ast.block(b),
    };
    out.push_str(&format!("{}{{ @{}\n", indent, loc(&b.loc)));
    for s in &b.stmts {
        stmt(out, c, &format!("{}  ", indent), *s);
    }
    out.push_str(&format!("{}}}\n", indent));
}

fn stmt(out: &mut String, c: &Compiler, indent: &str, s: StmtId) {
    let st = c.ns.ast.stmt(s);
    out.push_str(&format!("{}{}#{}@{}", indent, class(st.kind.class_name()), st.id, loc(&st.loc)));
    if let Some(l) = &st.label {
        out.push_str(&format!(" label={}", l));
    }
    out.push(' ');
    let inn = format!("{}  ", indent);
    match &st.kind {
        StmtKind::ExprStmt { expr: e } => out.push_str(&format!("{}\n", expr(c, Some(*e)))),
        StmtKind::LocalDef(l) => out.push_str(&format!(
            "{} {} index={} declared={} init={}\n",
            l.name,
            t(c, Some(l.ty)),
            l.index,
            l.declared,
            expr(c, l.init)
        )),
        StmtKind::Return { expr: e, foreach_depth } => out.push_str(&format!("foreachDepth={} {}\n", foreach_depth, expr(c, *e))),
        StmtKind::If { cond, true_block, false_block } => {
            out.push_str(&format!("{}\n", expr(c, Some(*cond))));
            block(out, c, &inn, Some(*true_block));
            if false_block.is_some() {
                block(out, c, &inn, *false_block);
            }
        }
        StmtKind::For { init, cond, update, block: b } => {
            out.push_str(&format!("cond={} update={}\n", expr(c, *cond), expr(c, *update)));
            if let Some(i) = init {
                stmt(out, c, &inn, *i);
            }
            block(out, c, &inn, Some(*b));
        }
        StmtKind::Foreach { local, array, length, block: b } => {
            out.push_str(&format!("array={} length={}\n", expr(c, Some(*array)), expr(c, *length)));
            stmt(out, c, &inn, *local);
            block(out, c, &inn, Some(*b));
        }
        StmtKind::While { cond, block: b } | StmtKind::DoWhile { cond, block: b } => {
            out.push_str(&format!("{}\n", expr(c, *cond)));
            block(out, c, &inn, Some(*b));
        }
        StmtKind::Assert { cond } => out.push_str(&format!("{}\n", expr(c, Some(*cond)))),
        StmtKind::Goto { dest_label, dest_stmt, .. } => out.push_str(&format!(
            "{} -> {}\n",
            dest_label,
            dest_stmt.map(|d| loc(&c.ns.ast.stmt(d).loc)).unwrap_or_else(|| "null".to_string())
        )),
        StmtKind::Switch { cond, cases, default_block } => {
            out.push_str(&format!("{}\n", expr(c, Some(*cond))));
            for case in cases {
                out.push_str(&format!("{}case @{} {}\n", inn, loc(&case.loc), expr(c, Some(case.label))));
                if case.block.is_some() {
                    block(out, c, &format!("{}  ", inn), case.block);
                }
            }
            if default_block.is_some() {
                out.push_str(&format!("{}default\n", inn));
                block(out, c, &format!("{}  ", inn), *default_block);
            }
        }
        StmtKind::Break | StmtKind::Continue => out.push('\n'),
    }
}

fn dump_type(out: &mut String, c: &Compiler, td: TypeDefId) {
    let ns = &c.ns;
    let ty = ns.ast.type_def(td);
    out.push_str(&format!(
        "type {} @{} flags={} id={} base={} facets={}\n",
        ty.qname,
        loc(ty.loc()),
        hex(ty.flags),
        ty.id,
        t(c, ty.base),
        ty.node.facets()
    ));
    out.push_str("  slots");
    for s in &ty.slots {
        out.push_str(&format!(" {}", slot(c, Some(*s))));
    }
    out.push('\n');
    for s in ns.ast.slot_defs(td) {
        let d = ns.ast.slot(s);
        let common = format!(
            " @{} flags={} rt={} synthetic={} overrides={} facets={}",
            loc(d.loc()),
            hex(d.flags),
            hex(ns.s(SlotRef::Def(s)).rt_flags()),
            d.synthetic,
            slot(c, d.overrides),
            d.node.facets()
        );
        match &d.kind {
            SlotDefKind::Field(f) => {
                out.push_str(&format!("  field {} {}{} ctorLengthParam={}\n", d.name, t(c, Some(f.ty)), common, f.ctor_length_param));
                out.push_str(&format!("    init {}\n", expr(c, f.init)));
                let args = match f.ctor_args {
                    None => "null".to_string(),
                    Some(l) => exprs(c, ns.ast.expr_list(l)),
                };
                out.push_str(&format!("    ctorArgs {}\n", args));
            }
            SlotDefKind::Method(m) => {
                out.push_str(&format!(
                    "  method {} {}{} maxLocals={} initStmtIndex={}{}\n",
                    d.name,
                    t(c, Some(m.ret)),
                    common,
                    m.max_locals,
                    m.init_stmt_index,
                    if full() { format!(" nativeId={}", m.native_id.as_ref().map(|n| n.to_string()).unwrap_or_else(|| "null".to_string())) } else { String::new() }
                ));
                for p in &m.params {
                    let p = ns.ast.param(*p);
                    out.push_str(&format!("    param {} {} {}\n", p.index, p.name, t(c, Some(p.ty))));
                }
                if m.code.is_some() {
                    block(out, c, "    ", m.code);
                }
            }
        }
    }
}

////////////////////////////////////////////////////////////////
// Tests
////////////////////////////////////////////////////////////////

fn check(kit_xml: &Path) -> Option<String> {
    let norm = Norm::new();
    let name = kit_xml.parent().unwrap().file_name().unwrap().to_string_lossy().into_owned();
    let out_dir = if full() { "static-out" } else { "out" };
    let expected_path = repo_root().join("crates/sedonac/tests/data/frontend").join(out_dir).join(format!("{}.txt", name));
    let expected = std::fs::read_to_string(&expected_path).unwrap_or_else(|e| panic!("{}: {}", expected_path.display(), e));
    let actual = run(kit_xml, &norm);
    if actual == expected {
        return None;
    }
    let (a, e): (Vec<&str>, Vec<&str>) = (actual.lines().collect(), expected.lines().collect());
    let i = a.iter().zip(e.iter()).position(|(x, y)| x != y).unwrap_or(a.len().min(e.len()));
    Some(format!(
        "{}: first difference at line {}:\n  expected: {}\n  actual:   {}",
        name,
        i + 1,
        e.get(i).unwrap_or(&"<eof>"),
        a.get(i).unwrap_or(&"<eof>")
    ))
}

fn check_all(dir: &Path) {
    golden_home();
    let mut kits: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path().join("kit.xml"))
        .filter(|p| p.exists())
        .collect();
    kits.sort();
    assert!(!kits.is_empty());
    let failures: Vec<String> = kits.iter().filter_map(|k| check(k)).collect();
    assert!(failures.is_empty(), "{} of {} differ:\n{}", failures.len(), kits.len(), failures.join("\n"));
}

/// The resolved AST of every kit of `src/kits` matches the original's.
#[test]
fn src_kits() {
    check_all(&repo_root().join("src/kits"));
}

/// Error corpus and small cases: errors, locations and order match the original's.
#[test]
fn cases() {
    check_all(&repo_root().join("crates/sedonac/tests/data/frontend/cases"));
}

/// Track C2: every kit of `src/kits` through `StaticAnalysis` matches the original's
/// (`tests/data/frontend/static-out`, from `tests/java/gen-front-end-static.sh`).
#[test]
fn src_kits_static() {
    FULL.with(|f| f.set(true));
    check_all(&repo_root().join("src/kits"));
}

/// Track C2: the C1 cases and the CheckErrors / NormalizeExpr / ResolveNatives /
/// StaticAnalysis error and warning corpus (`tests/data/frontend/static-cases`) through
/// `StaticAnalysis`: errors, warnings, locations and order match the original's.
#[test]
fn cases_static() {
    FULL.with(|f| f.set(true));
    check_all(&repo_root().join("crates/sedonac/tests/data/frontend/cases"));
    check_all(&repo_root().join("crates/sedonac/tests/data/frontend/static-cases"));
}
