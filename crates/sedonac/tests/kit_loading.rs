//! Differential tests of the namespace / kit-loading steps against the original sedonac.
//!
//! The expected data under `tests/data/namespace` was produced by
//! `tests/java/GenNamespace.java` running the original steps from
//! `reference/sedona/lib/sedonac.jar` (Java 21), with the golden kits installed in a
//! temporary Sedona home:
//!
//! ```sh
//! crates/sedonac/tests/java/gen-namespace.sh     # from the repository root
//! ```
//!
//! * `image-<name>.txt`: `InitImageCompile`, `ReadKits`, `FilterTestClasses`,
//!   `OrderIrTypes`, `ResolveIR` on `scode/<name>.xml` (all four) and on the fixtures
//!   `tests/data/namespace/scode/img-*.xml` (errors and warnings of `InitImageCompile`,
//!   per-depend `test`, `FilterTestClasses` removing test types, `ResolveIR` errors), then the kits in order, the
//!   namespace's kit map order, every type (in `flat.types` order) with its base, flags,
//!   facets and slots (resolved types, op arguments), and the `IrFlat` lists;
//! * `kits.txt`: `InitKitCompile` (the `KitDef`: depends, includes, natives, source files in
//!   order) then `ResolveDepends` + `ResolveIncludes` on every `src/kits/*/kit.xml` and on
//!   the cases in `tests/data/namespace/kits` (errors, successful `<include>`s with
//!   auto-included base types, a dependency cycle ending in `StackOverflowError`, a
//!   dangling source symlink).
//!
//! The Sedona home also holds the fixture kits of `tests/data/namespace/homekits` (see
//! `tests/common`).
//!
//! Absolute paths are written as `$ROOT` (repository) and `$HOME` (temporary home).  The
//! dump functions below mirror the Java harness line for line.

mod common;

use common::{captured_compiler, golden_home, repo_root, SharedBuf};
use sedonac::ast::{ExprId, ExprKind};
use sedonac::ir::{IrSlotKind, IrTypeId, ResolvedArg};
use sedonac::namespace::{type_util, ArrayLen};
use sedonac::scode::scode as SCode;
use sedonac::steps;
use sedonac::{CResult, Compiler, CompilerError, CompilerStep, KitRef, SlotRef, TypeRef};
use sedona::util::java;
use sedona::xml::XParser;
use std::path::Path;

struct Norm {
    root: String,
    home: String,
}

impl Norm {
    fn new() -> Norm {
        Norm {
            root: repo_root().to_string_lossy().into_owned(),
            home: golden_home().to_string_lossy().into_owned(),
        }
    }
    fn n(&self, s: &str) -> String {
        s.replace(&self.root, "$ROOT").replace(&self.home, "$HOME")
    }
}

fn new_compiler(f: &Path) -> (Compiler, SharedBuf) {
    let (mut c, buf) = captured_compiler();
    c.input = Some(f.canonicalize().unwrap());
    c.xml = Some(XParser::from_file(f).and_then(|mut p| p.parse()).unwrap());
    (c, buf)
}

/// `GenNamespace.run`: run the steps, append the log; on a `CompilerException` append the
/// failure and every recorded error.
fn run(out: &mut String, norm: &Norm, buf: &SharedBuf, c: &mut Compiler, steps: &[fn(&mut Compiler) -> CResult<()>]) -> bool {
    // a panic is a Java runtime exception (or Error), which the harness's
    // `catch (Throwable e)` prints as "THROWN <e>"
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        for s in steps {
            s(c)?;
        }
        Ok(())
    }));
    std::panic::set_hook(prev);
    out.push_str(&norm.n(&buf.take()));
    let r: CResult<()> = match r {
        Ok(r) => r,
        Err(p) => {
            let msg = p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()));
            out.push_str(&format!("THROWN {}\n", norm.n(&msg.unwrap_or_default())));
            return false;
        }
    };
    match r {
        Ok(()) => true,
        Err(CompilerError::Compiler(e)) => {
            out.push_str(&format!("FAILED {}\n", norm.n(&e.to_log_string())));
            for e in c.errors() {
                out.push_str(&format!("error {}\n", norm.n(&e.to_log_string())));
            }
            false
        }
        Err(CompilerError::Java(e)) => {
            out.push_str(&format!("THROWN {}\n", norm.n(&e.to_java_string())));
            false
        }
    }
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
                    ArrayLen::Literal(v) => format!("Literal:{}", v),
                    ArrayLen::Define(None) => "Define:null".to_string(),
                    ArrayLen::Define(Some(f)) => format!("Define:{}", ns.s(*f).qname()),
                    ArrayLen::Unresolved(id) => format!("Unresolved:{}", id),
                },
            };
            format!("Array{{{},{},{}}}", self::t(c, Some(a.of)), len, a.is_const)
        }
        TypeRef::Unresolved(u) => format!("Unresolved{{{}}}", ns.unresolved[u.index()].name),
        _ => {
            let kind = match t {
                TypeRef::Ir(_) => "Ir",
                TypeRef::Primitive(_) => "Primitive",
                TypeRef::Stub(_) => "Stub",
                TypeRef::Def(_) => "Def",
                _ => unreachable!(),
            };
            format!("{}{{{}}}", ns.t(t).qname(), kind)
        }
    }
}

fn slot(c: &Compiler, s: Option<SlotRef>) -> String {
    let s = match s {
        None => return "null".to_string(),
        Some(s) => s,
    };
    let class = match s {
        SlotRef::Ir(id) => match c.ns.ir.slot(id).kind {
            IrSlotKind::Field(_) => "IrField",
            IrSlotKind::Method(_) => "IrMethod",
        },
        SlotRef::Def(_) => {
            if c.ns.s(s).is_field() {
                "sedonac.ast.FieldDef"
            } else {
                "sedonac.ast.MethodDef"
            }
        }
    };
    format!("{}{{{}}}", c.ns.s(s).qname(), class)
}

fn expr(c: &Compiler, e: Option<ExprId>) -> String {
    let e = match e {
        None => return "null".to_string(),
        Some(e) => c.ns.ast.expr(e),
    };
    match &e.kind {
        ExprKind::Literal { value } => format!("Literal:{}", type_util::to_code_string_safe(&c.ns, value)),
        ExprKind::Field { field, .. } => format!("Field:{}", slot(c, Some(*field))),
        k => match k.name_expr() {
            Some(n) => format!("Name:{}", n.name),
            None => k.class_name().to_string(),
        },
    }
}

fn hex(i: i32) -> String {
    java::int_to_hex_string(i)
}

fn dump_type(out: &mut String, c: &Compiler, ty: IrTypeId) {
    let ns = &c.ns;
    let ty = ns.ir.type_(ty);
    out.push_str(&format!(
        "type {} kit={} id={} flags={} base={} facets={}\n",
        ty.qname,
        ns.ir.kit(ty.kit).name,
        ty.id,
        hex(ty.flags),
        t(c, ty.base),
        ty.facets
    ));
    for s in &ty.declared {
        let s = ns.ir.slot(*s);
        match &s.kind {
            IrSlotKind::Field(f) => out.push_str(&format!(
                "  field {} flags={} rt={} type={} facets={} arrayInit={} define={} ctorLengthParam={} ctorLengthArg={}\n",
                s.name,
                hex(s.flags),
                hex(s.rt_flags),
                t(c, Some(f.ty)),
                s.facets,
                f.array_init,
                expr(c, f.define),
                f.ctor_length_param,
                expr(c, f.ctor_length_arg)
            )),
            IrSlotKind::Method(m) => {
                let params: Vec<String> = m.params.iter().map(|p| t(c, Some(*p))).collect();
                out.push_str(&format!(
                    "  method {} flags={} rt={} ret={} params=({}) facets={} native={} maxLocals={} code={}\n",
                    s.name,
                    hex(s.flags),
                    hex(s.rt_flags),
                    t(c, Some(m.ret)),
                    params.join(","),
                    s.facets,
                    m.native_id.as_ref().map(|n| n.to_string()).unwrap_or_else(|| "null".to_string()),
                    m.max_locals,
                    m.code.as_ref().map(|c| c.len().to_string()).unwrap_or_else(|| "null".to_string())
                ));
                if let Some(code) = &m.code {
                    for (j, op) in code.iter().enumerate() {
                        let at = op.arg_type();
                        if at != SCode::typeArg && at != SCode::slotArg && at != SCode::methodArg && at != SCode::fieldArg {
                            continue;
                        }
                        let rs = match &op.resolved_arg {
                            None => "null".to_string(),
                            Some(ResolvedArg::Type(x)) => t(c, Some(*x)),
                            Some(ResolvedArg::Slot(x)) => slot(c, Some(*x)),
                            Some(ResolvedArg::Literal(_)) => "sedonac.ast.Expr$Literal".to_string(),
                        };
                        out.push_str(&format!(
                            "    op {} {} {} -> {}\n",
                            j,
                            SCode::name(op.opcode),
                            op.arg.as_deref().unwrap_or("null"),
                            rs
                        ));
                    }
                }
            }
        }
    }
}

fn type_list(c: &Compiler, a: &[IrTypeId]) -> String {
    a.iter().map(|t| format!(" {}", c.ns.ir.type_(*t).qname)).collect()
}

fn slot_list(c: &Compiler, a: &[sedonac::ir::IrSlotId]) -> String {
    a.iter().map(|s| format!(" {}", c.ns.ir.slot(*s).qname)).collect()
}

fn ns_kits(c: &Compiler) -> String {
    c.ns.kits().iter().map(|k| format!(" {}", c.ns.k(*k).name())).collect()
}

fn opt<T: std::fmt::Display>(v: &Option<T>) -> String {
    match v {
        Some(v) => v.to_string(),
        None => "null".to_string(),
    }
}

fn image(norm: &Norm, f: &Path) -> String {
    let mut out = String::new();
    let (mut c, buf) = new_compiler(f);
    let ok = run(
        &mut out,
        norm,
        &buf,
        &mut c,
        &[
            |c| steps::InitImageCompile::new(c).run(),
            |c| steps::ReadKits::new(c).run(),
            |c| steps::FilterTestClasses::new(c).run(),
            |c| steps::OrderIrTypes::new(c).run(),
            |c| steps::ResolveIR::new(c).run(),
        ],
    );

    if let Some(im) = &c.image {
        out.push_str(&format!(
            "image endian={} blockSize={} refSize={} main={} resume={} debug={} test={} armDouble={}\n",
            im.endian,
            im.block_size,
            im.ref_size,
            opt(&im.main),
            opt(&im.resume),
            im.debug,
            im.test,
            im.arm_double
        ));
    }
    if !ok {
        return out;
    }

    for k in &c.kits {
        let k = c.ns.ir.kit(*k);
        let loc = norm.n(&opt(&k.loc));
        out.push_str(&format!(
            "kit {} version={} test={} file={} loc={} types={}\n",
            k.name,
            opt(&k.version),
            k.test,
            opt(&k.file),
            loc,
            k.types.len()
        ));
    }
    out.push_str(&format!("nskits{}\n", ns_kits(&c)));
    out.push_str(&format!(
        "stubs obj={} str={} type={}\n",
        t(&c, Some(c.ns.obj_type)),
        t(&c, Some(c.ns.str_type)),
        t(&c, Some(c.ns.type_type))
    ));

    let flat = c.flat.as_ref().unwrap();
    for ty in &flat.types {
        dump_type(&mut out, &c, *ty);
    }
    out.push_str(&format!("flat.reflectiveTypes{}\n", type_list(&c, &flat.reflective_types)));
    out.push_str(&format!("flat.virtTypes{}\n", type_list(&c, &flat.virt_types)));
    out.push_str(&format!("flat.compTypes{}\n", type_list(&c, &flat.comp_types)));
    out.push_str(&format!("flat.reflectiveSlots{}\n", slot_list(&c, &flat.reflective_slots)));
    out.push_str(&format!("flat.fields{}\n", slot_list(&c, &flat.fields)));
    out.push_str(&format!("flat.staticFields{}\n", slot_list(&c, &flat.static_fields)));
    out.push_str(&format!("flat.logDefines{}\n", slot_list(&c, &flat.log_defines)));
    out.push_str(&format!("flat.methods{}\n", slot_list(&c, &flat.methods)));
    out.push_str(&format!("flat.staticInits{}\n", slot_list(&c, &flat.static_inits)));
    out
}

/// One `== kit` section of `kits.txt`; with `resolve == false` only the `-- init` part
/// (which does not read any kit).
fn kit(norm: &Norm, rel: &str, resolve: bool) -> String {
    let f = repo_root().join(rel);
    let mut out = String::new();
    out.push_str(&format!("== kit {}\n", norm.n(&f.to_string_lossy())));
    out.push_str("-- init\n");
    let (mut c, buf) = new_compiler(&f);
    let ok = run(&mut out, norm, &buf, &mut c, &[|c| steps::InitKitCompile::new(c).run()]);
    if let Some(k) = c.ast {
        let k = c.ns.ast.kit(k);
        out.push_str(&format!(
            "kitdef {} vendor={} version={} description={} includeSource={} doc={} loc={}\n",
            k.name,
            k.vendor,
            opt(&k.version),
            k.description,
            k.include_source,
            k.doc,
            norm.n(&k.loc.to_string())
        ));
        for d in &k.depends {
            out.push_str(&format!("depend {} loc={}\n", d.depend, norm.n(&d.loc.to_string())));
        }
        for inc in &k.includes {
            out.push_str(&format!(
                "include {} loc={} types=[{}]\n",
                inc.depend,
                norm.n(&inc.loc.to_string()),
                inc.type_to_source.keys().join(", ")
            ));
        }
        for n in &k.natives {
            out.push_str(&format!("native {} = {} loc={}\n", n.qname, n.id, norm.n(&n.loc.to_string())));
        }
    }
    for sf in &c.source_files {
        out.push_str(&format!("source {} testOnly={}\n", norm.n(&sf.file.to_string_lossy()), sf.test_only));
    }
    if !ok || !resolve {
        return out;
    }

    out.push_str("-- resolve\n");
    let ok = run(
        &mut out,
        norm,
        &buf,
        &mut c,
        &[|c| steps::ResolveDepends::new(c).run(), |c| steps::ResolveIncludes::new(c).run()],
    );
    for x in &c.kits {
        let x = c.ns.ir.kit(*x);
        out.push_str(&format!(
            "kit {} version={} file={} loc={} types={}\n",
            x.name,
            opt(&x.version),
            opt(&x.file),
            norm.n(&opt(&x.loc)),
            x.types.len()
        ));
    }
    out.push_str(&format!("nskits{}\n", ns_kits(&c)));
    if ok {
        let k = c.ns.ast.kit(c.ast.unwrap());
        out.push_str(&format!("asttypes {}\n", k.types.len()));
        for inc in &k.includes {
            let src = match inc.source_kit {
                Some(s) => c.ns.k(KitRef::Ir(s)).name().to_string(),
                None => "null".to_string(),
            };
            let map: Vec<String> =
                inc.type_to_source.iter().map(|(k, v)| format!("{}={}", k, v.as_deref().unwrap_or("null"))).collect();
            out.push_str(&format!("include {} source={} types={{{}}}\n", inc.depend, src, map.join(", ")));
        }
    }
    out
}

fn data(name: &str) -> String {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/namespace").join(name);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {}", p.display(), e))
}

/// Compare line by line so a failure shows the first differing line.
fn assert_same(name: &str, expected: &str, actual: &str) {
    if expected == actual {
        return;
    }
    let el: Vec<&str> = expected.lines().collect();
    let al: Vec<&str> = actual.lines().collect();
    for i in 0..el.len().max(al.len()) {
        let e = el.get(i).copied().unwrap_or("<eof>");
        let a = al.get(i).copied().unwrap_or("<eof>");
        if e != a {
            panic!("{}: first difference at line {}\n  java: {}\n  rust: {}", name, i + 1, e, a);
        }
    }
    panic!("{}: outputs differ (line endings?)", name);
}

/// The `kits.txt` sections, split at `== kit` lines: (relative kit.xml path, section).
fn kit_sections() -> Vec<(String, String)> {
    let text = data("kits.txt");
    let mut sections: Vec<(String, String)> = Vec::new();
    for line in text.split_inclusive('\n') {
        if let Some(path) = line.strip_prefix("== kit $ROOT/") {
            sections.push((path.trim_end().to_string(), String::new()));
        }
        sections.last_mut().expect("kits.txt starts with == kit").1.push_str(line);
    }
    sections
}

/// Gate (2), first half: `InitKitCompile` on every kit.xml (needs no kit reading).
#[test]
fn init_kit_compile_matches_java() {
    let norm = Norm::new();
    for (rel, expected) in kit_sections() {
        let actual = kit(&norm, &rel, false);
        let expected = match expected.find("-- resolve\n") {
            Some(i) => &expected[..i],
            None => &expected[..],
        };
        assert_same(&rel, expected, &actual);
    }
}

/// Gate (2): `InitKitCompile` + `ResolveDepends` + `ResolveIncludes` on every kit.xml.
#[test]
fn resolve_depends_matches_java() {
    let norm = Norm::new();
    for (rel, expected) in kit_sections() {
        let actual = kit(&norm, &rel, true);
        assert_same(&rel, &expected, &actual);
    }
}

/// Gate (1): the namespace after the image pipeline's loading steps.
#[test]
fn image_namespace_matches_java() {
    let norm = Norm::new();
    let images = image_cases();
    assert!(images.len() >= 14, "missing image-*.txt data: {:?}", images);
    for (name, f) in images {
        let actual = image(&norm, &f);
        assert_same(&name, &data(&format!("image-{}.txt", name)), &actual);
    }
}

/// Every recorded `image-<name>.txt` with its input: `scode/<name>.xml` of the repository,
/// or the fixture `tests/data/namespace/scode/<name>.xml` (error cases, per-depend `test`
/// attributes, unresolvable IR).
fn image_cases() -> Vec<(String, std::path::PathBuf)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/namespace");
    let mut acc = Vec::new();
    for entry in std::fs::read_dir(&dir).unwrap() {
        let file = entry.unwrap().file_name().to_string_lossy().into_owned();
        let name = match file.strip_prefix("image-").and_then(|f| f.strip_suffix(".txt")) {
            Some(n) => n.to_string(),
            None => continue,
        };
        let repo = repo_root().join(format!("scode/{}.xml", name));
        let f = if repo.exists() { repo } else { dir.join(format!("scode/{}.xml", name)) };
        assert!(f.exists(), "{}", f.display());
        acc.push((name, f));
    }
    acc.sort();
    acc
}

/// `InitImageCompile` alone (no kit reading): the image settings and errors.
#[test]
fn init_image_compile_matches_java() {
    let norm = Norm::new();
    for name in ["x86-test", "platUnix"] {
        let f = repo_root().join(format!("scode/{}.xml", name));
        let (mut c, buf) = new_compiler(&f);
        let mut out = String::new();
        assert!(run(&mut out, &norm, &buf, &mut c, &[|c| steps::InitImageCompile::new(c).run()]));
        let im = c.image.as_ref().unwrap();
        let line = format!(
            "image endian={} blockSize={} refSize={} main={} resume={} debug={} test={} armDouble={}",
            im.endian,
            im.block_size,
            im.ref_size,
            opt(&im.main),
            opt(&im.resume),
            im.debug,
            im.test,
            im.arm_double
        );
        let expected = data(&format!("image-{}.txt", name));
        assert!(expected.lines().any(|l| l == line), "{}: {}", name, line);
        let names: Vec<String> = c.kits.iter().map(|k| c.ns.ir.kit(*k).name.clone()).collect();
        let expected_names: Vec<String> =
            expected.lines().filter_map(|l| l.strip_prefix("kit ")).map(|l| l.split(' ').next().unwrap().to_string()).collect();
        assert_eq!(names, expected_names);
    }
}
