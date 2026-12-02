//! Differential tests of `IrReader` / `IrWriter` against the original (track (b)).
//!
//! The expected data under `tests/data/ir` was produced by `tests/java/GenIr.java` running
//! the original `sedonac.jar` on Java 21 (from the repo root):
//!
//! ```sh
//! javac -cp reference/sedona/lib/sedonac.jar:reference/sedona/lib/sedona.jar \
//!       -d "$TMPDIR/genir" crates/sedonac/tests/java/GenIr.java
//! java -Dsedona.home=reference/sedona -Duser.language=en -Duser.country=US \
//!      -cp reference/sedona/lib/sedonac.jar:reference/sedona/lib/sedona.jar:"$TMPDIR/genir" \
//!      GenIr testdata/golden/kits crates/sedonac/tests/data/ir
//! ```
//!
//! * `<kit>.dump`: the model `IrReader` builds for every `.ir` entry of each golden kit.
//! * `errors.txt`: what `IrReader` does with each `tests/data/ir/errors/*.ir` input.
//! * `roundtrip.txt`: each entry read with `IrReader`, resolved like an image compile
//!   (`OrderIrTypes`, `ResolveIR`), written with `IrWriter`, and compared with the entry
//!   bytes.  The original is not byte-identical for two reasons, both by design:
//!   `Parser.slotFlags` makes a slot without a protection keyword `public` ("public is
//!   implicit"), which changes the synthetic `_iInit` / `_sInit` methods `WriteKit` wrote
//!   without one, and `IrFlat.postResolve` replaces the length of `sys::Sys.logLevels` by a
//!   literal.  `WriteKit` itself only ever writes types assembled from source (`TypeAsm`),
//!   never read ones, so there is no other path to follow; the file records the differing
//!   lines and the port must produce exactly those.

use sedonac::ast::ExprKind;
use sedonac::compiler_exception::CompilerError;
use sedonac::ir::{IrKit, IrKitId, IrReader, IrSlotId, IrSlotKind, IrTypeId, IrWriter};
use sedonac::namespace::{KitRef, Namespace};
use sedonac::scode::scode as SCode;
use sedonac::{Compiler, CompilerStep, Location};
use sedona::util::zip::ZipFile;
use sedona::value::Bool;
use sedona::{Facets, Value};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/ir")
}

fn golden_kits() -> Vec<(String, PathBuf)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdata/golden/kits");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().map_or(false, |x| x == "kit"))
        .collect();
    files.sort();
    files
        .into_iter()
        .map(|p| {
            let fname = p.file_name().unwrap().to_str().unwrap().to_string();
            (fname[..fname.find('-').unwrap()].to_string(), p)
        })
        .collect()
}

fn read_data(name: &str) -> String {
    let path = data_dir().join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {}", path.display(), e))
}

/// Compare line by line so a failure names the first differing line.
fn assert_text(name: &str, expected: &str, actual: &str) {
    if expected == actual {
        return;
    }
    let (e, a): (Vec<&str>, Vec<&str>) = (expected.lines().collect(), actual.lines().collect());
    for i in 0..e.len().max(a.len()) {
        let (x, y) = (e.get(i).copied(), a.get(i).copied());
        if x != y {
            panic!("{}: first difference at line {}:\n  java: {:?}\n  rust: {:?}", name, i + 1, x, y);
        }
    }
    panic!("{}: differs (line endings?)", name);
}

////////////////////////////////////////////////////////////////
// Dump (same format as GenIr.dumpType)
////////////////////////////////////////////////////////////////

fn opt<T: std::fmt::Display>(v: Option<T>) -> String {
    match v {
        Some(v) => v.to_string(),
        None => "null".to_string(),
    }
}

fn dump_type(s: &mut String, ns: &Namespace, t: IrTypeId) {
    let ty = ns.ir.type_(t);
    writeln!(s, "type {} name={} flags={} id={} base={}", ty.qname, ty.name, ty.flags, ty.id, opt(ty.base.map(|b| ns.t(b)))).unwrap();
    dump_facets(s, "  ", &ty.facets);
    let slots = ty.slots.as_ref().unwrap();
    writeln!(s, "  slots={} byName={}", slots.len(), ty.slots_by_name.as_ref().unwrap().len()).unwrap();
    for (i, slot) in ty.declared.iter().enumerate() {
        if slots[i] != sedonac::SlotRef::Ir(*slot) {
            writeln!(s, "  !slots[{}] differs", i).unwrap();
        }
        dump_slot(s, ns, *slot);
    }
}

fn dump_slot(s: &mut String, ns: &Namespace, id: IrSlotId) {
    let slot = ns.ir.slot(id);
    let kind = if slot.is_method() { "method " } else { "field " };
    writeln!(s, "  {}{} name={} flags={} rtFlags={} id={}", kind, slot.qname, slot.name, slot.flags, slot.rt_flags, slot.id).unwrap();
    dump_facets(s, "    ", &slot.facets);
    match &slot.kind {
        IrSlotKind::Field(f) => {
            writeln!(s, "    type={} arrayInit={} ctorLengthParam={}", ns.t(f.ty), f.array_init, f.ctor_length_param).unwrap();
            writeln!(s, "    define={}", expr(ns, f.define)).unwrap();
            writeln!(s, "    ctorLengthArg={}", expr(ns, f.ctor_length_arg)).unwrap();
        }
        IrSlotKind::Method(m) => {
            let params: Vec<String> = m.params.iter().map(|p| ns.t(*p).to_string()).collect();
            writeln!(s, "    ret={} params=({}) nativeId={} maxLocals={}", ns.t(m.ret), params.join(","), opt(m.native_id.as_ref()), m.max_locals).unwrap();
            match &m.code {
                None => writeln!(s, "    code=null").unwrap(),
                Some(code) => {
                    writeln!(s, "    code={}", code.len()).unwrap();
                    for op in code {
                        writeln!(s, "      {} {} {} [{}]", op.index, op.opcode, SCode::name(op.opcode), opt(op.arg.as_ref())).unwrap();
                    }
                }
            }
        }
    }
}

fn value_class(v: &Value) -> &'static str {
    match v {
        Value::Bool(_) => "sedona.Bool",
        Value::Byte(_) => "sedona.Byte",
        Value::Short(_) => "sedona.Short",
        Value::Int(_) => "sedona.Int",
        Value::Long(_) => "sedona.Long",
        Value::Float(_) => "sedona.Float",
        Value::Double(_) => "sedona.Double",
        Value::Buf(_) => "sedona.Buf",
        Value::Str(_) => "sedona.Str",
    }
}

fn dump_facets(s: &mut String, indent: &str, facets: &Facets) {
    for key in facets.keys() {
        let v = facets.get(&key).unwrap();
        let code = match v.to_code() {
            Ok(c) => c,
            Err(e) => format!("!{}", e.to_java_string()),
        };
        let class = if matches!(v, Value::Bool(Bool::True)) { "TRUE" } else { value_class(v) };
        writeln!(s, "{}@{} {} {}", indent, key, class, code).unwrap();
    }
}

fn expr(ns: &Namespace, e: Option<sedonac::ast::ExprId>) -> String {
    let e = match e {
        None => return "null".to_string(),
        Some(e) => e,
    };
    let x = ns.ast.expr(e);
    match &x.kind {
        ExprKind::Literal { .. } => {
            let code = match ns.expr_to_code_string(e) {
                Ok(c) => c,
                Err(err) => format!("!{}", err.to_java_string()),
            };
            format!("Literal id={} type={} code={} loc={}", x.id, opt(x.ty.map(|t| ns.t(t))), code, x.loc)
        }
        ExprKind::Name(n) => format!("Name {} target={} loc={}", n.name, opt(n.target.map(|_| "?")), x.loc),
        other => other.class_name().to_string(),
    }
}

////////////////////////////////////////////////////////////////
// Reading the golden kits
////////////////////////////////////////////////////////////////

struct Entry {
    kit: String,
    name: String,
    data: Vec<u8>,
    ty: IrTypeId,
}

/// Read every golden kit into one compiler the way `GenIr` does (zip order, mount each
/// kit), returning the per-kit dumps and the entries.
fn read_golden(c: &mut Compiler) -> (Vec<(String, String)>, Vec<Entry>, Vec<IrKitId>) {
    let mut dumps = Vec::new();
    let mut entries = Vec::new();
    let mut kits = Vec::new();
    for (kit_name, path) in golden_kits() {
        let kit = c.ns.ir.add_kit(IrKit::new(Some(Location::from_file(Some(&path))), kit_name.clone()));
        let zip = ZipFile::open(&path).unwrap();
        let fname = path.file_name().unwrap().to_str().unwrap().to_string();
        let mut dump = String::new();
        let mut map = std::collections::HashMap::new();
        for entry in zip.entries() {
            let name = entry.name.to_string();
            if !name.ends_with(".ir") {
                continue;
            }
            let data = zip.read(entry).unwrap();
            let loc = Location::from_string(&format!("{}|{}", fname, name));
            let t = IrReader::new(c, &loc, &mut &data[..])
                .and_then(|mut r| r.read_type(kit))
                .unwrap_or_else(|e| panic!("{} {}: {}", kit_name, name, e));
            c.ns.ir.kit_mut(kit).types.push(t);
            map.insert(c.ns.ir.type_(t).name.clone(), t);
            writeln!(dump, "entry {}", name).unwrap();
            dump_type(&mut dump, &c.ns, t);
            entries.push(Entry { kit: kit_name.clone(), name, data, ty: t });
        }
        c.ns.ir.kit_mut(kit).types_by_name = Some(map);
        c.ns.mount(KitRef::Ir(kit)).unwrap();
        kits.push(kit);
        dumps.push((kit_name, dump));
    }
    (dumps, entries, kits)
}

#[test]
fn read_golden_kits_matches_java_model() {
    let mut c = Compiler::new();
    let (dumps, _, _) = read_golden(&mut c);
    assert!(!dumps.is_empty());
    for (kit, dump) in dumps {
        assert_text(&format!("{}.dump", kit), &read_data(&format!("{}.dump", kit)), &dump);
    }
}

/// The lines that differ, as `GenIr.lineDiff` writes them.
fn line_diff(s: &mut String, golden: &str, written: &str) {
    let a: Vec<&str> = golden.split('\n').collect();
    let b: Vec<&str> = written.split('\n').collect();
    if a.len() != b.len() {
        writeln!(s, "  lines golden={} written={}", a.len(), b.len()).unwrap();
        return;
    }
    for i in 0..a.len() {
        if a[i] != b[i] {
            writeln!(s, "  {} - {}", i + 1, a[i]).unwrap();
            writeln!(s, "  {} + {}", i + 1, b[i]).unwrap();
        }
    }
}

/// Gate (1): `IrReader` -> `OrderIrTypes` -> `ResolveIR` -> `IrWriter` reproduces every
/// `.ir` entry of every golden kit, except for the differences the original makes too
/// (see the module doc), which must be exactly the same.
#[test]
fn roundtrip_golden_kits() {
    let mut c = Compiler::new();
    let (_, entries, kits) = read_golden(&mut c);
    c.kits = kits;
    sedonac::steps::order_ir_types::OrderIrTypes::new(&mut c).run().unwrap();
    sedonac::steps::resolve_ir::ResolveIR::new(&mut c).run().unwrap();

    let mut rt = String::new();
    let mut ok = 0;
    for e in &entries {
        let mut w = IrWriter::new(&c.ns);
        w.write_type(e.ty);
        let same = w.out.as_bytes() == &e.data[..];
        writeln!(rt, "{} {} {}", e.kit, e.name, if same { "OK" } else { "DIFF" }).unwrap();
        if same {
            ok += 1;
        } else {
            line_diff(&mut rt, std::str::from_utf8(&e.data).unwrap(), &w.out);
        }
    }
    assert_eq!(entries.len(), 335);
    assert_text("roundtrip.txt", &read_data("roundtrip.txt"), &rt);
    assert_eq!(ok, 6);
}

/// `IrReader` on malformed input: the thrown exception and the recorded errors.
#[test]
fn errors_match_java() {
    let mut files: Vec<PathBuf> = std::fs::read_dir(data_dir().join("errors"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().map_or(false, |x| x == "ir"))
        .collect();
    files.sort();
    let mut s = String::new();
    for f in files {
        let fname = f.file_name().unwrap().to_str().unwrap().to_string();
        writeln!(s, "== {}", fname).unwrap();
        let mut c = Compiler::new();
        let kit = c.ns.ir.add_kit(IrKit::new(None, "foo"));
        let data = std::fs::read(&f).unwrap();
        let loc = Location::from_string(&fname);
        let res = IrReader::new(&mut c, &loc, &mut &data[..]).and_then(|mut r| r.read_type(kit));
        match res {
            Ok(t) => dump_type(&mut s, &c.ns, t),
            Err(CompilerError::Compiler(e)) => writeln!(s, "thrown: {}", e.to_log_string()).unwrap(),
            Err(CompilerError::Java(e)) => writeln!(s, "exception: {}: {}", e.class, opt(e.msg.as_ref())).unwrap(),
        }
        for e in c.errors() {
            writeln!(s, "error: {}", e.to_log_string()).unwrap();
        }
    }
    assert_text("errors.txt", &read_data("errors.txt"), &s);
}

/// A small hand-written type survives read -> write unchanged once its slots carry
/// protection keywords and its types are primitives (no resolution needed).
#[test]
fn write_simple_type() {
    let src = "@niceName=\"X\"\nfinal class Foo extends sys::Obj\n{\n\n  public static int x\n\n  public define float f = 1.5F\n\n  public int m(int,bool)\n  {\n    .maxLocals = 1\n    0:   LoadI0\n    10:  ReturnPop\n  }\n\n  public static native void n() = 3::4\n\n}\n";
    let mut c = Compiler::new();
    let kit = c.ns.ir.add_kit(IrKit::new(None, "foo"));
    let sys = c.ns.ir.add_kit(IrKit::new(None, "sys"));
    let obj = c.ns.new_ir_type(sys, 0, "Obj", Facets::new());
    c.ns.ir.kit_mut(sys).types.push(obj);
    let t = IrReader::new(&mut c, &Location::from_string("x.ir"), &mut src.as_bytes()).unwrap().read_type(kit).unwrap();
    // resolve the base by hand (everything else is primitive)
    c.ns.ir.type_mut(t).base = Some(sedonac::TypeRef::Ir(obj));
    let mut w = IrWriter::new(&c.ns);
    w.write_type(t);
    assert_eq!(w.out, src);
}

/// The writer's uncaught Java exceptions carry Java 21's messages (checked against
/// sedonac.jar: helpful NPE texts with `<parameter1>`, CCE text with the module suffix).
#[test]
fn write_exception_messages() {
    fn panic_of(src: &str, slot: &str) -> String {
        let mut c = Compiler::new();
        let kit = c.ns.ir.add_kit(IrKit::new(None, "foo"));
        let sys = c.ns.ir.add_kit(IrKit::new(None, "sys"));
        let obj = c.ns.new_ir_type(sys, 0, "Obj", Facets::new());
        c.ns.ir.kit_mut(sys).types.push(obj);
        let t = IrReader::new(&mut c, &Location::from_string("x.ir"), &mut src.as_bytes()).unwrap().read_type(kit).unwrap();
        c.ns.ir.type_mut(t).base = Some(sedonac::TypeRef::Ir(obj));
        let id = match c.ns.ir.type_(t).slots_by_name.as_ref().unwrap()[slot] {
            sedonac::namespace::SlotRef::Ir(id) => id,
            _ => unreachable!(),
        };
        if c.ns.ir.slot(id).is_method() {
            // the reader refuses a native method without an id; drop it afterwards
            c.ns.ir.method_mut(id).native_id = None;
        }
        let ns = &c.ns;
        let err = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut w = IrWriter::new(ns);
            w.write_slot(id);
        }))
        .unwrap_err();
        err.downcast_ref::<String>().cloned().unwrap_or_else(|| err.downcast_ref::<&str>().unwrap().to_string())
    }
    assert_eq!(
        panic_of("class Foo extends sys::Obj\n{\n  define int a\n}\n", "a"),
        "java.lang.NullPointerException: Cannot invoke \"sedonac.ast.Expr$Literal.toCodeString()\" because \"<parameter1>.define\" is null"
    );
    assert_eq!(
        panic_of("class Foo extends sys::Obj\n{\n  native void n() = 3::4\n}\n", "n"),
        "java.lang.NullPointerException: Cannot invoke \"sedonac.namespace.NativeId.toString()\" because \"<parameter1>.nativeId\" is null"
    );
    assert_eq!(
        panic_of("class Foo extends sys::Obj\n{\n  int a\n  {\n    .ctorLengthArg = foo::Foo.nope\n  }\n}\n", "a"),
        "java.lang.ClassCastException: class sedonac.ast.Expr$Name cannot be cast to class sedonac.ast.Expr$Field (sedonac.ast.Expr$Name and sedonac.ast.Expr$Field are in unnamed module of loader 'app')"
    );
}
