//! Differential tests of the sedona core (package `sedona`, `sedona.manifest`, `sedona.kit`,
//! `sedona.platform`) against the original Java implementation.
//!
//! The expected data (`tests/data/core_*`) was produced by `tests/java/GenCore.java` running
//! the original classes from `reference/sedona/lib/sedona.jar` on Java 21:
//!
//! ```sh
//! javac -nowarn -cp reference/sedona/lib/sedona.jar -d /tmp/gen crates/sedona/tests/java/GenCore.java
//! rm -rf /tmp/sedona-fixture-home
//! java -Duser.timezone=UTC -Duser.language=en -Duser.country=US -Dsedona.home=/tmp/sedona-fixture-home \
//!      -cp reference/sedona/lib/sedona.jar:/tmp/gen GenCore . crates/sedona/tests/data
//! ```
//!
//! The generator builds a Sedona home to work in (the golden kits plus some made up kit
//! files and a platform database); the tests here build the same fixture in a temporary
//! directory.  The generator ran in the UTC time zone (`Abstime.encode` prints in the
//! default zone), so these tests set `TZ=UTC` before anything looks at the time zone.

use sedona::buf::Buf;
use sedona::component::{self, Component, ComponentBase};
use sedona::kit::{KitDb, KitFile};
use sedona::manifest::{manifest_zip_util, KitChecksum, KitManifest, ManifestDb, SlotManifest, TypeManifest};
use sedona::platform::{ParFile, PlatformDb, PlatformManifest};
use sedona::schema::{predefined_id, predefined_name};
use sedona::util::crc32::crc32;
use sedona::util::zip::ZipFile;
use sedona::util::{java, text_util, Exception, Version};
use sedona::xml::{XElem, XException, XParser, XWriter};
use sedona::{Bool, Depend, Facets, KitPart, Link, Schema, SchemaError, Slot, Type, Value};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Once;

const NULL: &str = "~null~";

fn init() {
    static INIT: Once = Once::new();
    INIT.call_once(|| std::env::set_var("TZ", "UTC"));
}

fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data")
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read_data(name: &str) -> String {
    let path = data_dir().join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {}", path.display(), e))
}

/// The escaping `GenCore.esc` applies, one UTF-16 code unit at a time.
fn esc(s: &str) -> String {
    let mut b = String::with_capacity(s.len());
    for u in s.encode_utf16() {
        match u {
            0x5c => b.push_str("\\\\"),
            0x0a => b.push_str("\\n"),
            0x09 => b.push_str("\\t"),
            0x0d => b.push_str("\\r"),
            0x20..=0x7e => b.push(u as u8 as char),
            _ => write!(b, "\\u{:04x}", u).unwrap(),
        }
    }
    b
}

fn esc_opt(s: Option<&str>) -> String {
    s.map_or(NULL.to_string(), esc)
}

fn unesc(s: &str) -> String {
    let mut units: Vec<u16> = Vec::with_capacity(s.len());
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\' {
            match b[i + 1] {
                b'\\' => units.push(0x5c),
                b'n' => units.push(0x0a),
                b't' => units.push(0x09),
                b'r' => units.push(0x0d),
                b'u' => {
                    units.push(u16::from_str_radix(&s[i + 2..i + 6], 16).unwrap());
                    i += 4;
                }
                other => panic!("bad escape \\{}", other as char),
            }
            i += 2;
        } else {
            units.push(b[i] as u16);
            i += 1;
        }
    }
    String::from_utf16(&units).unwrap()
}

fn hex(b: &[u8]) -> String {
    let mut s = String::with_capacity(b.len() * 2);
    for x in b {
        write!(s, "{:02x}", x).unwrap();
    }
    s
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).unwrap()).collect()
}

/// `GenCore.res` for a Rust result: `=` + escaped value or `!` + escaped `Throwable.toString()`.
fn res<E: Into<Exception>>(r: Result<String, E>) -> String {
    match r {
        Ok(s) => format!("={}", esc(&s)),
        Err(e) => format!("!{}", esc(&e.into().to_java_string())),
    }
}

type R = Result<String, Exception>;

fn xres(r: Result<String, XException>) -> String {
    match r {
        Ok(s) => format!("={}", esc(&s)),
        Err(e) => format!("!{}", esc(&e.to_java_string())),
    }
}

/// Compare a Java result with the port's.  The JVM's "helpful" NullPointerException
/// messages (which name bytecode locals) and its index-out-of-bounds messages are not
/// reproduced, only the kind of exception.
fn same(expected: &str, actual: &str) -> bool {
    if expected == actual {
        return true;
    }
    if !(expected.starts_with('!') && actual.starts_with('!')) {
        return false;
    }
    ["java.lang.NullPointerException", "IndexOutOfBounds"].iter().any(|c| expected.contains(c) && actual.contains(c))
}

/// Collects mismatches so that one run reports many of them.
struct Report {
    name: &'static str,
    checked: usize,
    failures: Vec<String>,
}

impl Report {
    fn new(name: &'static str) -> Report {
        Report { name, checked: 0, failures: Vec::new() }
    }

    fn check(&mut self, what: &str, expected: &str, actual: &str) {
        self.checked += 1;
        if !same(expected, actual) {
            self.failures.push(format!("{}\n   java: {}\n   rust: {}", what, expected, actual));
        }
    }

    fn finish(self, at_least: usize) {
        if !self.failures.is_empty() {
            let shown: Vec<&String> = self.failures.iter().take(25).collect();
            panic!(
                "{}: {} of {} checks differ from Java:\n{}",
                self.name,
                self.failures.len(),
                self.checked,
                shown.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("\n")
            );
        }
        assert!(self.checked >= at_least, "{}: only {} checks ran, expected at least {}", self.name, self.checked, at_least);
    }
}

fn parse_xml(name: &str, xml: &str) -> Result<XElem, XException> {
    XParser::from_bytes(name, xml.as_bytes().to_vec()).parse()
}

fn jbool(b: bool) -> &'static str {
    if b {
        "true"
    } else {
        "false"
    }
}

/// Java's `"" + obj` for something that may be null.
fn jstr<T: std::fmt::Display>(v: Option<T>) -> String {
    v.map_or("null".to_string(), |v| v.to_string())
}

////////////////////////////////////////////////////////////////
// Values
////////////////////////////////////////////////////////////////

/// `GenCore.make`: build a value from its spec.
fn make(type_id: i32, spec: &str) -> Value {
    match type_id {
        1 => match spec {
            "n" => Value::NULL_BOOL,
            "t" => Value::bool(true),
            _ => Value::bool(false),
        },
        2 => Value::byte(spec.parse().unwrap()).unwrap(),
        3 => Value::short(spec.parse().unwrap()).unwrap(),
        4 => Value::int(spec.parse().unwrap()),
        5 => Value::long(spec.parse().unwrap()),
        6 => Value::float(f32::from_bits(u32::from_str_radix(spec, 16).unwrap())),
        7 => Value::double(f64::from_bits(u64::from_str_radix(spec, 16).unwrap())),
        8 => Value::Buf(Buf::from_bytes(unhex(spec))),
        101 => Value::str(unesc(spec)),
        _ => panic!("type {}", type_id),
    }
}

fn bin(v: &Value) -> String {
    let mut b = Buf::new();
    v.encode_binary(&mut b);
    hex(b.as_slice())
}

fn str_val(v: &Value) -> String {
    match v {
        Value::Str(s) => s.clone(),
        _ => String::new(),
    }
}

#[test]
fn values_match_java() {
    init();
    let mut rep = Report::new("values");
    for line in read_data("core_values.txt").lines() {
        let f: Vec<&str> = line.split('\t').collect();
        match f[0] {
            "V" => {
                let type_id: i32 = f[1].parse().unwrap();
                let v = make(type_id, f[2]);
                let what = format!("V {} {}", f[1], f[2]);
                rep.check(&format!("{} typeId", what), f[3], &v.type_id().to_string());
                rep.check(&format!("{} encodeString", what), f[4], &res(v.encode_string()));
                rep.check(&format!("{} encodeBinary", what), f[5], &bin(&v));
                rep.check(&format!("{} toCode", what), f[6], &res(v.to_code()));
                rep.check(&format!("{} hashCode", what), f[7], &v.hash_code().to_string());
                rep.check(&format!("{} isNull", what), f[8], jbool(v.is_null()));
                // toString() throws where encodeString() does; Display cannot
                if f[9].starts_with('=') {
                    rep.check(&format!("{} toString", what), f[9], &format!("={}", esc(&v.to_string())));
                }
                let round = (|| -> R {
                    let x = v.decode_string(&v.encode_string()?)?;
                    Ok(format!("{}:{}", x == v, bin(&x)))
                })();
                rep.check(&format!("{} decodeString(encodeString)", what), f[10], &res(round));
                let round = (|| -> R {
                    let mut b = Buf::new();
                    v.encode_binary(&mut b);
                    b.seek(0);
                    let x = v.decode_binary(&mut b)?;
                    Ok(format!("{}:{}:{}", x == v, bin(&x), b.pos))
                })();
                rep.check(&format!("{} decodeBinary(encodeBinary)", what), f[11], &res(round));
                // the Java encodings decode to the same value
                if let Some(encoded) = f[4].strip_prefix('=') {
                    let x = v.decode_string(&unesc(encoded));
                    rep.check(&format!("{} decodeString(java)", what), "true", jbool(x.as_ref() == Ok(&v)));
                }
                // (a Str keeps only the low byte of each char, so compare encodings)
                let mut b = Buf::from_bytes(unhex(f[5]));
                let x = v.decode_binary(&mut b).map(|x| bin(&x));
                rep.check(&format!("{} decodeBinary(java)", what), &format!("={}", f[5]), &res(x));
            }
            "Q" => {
                let a = make(f[1].parse().unwrap(), f[2]);
                let b = make(f[3].parse().unwrap(), f[4]);
                rep.check(line, f[5], jbool(a == b));
            }
            "D" => {
                let type_id: i32 = f[1].parse().unwrap();
                let r = Value::decode_string_as(type_id, &unesc(f[2])).map(|x| format!("{}:{}:{}", x.type_id(), bin(&x), str_val(&x)));
                rep.check(&format!("D {} {}", f[1], f[2]), f[3], &res(r));
            }
            "B" => {
                let type_id: i32 = f[1].parse().unwrap();
                let mut b = Buf::from_bytes(unhex(f[2]));
                let r = Value::decode_binary_as(type_id, &mut b).map(|x| format!("{}:{}:{}:{}", x.type_id(), bin(&x), b.pos, str_val(&x)));
                rep.check(&format!("B {} {}", f[1], f[2]), f[3], &res(r));
            }
            "T" => {
                let r = Value::default_for_type(f[1].parse().unwrap()).map(|x| format!("{}:{}", x.type_id(), bin(&x)));
                rep.check(line, f[2], &res(r));
            }
            "R" => {
                let x: i32 = f[2].parse().unwrap();
                let r = if f[1] == "2" { Value::byte(x) } else { Value::short(x) };
                rep.check(line, f[3], &res(r.map(|v| bin(&v))));
            }
            other => panic!("unknown record {}", other),
        }
    }
    rep.finish(30_000);
}

////////////////////////////////////////////////////////////////
// Depend / KitPart / KitFile
////////////////////////////////////////////////////////////////

fn describe(d: &Depend) -> String {
    let mut s = format!("{}|{}|{}|{}", d, d.name(), d.size(), d.hash_code());
    for i in 0..d.size() {
        write!(
            s,
            "|{},{},{},{},{},{}",
            jstr(d.version(i)),
            d.is_plus(i),
            d.is_exact(i),
            d.is_range(i),
            jstr(d.end_version(i)),
            d.checksum(i)
        )
        .unwrap();
    }
    s
}

#[test]
fn depend_matches_java() {
    init();
    let data = read_data("core_depend.txt");
    let field_list = |tag: &str| -> Vec<String> {
        let line = data.lines().find(|l| l.starts_with(tag)).unwrap();
        line.split('\t').skip(1).map(|s| s.to_string()).collect()
    };
    let vers: Vec<Version> = field_list("VERS").iter().map(|v| Version::parse(v).unwrap()).collect();
    let sums: Vec<i32> = field_list("SUMS").iter().map(|v| v.parse().unwrap()).collect();

    let mut rep = Report::new("depend");
    for line in data.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        match f[0] {
            "P" => rep.check(line, f[2], &res(Depend::parse(&unesc(f[1])).map(|d| describe(&d)))),
            "E" => {
                let d = Depend::parse(&unesc(f[1])).unwrap();
                rep.check(&format!("{} reparse", line), f[2], &res(Depend::parse(&d.to_string()).map(|x| jbool(d == x).to_string())));
                rep.check(&format!("{} equals", line), f[3], jbool(d == Depend::parse("foo 1.2").unwrap()));
            }
            "M" => {
                let d = Depend::parse(&unesc(f[1])).unwrap();
                let mut s = String::new();
                for v in std::iter::once(None).chain(vers.iter().map(Some)) {
                    for &c in &sums {
                        s.push(if d.match_(v, c) { 'T' } else { 'F' });
                    }
                }
                s.push(':');
                for v in &vers {
                    s.push(if d.match_version(v) { 'T' } else { 'F' });
                }
                s.push(':');
                for &c in &sums {
                    s.push(if d.match_checksum(c) { 'T' } else { 'F' });
                }
                rep.check(&format!("M {}", f[1]), f[2], &s);
            }
            "C" => {
                let c: i32 = f[1].parse().unwrap();
                let d = Depend::make_checksum("kit", c);
                let v = Version::parse("1.0").unwrap();
                rep.check(line, f[2], &describe(&d));
                rep.check(line, f[3], jbool(d.match_checksum(c)));
                rep.check(line, f[4], jbool(d.match_(Some(&v), c)));
                rep.check(line, f[5], jbool(d.match_version(&v)));
                rep.check(line, f[6], jbool(d.match_checksum(0x77)));
            }
            "X" => {
                let x = unesc(f[1]);
                rep.check(line, f[2], &xres(parse_xml("t.xml", &x).and_then(|e| e.get_depend("on")).map(|d| d.to_string())));
                rep.check(line, f[3], &xres(parse_xml("t.xml", &x).and_then(|e| Depend::decode_xml(&e)).map(|d| d.to_string())));
            }
            "K" => {
                let r = KitPart::parse(&unesc(f[1])).map(|p| format!("{}|{}|{}|{}|{}|{}", p.name, p.checksum, p.key, p, p.hash_code(), jstr(p.version.as_ref())));
                rep.check(line, f[2], &res(r));
            }
            "N" => {
                let c: i32 = f[1].parse().unwrap();
                let p = KitPart::with_version("kit", c, Some(Version::parse("1.2.3").unwrap()));
                rep.check(line, f[2], &p.key);
                rep.check(line, f[3], &p.hash_code().to_string());
                rep.check(line, f[4], &jstr(p.version.as_ref()));
                rep.check(line, f[5], jbool(p == KitPart::new("kit", c)));
                rep.check(line, f[6], jbool(p == KitPart::new("kit2", c)));
            }
            "F" => {
                let name = unesc(f[1]);
                let r = KitFile::new(Path::new(&name)).map(|k| {
                    format!("{}|{}|{}|{}|{}|{}", k.name, k.checksum, k.version, k, k.hash_code(), KitFile::is_kit_file(Path::new(&name)))
                });
                rep.check(line, f[2], &res(r));
            }
            "VERS" | "SUMS" => {}
            other => panic!("unknown record {}", other),
        }
    }
    rep.finish(300);
}

////////////////////////////////////////////////////////////////
// Facets
////////////////////////////////////////////////////////////////

fn facets_xml(f: &Facets) -> R {
    let mut bytes = Vec::new();
    {
        let mut w = XWriter::new(&mut bytes);
        f.encode_xml(&mut w, 2)?;
        w.close()?;
    }
    Ok(String::from_utf8(bytes).unwrap())
}

fn opt_res<T: ToString>(r: Result<Option<T>, Exception>) -> String {
    match r {
        Ok(Some(v)) => format!("={}", esc(&v.to_string())),
        Ok(None) => format!("={}", NULL),
        Err(e) => format!("!{}", esc(&e.to_java_string())),
    }
}

#[test]
fn facets_match_java() {
    init();
    let mut rep = Report::new("facets");
    let data = read_data("core_facets.txt");
    let mut current: Option<Facets> = None;
    for line in data.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        match f[0] {
            "F" => {
                let mut facets = Facets::new();
                for op in &f[2..] {
                    let p: Vec<&str> = op.splitn(4, ':').collect();
                    if p[0] == "r" {
                        facets.remove(p[1]).unwrap();
                    } else {
                        let v = Value::decode_string_as(predefined_id(p[1]).unwrap(), &unesc(p[3])).unwrap();
                        facets.set(p[2], v).unwrap();
                    }
                }
                current = Some(facets);
            }
            "=" => {
                let facets = current.take().unwrap();
                rep.check(&format!("{} size", line), f[1], &facets.size().to_string());
                rep.check(&format!("{} isEmpty", line), f[2], jbool(facets.is_empty()));
                rep.check(&format!("{} keys", line), f[3], &facets.keys().join(","));
                rep.check(&format!("{} toString", line), f[4], &esc(&facets.to_string()));
                rep.check(&format!("{} xml", line), f[5], &esc(&facets_xml(&facets).unwrap()));
            }
            "G" | "S" | "O" => {
                let mut facets = Facets::new();
                facets.sets("s", "str").unwrap().setb("b", true).unwrap().seti("i", 42).unwrap().setf("f", 1.5).unwrap();
                facets.set("l", Value::long(7)).unwrap().set("n", Value::NULL_BOOL).unwrap().set("ctl", Value::str("a\u{1}b")).unwrap();
                match f[0] {
                    "G" => {
                        let n = f[1];
                        rep.check(line, f[2], &opt_res(facets.gets(n)));
                        rep.check(line, f[3], &res(facets.gets_or(n, "def").map(|s| s.to_string())));
                        rep.check(line, f[4], &res(facets.getb(n).map(|v| v.to_string())));
                        rep.check(line, f[5], &res(facets.getb_or(n, true).map(|v| v.to_string())));
                        rep.check(line, f[6], &res(facets.geti(n).map(|v| v.to_string())));
                        rep.check(line, f[7], &res(facets.geti_or(n, -1).map(|v| v.to_string())));
                        rep.check(line, f[8], &res(facets.getf(n).map(java::float_to_string)));
                        rep.check(line, f[9], &res(facets.getf_or(n, 9.5).map(java::float_to_string)));
                        rep.check(line, f[10], &format!("={}", esc(&jstr(facets.get(n)))));
                    }
                    "S" => {
                        // toString() throws for the control character; Display prints it raw
                        assert!(f[1].starts_with('!'));
                        assert!(facets.to_string().contains("ctl=\"a\u{1}b\""));
                        rep.check(line, f[2], &res(facets_xml(&facets)));
                    }
                    _ => {
                        rep.check(line, f[1], jbool(facets.is_ro()));
                        let mut facets = facets.ro();
                        rep.check(line, f[2], jbool(facets.is_ro()));
                        rep.check(line, f[3], &res(facets.seti("i", 1).map(|_| "ok".to_string())));
                        rep.check(line, f[4], &res(facets.remove("i").map(|_| "ok".to_string())));
                        let mut empty = Facets::empty();
                        rep.check(line, f[5], &res(empty.setb("x", true).map(|_| "ok".to_string())));
                        rep.check(line, f[6], jbool(empty.is_ro()));
                        rep.check(line, f[7], &empty.size().to_string());
                        rep.check(line, f[8], &esc(&empty.to_string()));
                        rep.check(line, f[9], &esc(&facets_xml(&empty).unwrap()));
                    }
                }
            }
            "X" => {
                let r = (|| -> Result<String, XException> {
                    let d = if f[1] == NULL { Facets::decode_xml(None)? } else { Facets::decode_xml(Some(&parse_xml("t.xml", &unesc(f[1]))?))? };
                    Ok(format!("{}|{}|{}|{}", d.is_ro(), d.keys().join(","), d, facets_xml(&d)?))
                })();
                rep.check(line, f[2], &xres(r));
            }
            other => panic!("unknown record {}", other),
        }
    }
    rep.finish(2000);
}

////////////////////////////////////////////////////////////////
// Manifests
////////////////////////////////////////////////////////////////

fn val_res(v: &Value) -> String {
    res(v.encode_string())
}

fn facet_lines(f: &Facets) -> String {
    let mut s = String::new();
    for (name, v) in f.iter() {
        writeln!(s, "FACET\t{}\t{}\t{}", predefined_name(v.type_id()).unwrap(), esc(name), val_res(v)).unwrap();
    }
    s
}

/// `GenCore.listing`: a canonical listing of everything in a kit manifest.
fn listing(km: &KitManifest) -> Result<String, Exception> {
    let mut s = String::new();
    writeln!(
        s,
        "KIT\t{}\t{:x}\t{:x}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
        km.name,
        km.checksum,
        KitChecksum::new().compute(km)?,
        jstr(km.version.as_ref()),
        esc_opt(km.vendor.as_deref()),
        esc_opt(km.description.as_deref()),
        km.has_natives,
        km.doc,
        esc_opt(km.build_host.as_deref()),
        km.build_time.as_ref().map_or(NULL.to_string(), |t| t.encode()),
        km.part()
    )
    .unwrap();
    for d in &km.depends {
        writeln!(s, "DEP\t{}", d).unwrap();
    }
    for t in &km.types {
        writeln!(
            s,
            "TYPE\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            t.id,
            t.name,
            t.qname,
            esc_opt(t.base.as_deref()),
            t.sizeof,
            t.flags,
            TypeManifest::flags_to_string(t.flags),
            t.is_primitive(),
            t.facets.is_ro(),
            esc(&t.facets.to_string())
        )
        .unwrap();
        s.push_str(&facet_lines(&t.facets));
        for m in &t.slots {
            writeln!(
                s,
                "SLOT\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                m.declared_id,
                m.name,
                m.qname,
                m.type_name,
                m.flags,
                SlotManifest::flags_to_string(m.flags),
                m.def.as_ref().map_or(NULL.to_string(), |d| format!("{}:{}", d.type_id(), val_res(d))),
                esc(&m.facets.to_string())
            )
            .unwrap();
            s.push_str(&facet_lines(&m.facets));
        }
    }
    Ok(s)
}

fn encode(km: &KitManifest) -> Result<String, Exception> {
    Ok(String::from_utf8(km.encode_xml_bytes()?).unwrap())
}

fn golden_xml(rel: &str) -> (Vec<u8>, String) {
    let root = repo_root().join("testdata/golden");
    if let Some(kit) = rel.strip_prefix("kits/") {
        let zip = ZipFile::open(&root.join("kits").join(kit)).unwrap();
        (zip.read_entry("manifest.xml").unwrap().unwrap(), kit.to_string())
    } else {
        let path = root.join(rel);
        (std::fs::read(&path).unwrap(), path.file_name().unwrap().to_string_lossy().into_owned())
    }
}

#[test]
fn manifests_match_java() {
    init();
    let mut rep = Report::new("manifests");
    let data = read_data("core_manifests.txt");
    let lines: Vec<&str> = data.lines().collect();
    let mut files = 0;
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        let f: Vec<&str> = line.split('\t').collect();
        i += 1;
        match f[0] {
            "FILE" => {
                // FILE rel crc(input) crc(re-encoding) len SAME|DIFF, then the listing up to AGAIN
                files += 1;
                let (xml, loc_name) = golden_xml(f[1]);
                rep.check(&format!("{} input crc", f[1]), f[2], &format!("{:x}", crc32(&xml)));
                let km = KitManifest::from_xml(&XParser::from_bytes(&loc_name, xml.clone()).parse().unwrap()).unwrap();

                let mut expected = String::new();
                while !lines[i].starts_with("AGAIN\t") {
                    expected.push_str(lines[i]);
                    expected.push('\n');
                    i += 1;
                }
                let actual = listing(&km).unwrap();
                if expected != actual {
                    // report the first differing line
                    let (e, a): (Vec<&str>, Vec<&str>) = (expected.lines().collect(), actual.lines().collect());
                    let at = (0..e.len().max(a.len())).find(|&n| e.get(n) != a.get(n)).unwrap();
                    rep.check(&format!("{} listing line {}", f[1], at), e.get(at).unwrap_or(&"<end>"), a.get(at).unwrap_or(&"<end>"));
                } else {
                    rep.check(&format!("{} listing", f[1]), "same", "same");
                }

                // the re-encoding equals Java's, byte for byte
                let re = km.encode_xml_bytes().unwrap();
                let java_re = std::fs::read(data_dir().join("core_reencoded").join(format!("{}.xml", km.part()))).unwrap();
                rep.check(&format!("{} re-encoding crc", f[1]), f[3], &format!("{:x}", crc32(&re)));
                rep.check(&format!("{} re-encoding length", f[1]), f[4], &re.len().to_string());
                rep.check(&format!("{} re-encoding same as input", f[1]), f[5], if re == xml { "SAME" } else { "DIFF" });
                if re != java_re {
                    let (e, a) = (String::from_utf8_lossy(&java_re).into_owned(), String::from_utf8_lossy(&re).into_owned());
                    let (e, a): (Vec<&str>, Vec<&str>) = (e.lines().collect(), a.lines().collect());
                    let at = (0..e.len().max(a.len())).find(|&n| e.get(n) != a.get(n)).unwrap_or(0);
                    rep.check(&format!("{} re-encoding line {}", f[1], at + 1), e.get(at).unwrap_or(&"<end>"), a.get(at).unwrap_or(&"<end>"));
                }

                // and decoding the re-encoding is stable
                let km2 = KitManifest::from_xml(&XParser::from_bytes(&loc_name, re.clone()).parse().unwrap()).unwrap();
                let again: Vec<&str> = lines[i].split('\t').collect();
                rep.check(&format!("{} again", f[1]), again[1], jbool(km2.encode_xml_bytes().unwrap() == re));
                assert!(km2 == km, "{}: decode(encode(m)) != m", f[1]);
                i += 1;
            }
            "X" => {
                let x = unesc(f[1]);
                let what = format!("X {}", f[1]);
                let decoded = parse_xml("t.xml", &x).and_then(|e| KitManifest::from_xml(&e));
                let listed = match &decoded {
                    Ok(km) => res(listing(km)),
                    Err(e) => format!("!{}", esc(&e.to_java_string())),
                };
                rep.check(&format!("{} listing", what), f[2], &listed);
                let encoded = match decoded {
                    Ok(km) => res(encode(&km)),
                    Err(e) => format!("!{}", esc(&e.to_java_string())),
                };
                rep.check(&format!("{} encode", what), f[3], &encoded);
                let other = parse_xml("t.xml", &x).and_then(|e| {
                    let mut km = KitManifest::new("other");
                    km.decode_xml(&e).map(|_| "ok".to_string())
                });
                rep.check(&format!("{} decode as other", what), f[4], &xres(other));
            }
            "MADE" | "MADE2" => {
                // a manifest built in memory, the way the compiler does
                let mut km = KitManifest::new("made");
                km.version = Some(Version::parse("3.1.4").unwrap());
                km.vendor = Some("Acme".to_string());
                km.depends = vec![Depend::parse("sys 1.2").unwrap(), Depend::make_checksum("inet", 0x25648ba7)];
                let mut tf = Facets::new();
                tf.sets("niagaraIcon", "module://x.png").unwrap().setb("testonly", true).unwrap().seti("ord", -3).unwrap();
                let mut t0 = TypeManifest::new(&km.name, 0, "Thing", Some(tf), Some("sys::Component"), 40, Type::PUBLIC);
                let mut sf = Facets::new();
                sf.seti("max", 16).unwrap().sets("unit", "celsius").unwrap().setf("min", -40.0).unwrap();
                sf.setb("readonly", true).unwrap().setb("summary", false).unwrap();
                let mut lf = Facets::new();
                lf.seti("max", 8).unwrap();
                let q = t0.qname.clone();
                t0.slots = vec![
                    SlotManifest::new(&q, 0, "temp", Some(sf), "float", Slot::CONFIG, Some(Value::float(21.5))),
                    SlotManifest::new(&q, 1, "label", Some(lf), "sys::Buf", Slot::CONFIG | Slot::AS_STR, Some(Value::str("a \"b\"\n"))),
                    SlotManifest::new(&q, 2, "raw", None, "sys::Buf", 0, Some(Value::Buf(Buf::from_bytes(vec![1, 2, 0xff])))),
                    SlotManifest::new(&q, 3, "go", None, "void", Slot::ACTION | Slot::OPERATOR, None),
                    SlotManifest::new(&q, 4, "nan", None, "double", 0, Some(Value::double(f64::NAN))),
                    SlotManifest::new(&q, 5, "nb", None, "bool", 0, Some(Value::NULL_BOOL)),
                ];
                let t1 = TypeManifest::new(&km.name, 1, "Hidden", None, None, 0, Type::ABSTRACT | Type::INTERNAL);
                km.types = vec![t0, t1];
                km.checksum = KitChecksum::new().compute(&km).unwrap();
                if f[0] == "MADE" {
                    rep.check("MADE listing", f[1], &esc(&listing(&km).unwrap()));
                    rep.check("MADE xml", f[2], &esc(&encode(&km).unwrap()));
                } else {
                    km.depends = Vec::new();
                    km.build_host = Some("host".to_string());
                    km.has_natives = true;
                    rep.check("MADE2 xml", f[1], &esc(&encode(&km).unwrap()));
                }
            }
            "SF" => {
                let flags: i32 = f[1].parse().unwrap();
                rep.check(line, f[2], &SlotManifest::flags_to_string(flags));
                rep.check(line, f[3], &TypeManifest::flags_to_string(flags));
            }
            "FS" => {
                rep.check(line, f[2], &SlotManifest::string_to_flags(f[1]).to_string());
                rep.check(line, f[3], &TypeManifest::string_to_flags(f[1]).to_string());
            }
            other => panic!("unknown record {}", other),
        }
    }
    assert_eq!(files, 44, "22 golden kits and 22 golden manifests");
    rep.finish(400);
}

fn zres(ms: &[Option<KitManifest>]) -> String {
    ms.iter()
        .map(|m| m.as_ref().map_or(NULL.to_string(), |m| format!("{}/{}", m.part(), m.types.len())))
        .collect::<Vec<_>>()
        .join(",")
}

#[test]
fn manifest_zip_util_matches_java() {
    init();
    let mut rep = Report::new("manifest zip util");
    let zip = std::fs::read(data_dir().join("core_manifests.zip")).unwrap();
    let plain = std::fs::read(repo_root().join("testdata/golden/manifests/sys/sys-d3984c51.xml")).unwrap();
    for line in read_data("core_zip.txt").lines() {
        let f: Vec<&str> = line.split('\t').collect();
        let parts: Vec<KitPart> = f[1].split(',').filter(|s| !s.is_empty()).map(|s| KitPart::parse(s).unwrap()).collect();
        let data: &[u8] = match f[0] {
            "Z" => &zip,
            "P" => &plain,
            "G" => b"garbage",
            other => panic!("unknown record {}", other),
        };
        let actual = if f[0] != "Z" && parts.len() == 1 {
            zres(&[manifest_zip_util::extract_one(data, &parts[0])])
        } else {
            zres(&manifest_zip_util::extract(data, &parts))
        };
        rep.check(line, f[2], &format!("={}", actual));
    }
    rep.finish(15);
}

////////////////////////////////////////////////////////////////
// Fixture home
////////////////////////////////////////////////////////////////

/// `GenCore.FAKE_KITS`: dir, file, mtime seconds ("0" = directory).
const FAKE_KITS: &[(&str, Option<&str>, u64)] = &[
    ("foo", Some("foo-11111111-1.0.kit"), 1000),
    ("foo", Some("foo-22222222-1.0.5.kit"), 5000),
    ("foo", Some("foo-33333333-1.2.kit"), 2000),
    ("foo", Some("foo-44444444-2.0.1.kit"), 1500),
    ("foo", Some("foo-55555555-1.2.kit"), 3000),
    ("foo", Some("readme.txt"), 1),
    ("foo", Some("sub.kit"), 0),
    ("bar", Some("bar-aaaaaaaa-1.0.kit"), 9000),
    ("bar", Some("bar-bbbbbbbb-1.0.kit"), 8000),
    ("baz", Some("baz-00000001-3.kit"), 7000),
    ("baz", Some("baz-00000002-3.kit"), 7000),
    ("baz", Some("baz-00000003-2.9.9.kit"), 9999),
    ("bad", Some("bad-xyz.kit"), 1),
    ("bad", Some("bad-12-1.0.kit"), 1),
    ("empty", None, 0),
];

/// `GenCore.fixture`: a Sedona home with the golden kits, the made up kits and a platform
/// database.  Returns its canonical path.
fn fixture(name: &str) -> PathBuf {
    let home = std::env::temp_dir().join(format!("sedona-core-diff-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(home.join("lib")).unwrap();
    let home = home.canonicalize().unwrap();
    let root = repo_root();
    std::fs::copy(root.join("lib/sedona.properties"), home.join("lib/sedona.properties")).unwrap();
    for entry in std::fs::read_dir(root.join("testdata/golden/kits")).unwrap() {
        let path = entry.unwrap().path();
        let n = path.file_name().unwrap().to_string_lossy().into_owned();
        if !n.ends_with(".kit") {
            continue;
        }
        let d = home.join("kits").join(&n[..n.find('-').unwrap()]);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::copy(&path, d.join(&n)).unwrap();
    }
    for &(dir, file, mtime) in FAKE_KITS {
        let d = home.join("kits").join(dir);
        std::fs::create_dir_all(&d).unwrap();
        let file = match file {
            Some(file) => d.join(file),
            None => continue,
        };
        if mtime == 0 {
            std::fs::create_dir_all(&file).unwrap();
            continue;
        }
        std::fs::write(&file, b"").unwrap();
        let f = std::fs::File::options().write(true).open(&file).unwrap();
        f.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(mtime)).unwrap();
    }
    let par = home.join("platforms/db/tridium/generic/unix/1.2.29/.par");
    std::fs::create_dir_all(par.join("svm")).unwrap();
    std::fs::copy(root.join("platforms/db/tridium/generic/unix/1.2.29/.par/platformManifest.xml"), par.join("platformManifest.xml")).unwrap();
    std::fs::write(par.join("svm/app.sax"), b"<sedonaApp/>").unwrap();
    std::fs::write(par.join("svm/kits.scode"), [1u8, 2, 3]).unwrap();
    std::fs::write(par.join("svm/svm"), b"#!/bin/sh\n").unwrap();
    home
}

/// The fixture home's path is `{HOME}` in the recorded results.
fn home_res<E: Into<Exception>>(home: &Path, r: Result<String, E>) -> String {
    res(r).replace(&esc(&home.to_string_lossy()), "{HOME}")
}

fn rel(home: &Path, f: &Path) -> String {
    f.to_string_lossy().replace(&*home.to_string_lossy(), "")
}

fn names(kits: &[KitFile]) -> String {
    kits.iter().map(|k| k.to_string()).collect::<Vec<_>>().join(",")
}

////////////////////////////////////////////////////////////////
// KitDb
////////////////////////////////////////////////////////////////

#[test]
fn kit_db_matches_java() {
    init();
    let home = fixture("kitdb");
    let db = KitDb::new(&home);
    let mut rep = Report::new("kit db");
    for line in read_data("core_kitdb.txt").lines() {
        let f: Vec<&str> = line.split('\t').collect();
        match f[0] {
            "KITS" => {
                let mut kits = db.kits().unwrap();
                kits.sort();
                rep.check(line, f[1], &kits.join(","));
            }
            "L" => {
                rep.check(line, f[2], &home_res(&home, db.list(f[1]).map(|k| names(&k))));
                rep.check(line, f[3], &home_res(&home, db.match_best_named(f[1]).map(|k| jstr(k.as_ref()))));
            }
            "D" => {
                let d = Depend::parse(f[1]).unwrap();
                rep.check(line, f[2], &home_res(&home, db.match_all(&d).map(|k| names(&k))));
                rep.check(line, f[3], &home_res(&home, db.match_best(&d).map(|k| jstr(k.as_ref()))));
            }
            "F" => {
                rep.check(line, f[1], &rel(&home, &db.to_dir("foo")));
                rep.check(line, f[2], &rel(&home, &db.to_file("foo", 0x1b02d4fc, Some(&Version::parse("1.2.3").unwrap()))));
                rep.check(line, f[3], &rel(&home, &db.to_file("foo", -1, Some(&Version::parse("1").unwrap()))));
                rep.check(line, f[4], &rel(&home, &db.dir));
            }
            other => panic!("unknown record {}", other),
        }
    }
    rep.finish(60);
    std::fs::remove_dir_all(&home).unwrap();
}

////////////////////////////////////////////////////////////////
// Schema
////////////////////////////////////////////////////////////////

struct TestComp {
    base: ComponentBase,
}

impl TestComp {
    fn new(t: &Type) -> TestComp {
        TestComp { base: ComponentBase::new(t.clone()) }
    }
}

impl Component for TestComp {
    fn base(&self) -> &ComponentBase {
        &self.base
    }
    fn base_mut(&mut self) -> &mut ComponentBase {
        &mut self.base
    }
    fn id(&self) -> i32 {
        7
    }
    fn name(&self) -> String {
        "comp".to_string()
    }
    fn links(&self) -> Vec<Link> {
        Vec::new()
    }
}

fn slot_names(slots: &[Slot]) -> String {
    slots.iter().map(|s| s.name.as_str()).collect::<Vec<_>>().join(",")
}

fn val_str(v: Option<&Value>) -> String {
    v.map_or(NULL.to_string(), |v| format!("{}:{}", v.type_id(), val_res(v)))
}

/// `GenCore.dumpSchema`
fn dump_schema(schema: &Schema) -> Vec<String> {
    let mut out = Vec::new();
    out.push(format!("KEY\t{}\t{}\t{}", schema.key(), schema, schema.kit_count()));
    for kit in schema.kits() {
        out.push(format!(
            "KIT\t{}\t{}\t{}\t{:x}\t{}\t{}\t{}\t{}\t{}",
            kit.id,
            kit.name,
            kit,
            kit.checksum,
            kit.type_count(),
            kit.manifest.part(),
            schema.kit_at(kit.id).as_ref() == Some(&kit),
            schema.kit_named(&kit.name).as_ref() == Some(&kit),
            kit.schema().same(schema)
        ));
        for t in kit.types() {
            out.push(format!(
                "TYPE\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                t.id,
                t.name,
                t.qname,
                t.base().map_or(NULL.to_string(), |b| b.qname.clone()),
                t.manifest().flags,
                t.isa_component().unwrap(),
                t.is_abstract(),
                t.is_public(),
                t.is_primitive(),
                t.is_integer(),
                t.slot_count(),
                esc(&t.facets.to_string()),
                val_str(t.facet("niagaraIcon").as_ref()),
                val_str(t.facet_inherit("niagaraIcon", true).as_ref()),
                kit.type_at(t.id).is_some_and(|x| x.same(&t)),
                kit.type_named(&t.name).is_some_and(|x| x.same(&t)),
                schema.type_named(&t.qname).unwrap().is_some_and(|x| x.same(&t)),
                t.manifest().qname,
                java::string_hash_code(&t.qname)
            ));
            for slot in t.slots() {
                out.push(format!(
                    "SLOT\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                    slot.id,
                    slot.name,
                    slot.qname,
                    slot,
                    slot.parent().qname,
                    slot.type_().qname,
                    slot.flags,
                    val_str(slot.def()),
                    slot.is_prop(),
                    slot.is_action(),
                    slot.is_config(),
                    slot.is_runtime(),
                    slot.is_as_str(),
                    slot.is_operator(),
                    esc(&slot.facets.to_string()),
                    slot.manifest().declared_id,
                    slot.manifest().qname,
                    t.slot_at(slot.id).as_ref() == Some(&slot),
                    t.slot_named(&slot.name).as_ref() == Some(&slot),
                    t.slot_checked(&slot.name).as_ref() == Ok(&slot)
                ));
            }
            out.push(format!("PROPS\t{}\t{}\t{}", slot_names(&t.props()), slot_names(&t.config_props()), slot_names(&t.runtime_props())));
        }
    }
    out
}

fn schema_res(r: Result<String, SchemaError>) -> String {
    match r {
        Ok(s) => format!("={}", esc(&s)),
        Err(e) => format!("!{}", esc(&e.to_java_string())),
    }
}

fn x86_parts(db: &ManifestDb) -> Vec<KitPart> {
    let xml = XParser::from_file(&repo_root().join("scode/x86-test.xml")).unwrap().parse().unwrap();
    xml.elems_named("depend")
        .iter()
        .map(|x| db.load_for_local_kit(x.get_depend("on").unwrap().name()).unwrap().unwrap().part())
        .collect()
}

fn test_values() -> Vec<Option<Value>> {
    vec![
        None,
        Some(Value::TRUE),
        Some(Value::NULL_BOOL),
        Some(Value::Byte(5)),
        Some(Value::Short(300)),
        Some(Value::Int(7)),
        Some(Value::Long(9)),
        Some(Value::float(1.5)),
        Some(Value::double(2.5)),
        Some(Value::str("hello")),
        Some(Value::str("")),
        Some(Value::str("0123456789012345678901234567890123456789012345678901234567890123456789")),
        Some(Value::str("\u{e9}")),
        Some(Value::str("1234567")),
        Some(Value::str("12345678")),
        Some(Value::Buf(Buf::from_bytes(vec![0; 3]))),
        Some(Value::Buf(Buf::from_bytes(vec![0; 300]))),
        Some(Value::Buf(Buf::new())),
    ]
}

#[test]
fn schema_matches_java() {
    init();
    let home = fixture("schema");
    let db = ManifestDb::new(&home);
    let mut rep = Report::new("schema");
    let data = read_data("core_schema.txt");
    let lines: Vec<&str> = data.lines().collect();

    // resolve the kit list of scode/x86-test.xml against the kit database
    let xml = XParser::from_file(&repo_root().join("scode/x86-test.xml")).unwrap().parse().unwrap();
    let mut parts = Vec::new();
    let mut dep_lines = Vec::new();
    for x in xml.elems_named("depend") {
        let d = x.get_depend("on").unwrap();
        let best = db.kit_db().match_best(&d).unwrap().unwrap();
        let part = db.load_for_local_kit(d.name()).unwrap().unwrap().part();
        dep_lines.push(format!("DEP\t{}\t{}\t{}\t{}\t{:x}", d, best, part, best.version, best.checksum));
        parts.push(part);
    }
    let schema = Schema::load_from(&db, &mut parts).unwrap();
    let schema_dump = dump_schema(&schema);
    let vals = test_values();
    let comps = schema.all_concrete_types(&schema.type_named("sys::Component").unwrap().unwrap());

    let mut dep_at = 0;
    let mut dump_at = 0;
    let mut mf_seen = 0;
    let mut comp: Option<TestComp> = None;
    for line in &lines {
        let f: Vec<&str> = line.split('\t').collect();
        match f[0] {
            "DEP" => {
                rep.check("DEP", line, &dep_lines[dep_at]);
                dep_at += 1;
            }
            "NOLOCAL" => {
                rep.check(line, f[1], &res(db.load_for_local_kit("nosuchkit").map(|k| jstr(k.map(|k| k.part())))));
                rep.check(line, f[2], &res(db.load_for_local_kit("empty").map(|k| jstr(k.map(|k| k.part())))));
                rep.check(line, f[3], &res(db.load_for_local_kit("foo").map(|k| jstr(k.map(|k| k.part())))));
            }
            "KEY" | "KIT" | "TYPE" | "SLOT" | "PROPS" => {
                rep.check(&format!("schema dump line {}", dump_at), line, schema_dump.get(dump_at).map_or("<end>", |s| s.as_str()));
                dump_at += 1;
            }
            "CACHED" => {
                let again = Schema::load_from(&db, &mut x86_parts(&db)).unwrap();
                rep.check(line, f[1], jbool(again.same(&schema)));
                rep.check(line, f[2], jbool(schema.equivalent(&again)));
            }
            "MF" => {
                // MF kit part relpath crc length: the manifests written back to the manifest db
                mf_seen += 1;
                let installed = db.list_installed_kits();
                assert!(installed.iter().any(|k| k == f[1]), "{} not installed", f[1]);
                let part = db.list_installed_parts(f[1]).into_iter().find(|p| p.to_string() == f[2]).expect(f[2]);
                let file = db.to_file(&part);
                rep.check(line, f[3], &rel(&home, &file));
                let bytes = std::fs::read(&file).unwrap();
                rep.check(line, f[4], &format!("{:x}", crc32(&bytes)));
                rep.check(line, f[5], &bytes.len().to_string());
                let java_re = std::fs::read(data_dir().join("core_reencoded").join(format!("{}.xml", part))).unwrap();
                assert!(bytes == java_re, "{}: saved manifest differs from Java's encoding", f[2]);
            }
            "NOPARTS" => rep.check(line, f[1], &db.list_installed_parts("nosuchkit").len().to_string()),
            "T" => {
                let r = schema.type_named(&unesc(f[1])).map(|t| t.map_or(NULL.to_string(), |t| format!("{}#{}/{}", t.qname, t.kit().id, t.id)));
                rep.check(line, f[2], &res(r));
            }
            "K" => {
                let c = schema.type_named("sys::Component").unwrap().unwrap();
                let sys = schema.kit_at(0).unwrap();
                rep.check(line, f[1], &jstr(schema.kit_at(-1)));
                rep.check(line, f[2], &jstr(schema.kit_at(schema.kit_count() as i32)));
                rep.check(line, f[3], &jstr(schema.kit_named("nope")));
                rep.check(line, f[4], &jstr(sys.type_at(-1)));
                rep.check(line, f[5], &jstr(sys.type_at(9999)));
                rep.check(line, f[6], &jstr(sys.type_named("Nope")));
                rep.check(line, f[7], &jstr(c.slot_at(-1)));
                rep.check(line, f[8], &jstr(c.slot_at(999)));
                rep.check(line, f[9], &jstr(c.slot_named("nope")));
                rep.check(line, f[10], &res(c.slot_checked("nope").map(|s| s.to_string())));
                rep.check(line, f[11], &format!("={}", jstr(c.slot_named("nope"))));
            }
            "CONCRETE" => {
                let ts = schema.all_concrete_types(&schema.type_named(f[1]).unwrap().unwrap());
                rep.check(line, f[2], &ts.len().to_string());
                rep.check(line, f[3], &ts.iter().map(|t| t.to_string()).collect::<Vec<_>>().join(","));
            }
            "IS" => {
                let a = schema.type_named(f[1]).unwrap().unwrap();
                let b = schema.type_named(f[2]).unwrap().unwrap();
                rep.check(line, f[3], jbool(a.is(&b)));
                rep.check(line, f[4], jbool(a == b));
                // compareTo is String.compareTo: only the sign is kept by Ord
                let cmp: i32 = f[5].parse().unwrap();
                rep.check(line, &cmp.signum().to_string(), &(a.cmp(&b) as i32).to_string());
            }
            "IO" => {
                let mut b1 = Vec::new();
                let mut b2 = Vec::new();
                {
                    let mut w = XWriter::new(&mut b1);
                    schema.encode_xml(&mut w);
                    w.close().unwrap();
                    let mut w = XWriter::new(&mut b2);
                    schema.encode_xml_nochk(&mut w, true);
                    w.close().unwrap();
                }
                let (x1, x2) = (String::from_utf8(b1).unwrap(), String::from_utf8(b2).unwrap());
                let mut bb = Buf::new();
                schema.encode_binary(&mut bb).unwrap();
                rep.check("IO xml", f[1], &esc(&x1));
                rep.check("IO xml nochk", f[2], &esc(&x2));
                rep.check("IO binary", f[3], &hex(bb.as_slice()));
                let decode = |x: &str| Schema::decode_xml_from(&db, &parse_xml("s.xml", x)?).map(|s| jbool(s.same(&schema)).to_string());
                rep.check("IO decodeXml", f[4], &schema_res(decode(&x1)));
                rep.check("IO decodeXml nochk", f[5], &schema_res(decode(&x2)));
                let mut input = Buf::from_bytes(bb.trim());
                let r = Schema::decode_binary_from(&db, &mut input).map(|s| jbool(s.same(&schema)).to_string());
                rep.check("IO decodeBinary", f[6], &schema_res(r.map(|s| format!("{}:{}", s, input.pos))));
            }
            "S" => {
                let r = (|| -> Result<String, SchemaError> {
                    let s = Schema::decode_xml_from(&db, &parse_xml("s.xml", &unesc(f[1]))?)?;
                    let types: usize = s.kits().iter().map(|k| k.type_count()).sum();
                    let slots: usize = s.kits().iter().flat_map(|k| k.types()).map(|t| t.slot_count()).sum();
                    Ok(format!("{}|{}|{}|{}", s.key(), s.kit_count(), types, slots))
                })();
                rep.check(line, f[2], &schema_res(r));
            }
            "SB" => {
                let r = Schema::decode_binary_from(&db, &mut Buf::from_bytes(unhex(f[1]))).map(|s| s.key().to_string());
                rep.check(line, f[2], &schema_res(r));
            }
            "ME" => {
                let one = SchemaError::MissingKitManifest(vec![KitPart::new("a", 1)]);
                let two = SchemaError::MissingKitManifest(vec![KitPart::new("a", 1), KitPart::new("b", -1)]);
                rep.check(line, f[1], &esc(&one.to_java_string()));
                rep.check(line, f[2], &esc(&two.message()));
            }
            "SORT" => {
                let mut ps: Vec<KitPart> = f[1].split(',').enumerate().map(|(j, n)| KitPart::new(n, j as i32)).collect();
                let r = Schema::sort_kits(&mut ps, |p| p.name.as_str()).map(|_| text_util::join(&ps, ","));
                rep.check(line, f[2], &res(r));
            }
            "VALS" => {
                for (j, v) in vals.iter().enumerate() {
                    rep.check(&format!("VALS {}", j), f[j + 1], &val_str(v.as_ref()));
                }
            }
            "CV" => {
                let slot = schema.type_named(f[1]).unwrap().unwrap().slot_named(f[2]).unwrap();
                let codes: Vec<String> = vals.iter().map(|v| jstr(slot.check_value(v.as_ref()).unwrap())).collect();
                rep.check(&format!("CV {}.{}", f[1], f[2]), f[3], &codes.join(","));
                rep.check(&format!("CV {}.{} assert", f[1], f[2]), f[4], &res(slot.assert_value(vals[1].as_ref()).map(|_| "ok".to_string())));
            }
            "TV" => {
                let t = schema.type_named(f[1]).unwrap().unwrap();
                let s: String = vals.iter().map(|v| if t.is_value(v.as_ref()) { 'T' } else { 'F' }).collect();
                rep.check(line, f[2], &s);
            }
            "COMP" => {
                let t = schema.type_named(f[1]).unwrap().unwrap();
                assert!(comps.iter().any(|c| c.same(&t)));
                let c = TestComp::new(&t);
                rep.check(line, f[2], &c.to_display_string());
                rep.check(line, f[3], &component::path(&[c.name()]));
                rep.check(line, f[4], jbool(c.slot("meta") == t.slot_named("meta")));
                comp = Some(c);
            }
            "G" => {
                let c = comp.as_ref().unwrap();
                let n = f[1];
                let what = format!("{} G {}", c.to_display_string(), n);
                let slot = c.slot(n).unwrap();
                rep.check(&what, f[2], &val_str(c.get(&slot)));
                rep.check(&what, f[3], &res(c.get_bool_named(n).map(|v| v.to_string())));
                rep.check(&what, f[4], &res(c.get_int_named(n).map(|v| v.to_string())));
                rep.check(&what, f[5], &res(c.get_long_named(n).map(|v| v.to_string())));
                rep.check(&what, f[6], &res(c.get_float_named(n).map(java::float_to_string)));
                rep.check(&what, f[7], &res(c.get_double_named(n).map(java::double_to_string)));
                rep.check(&what, f[8], &res(c.get_buf_named(n).map(|b| b.map_or(NULL.to_string(), |b| b.to_string()))));
                rep.check(&what, f[9], &res(c.get_str_named(n).map(|s| s.to_string())));
            }
            "P" => {
                let c = comp.as_mut().unwrap();
                let n = f[1];
                let what = format!("{} P {}", c.to_display_string(), n);
                let long70 = "0123456789012345678901234567890123456789012345678901234567890123456789";
                let mut step = |j: usize, r: Result<(), Exception>, c: &TestComp| {
                    let r = r.and_then(|_| c.get_named(n).map(val_str));
                    rep.check(&format!("{} step {}", what, j), f[j], &res(r));
                };
                let r = c.set_bool_named(n, true);
                step(2, r, c);
                let r = c.set_int_named(n, 300);
                step(3, r, c);
                let r = c.set_int_named(n, 77);
                step(4, r, c);
                let r = c.set_int_named(n, -1);
                step(5, r, c);
                let r = c.set_long_named(n, 1i64 << 40);
                step(6, r, c);
                let r = c.set_float_named(n, -0.0);
                step(7, r, c);
                let r = c.set_double_named(n, f64::NAN);
                step(8, r, c);
                let r = c.set_buf_named(n, Buf::from_bytes(vec![1, 2]));
                step(9, r, c);
                let r = c.set_str_named(n, "abc");
                step(10, r, c);
                let r = c.set_str_named(n, long70);
                step(11, r, c);
                let r = c.set_named(n, None);
                step(12, r, c);
            }
            "U" => {
                let c = comp.as_mut().unwrap();
                rep.check(line, f[1], &res(c.get_named("nosuchslot").map(val_str)));
                rep.check(line, f[2], &res(c.set_int_named("nosuchslot", 1).map(|_| "ok".to_string())));
            }
            "TM" => {
                component::set_test_mode(true);
                let mut tc = TestComp::new(&schema.type_named("sys::User").unwrap().unwrap());
                let r = tc.set_named("cred", Some(Value::Int(5))).and_then(|_| tc.get_named("cred").map(val_str));
                rep.check(line, f[1], &res(r));
                rep.check(line, f[2], &res(tc.get_buf_named("cred").map(|b| jstr(b))));
                component::set_test_mode(false);
            }
            "CN" => {
                let n = unesc(f[1]);
                rep.check(line, f[2], &jstr(component::check_name(&n)));
                rep.check(line, f[3], &res(component::assert_name(&n).map(|_| "ok".to_string())));
            }
            "LK" => {
                let n: Vec<i32> = f[1..5].iter().map(|x| x.parse().unwrap()).collect();
                let l = Link::new(n[0], n[1], n[2], n[3]);
                rep.check(line, f[5], &l.to_string());
                rep.check(line, f[6], &l.hash_code().to_string());
                rep.check(line, f[7], jbool(l == Link::new(1, 2, 3, 4)));
            }
            "LC" => {
                let (user, app) = (schema.type_named("sys::User").unwrap().unwrap(), schema.type_named("sys::App").unwrap().unwrap());
                let l = Link::between(&TestComp::new(&user), &user.slot_at(1).unwrap(), &TestComp::new(&app), &app.slot_at(3).unwrap());
                rep.check(line, f[1], &l.to_string());
            }
            "PI" => rep.check(line, f[2], &res(predefined_id(f[1]).map(|v| v.to_string()))),
            "PN" => {
                let id: i32 = f[1].parse().unwrap();
                let name = res(predefined_name(id).map(|s| s.to_string()));
                rep.check(line, f[2].strip_prefix('=').map_or(f[2].to_string(), |s| format!("={}", s)).as_str(), &if f[2].starts_with(['=', '!']) { name } else { name[1..].to_string() });
                rep.check(line, f[3], jbool(Type::is_primitive_id(id)));
            }
            other => panic!("unknown record {}", other),
        }
    }
    assert_eq!(dep_at, dep_lines.len());
    assert_eq!(dump_at, schema_dump.len(), "the schema dump has lines Java's does not");
    assert_eq!(mf_seen, dep_lines.len(), "every kit of the schema was written back to the manifest db");
    rep.finish(5000);
    std::fs::remove_dir_all(&home).unwrap();
}

////////////////////////////////////////////////////////////////
// Platform
////////////////////////////////////////////////////////////////

/// `GenCore.pm`
fn pm(m: Option<&PlatformManifest>) -> Result<String, XException> {
    let m = match m {
        Some(m) => m,
        None => return Ok(NULL.to_string()),
    };
    let mut s = format!(
        "{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
        jstr(m.id.as_ref()),
        jstr(m.vendor.as_ref()),
        jstr(m.endian.as_ref()),
        m.arm_double,
        m.ref_size,
        m.block_size,
        m.debug,
        m.test,
        m.native_kits.len(),
        m.native_methods.len(),
        text_util::join(&m.native_kits, ","),
        m.get_schemes()?.join(",")
    );
    for nm in m.native_methods.iter().take(3) {
        write!(s, "|{}={}", nm.qname, nm.native_id).unwrap();
    }
    Ok(s)
}

fn pm_encode(m: &PlatformManifest) -> Result<String, Exception> {
    Ok(String::from_utf8(m.encode_xml_bytes()?).unwrap())
}

fn tree_into(acc: &mut Vec<String>, base: &Path, dir: &Path) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let rel = path.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/");
        if path.is_dir() {
            acc.push(format!("{}/", rel));
            tree_into(acc, base, &path);
        } else {
            acc.push(format!("{}={:x}", rel, crc32(&std::fs::read(&path).unwrap())));
        }
    }
}

/// `GenCore.tree`: every directory and every file (with its CRC) below `dir`, sorted.
fn tree(dir: &Path) -> String {
    let mut acc = Vec::new();
    tree_into(&mut acc, dir, dir);
    acc.sort();
    acc.join(",")
}

fn decode_pm(x: &str) -> Result<PlatformManifest, XException> {
    PlatformManifest::decode_xml(&parse_xml("t.xml", x)?)
}

#[test]
fn platform_matches_java() {
    init();
    let home = fixture("platform");
    let db = PlatformDb::new(&home);
    let mut rep = Report::new("platform");
    let data = read_data("core_platform.txt");
    let lines: Vec<&str> = data.lines().collect();
    let xs: Vec<String> = lines.iter().filter(|l| l.starts_with("X\t")).map(|l| unesc(l.split('\t').nth(1).unwrap())).collect();
    let par = std::fs::read(data_dir().join("core_platform_par.zip")).unwrap();
    let no_manifest = data_dir().join("core_manifests.zip");
    let tmp = home.join("tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    let list = |db: &PlatformDb| db.list().unwrap().join(",");

    for line in &lines {
        let f: Vec<&str> = line.split('\t').collect();
        match f[0] {
            "DIR" => rep.check(line, f[1], &rel(&home, &db.db_dir)),
            "FILE" => {
                let xml = std::fs::read(repo_root().join(f[1])).unwrap();
                let m = PlatformManifest::decode_xml(&XParser::from_bytes("pm.xml", xml.clone()).parse().unwrap()).unwrap();
                let re = m.encode_xml_bytes().unwrap();
                rep.check(&format!("{} crc", f[1]), f[2], &format!("{:x}", crc32(&xml)));
                rep.check(&format!("{} re-encoding crc", f[1]), f[3], &format!("{:x}", crc32(&re)));
                rep.check(&format!("{} re-encoding length", f[1]), f[4], &re.len().to_string());
                rep.check(&format!("{} same", f[1]), f[5], if re == xml { "SAME" } else { "DIFF" });
                rep.check(&format!("{} fields", f[1]), f[6], &esc(&pm(Some(&m)).unwrap()));
                rep.check(&format!("{} xml", f[1]), f[7], &esc(&String::from_utf8(re).unwrap()));
            }
            "X" => {
                let x = unesc(f[1]);
                let what = format!("X {}", f[1]);
                rep.check(&format!("{} fields", what), f[2], &xres(decode_pm(&x).and_then(|m| pm(Some(&m)))));
                let encoded = match decode_pm(&x) {
                    Ok(m) => res(pm_encode(&m)),
                    Err(e) => format!("!{}", esc(&e.to_java_string())),
                };
                rep.check(&format!("{} encode", what), f[3], &encoded);
                let schemes = decode_pm(&x).and_then(|m| {
                    Ok(format!(
                        "{}|{}|{}|{}",
                        m.implements_scheme("basic")?,
                        m.implements_scheme("nope")?,
                        m.get_scheme_elem("basic")?.map_or(NULL.to_string(), |e| e.to_string()),
                        jstr(m.get_scheme_elem("nope")?)
                    ))
                });
                rep.check(&format!("{} schemes", what), f[4], &xres(schemes));
            }
            "NEW" => {
                rep.check(line, f[1], &esc(&pm(Some(&PlatformManifest::default())).unwrap()));
                rep.check(line, f[2], &esc(&pm_encode(&PlatformManifest::new(Some("acme-new"))).unwrap()));
            }
            "VAL" => {
                let mut m = PlatformManifest::new(if f[1] == NULL { None } else { Some(f[1]) });
                m.vendor = if f[2] == NULL { None } else { Some(f[2].to_string()) };
                rep.check(line, f[3], &res(PlatformManifest::validate(Some(&m)).map(|_| "ok".to_string())));
            }
            "VAL0" => rep.check(line, f[1], &res(PlatformManifest::validate(None).map(|_| "ok".to_string()))),
            "LIST" => rep.check(line, f[1], &list(&db)),
            "LOAD" => {
                let id = unesc(f[1]);
                rep.check(&format!("{} load", line), f[2], &xres(db.load(&id).and_then(|m| pm(m.as_ref()))));
                rep.check(&format!("{} loadExact", line), f[3], &xres(db.load_exact(&id).and_then(|m| pm(m.as_ref()))));
                let vm = db.get_vm(&id).map(|vm| vm.map_or(NULL.to_string(), |vm| format!("{}|{}", vm.id(), vm.name())));
                rep.check(&format!("{} getVm", line), f[4], &res(vm));
            }
            "COPY" => {
                let r = db.get_vm("tridium-generic-unix-1.2.29").and_then(|vm| vm.unwrap().copy_to(&tmp)).map(|file| {
                    format!("{}|{:x}", file.file_name().unwrap().to_string_lossy(), crc32(&std::fs::read(&file).unwrap()))
                });
                rep.check(line, f[1], &res(r));
            }
            "INST" => {
                let nm = decode_pm(&xs[1]).unwrap();
                let r = db.install_manifest(&nm).map(|_| format!("{}|{}", list(&db), tree(&db.db_dir.join("acme"))));
                rep.check(&format!("{} install", f[0]), f[1], &res(r));
                rep.check(&format!("{} load", f[0]), f[2], &xres(db.load("acme-x-1-and-more").and_then(|m| pm(m.as_ref()))));
                rep.check(&format!("{} getVm", f[0]), f[3], &res(db.get_vm("acme-x-1").map(|vm| jstr(vm.map(|vm| vm.name())))));
            }
            "INSTBAD" => {
                let mut m = PlatformManifest::new(if f[1] == NULL { None } else { Some(f[1]) });
                m.vendor = if f[2] == NULL { None } else { Some(f[2].to_string()) };
                rep.check(line, f[3], &res(db.install_manifest(&m).map(|_| "ok".to_string())));
            }
            "ZIN" => {
                let r = db.install_zip(&par).map(|_| format!("{}|{}", list(&db), tree(&db.db_dir.join("acme/zip"))));
                rep.check("ZIN install", f[1], &res(r));
                let vm = db.get_vm("acme-zip-2.0").map(|vm| vm.map_or(NULL.to_string(), |vm| format!("{}|{}", vm.id(), vm.name())));
                rep.check("ZIN getVm", f[2], &res(vm));
            }
            "ZINBAD" => {
                rep.check(line, f[1], &res(db.install_zip(b"not a zip").map(|_| "ok".to_string())));
                rep.check(line, f[2], &res(db.install_zip(&std::fs::read(&no_manifest).unwrap()).map(|_| "ok".to_string())));
            }
            "PAR" => {
                let par_file = tmp.join("acme.par");
                std::fs::write(&par_file, &par).unwrap();
                std::fs::remove_dir_all(db.db_dir.join("acme/zip")).unwrap();
                let r = (|| -> R {
                    let p = ParFile::open(&par_file)?;
                    let m = pm(p.get_platform_manifest().as_ref())?;
                    db.install_par(&p)?;
                    Ok(format!("{}|{}|{}", m, list(&db), tree(&db.db_dir.join("acme/zip"))))
                })();
                rep.check("PAR", f[1], &res(r));
            }
            "PARBAD" => {
                let r = (|| -> R {
                    let p = ParFile::open(&no_manifest)?;
                    let m = pm(p.get_platform_manifest().as_ref())?;
                    db.install_par(&p)?;
                    Ok(m)
                })();
                rep.check("PARBAD", f[1], &res(r));
            }
            "EXT" => {
                let ext = tmp.join("extracted");
                rep.check("EXT", f[1], &res(db.extract("acme-zip-2.0", &ext).map(|_| tree(&ext))));
                rep.check("EXT partial id", f[2], &res(db.extract("acme-zip", &ext).map(|_| "ok".to_string())));
                rep.check("EXT unknown", f[3], &res(db.extract("nope-1", &ext).map(|_| "ok".to_string())));
            }
            "EXTPAR" => {
                let out_par = tmp.join("deep/dir/out.par");
                let r = db.extract_par("acme-zip-2.0", &out_par).and_then(|_| {
                    let z = ZipFile::open(&out_par)?;
                    let mut acc = Vec::new();
                    for e in z.entries() {
                        acc.push(format!("{}={:x}", e.name, crc32(&z.read(e)?)));
                    }
                    acc.sort();
                    Ok(acc.join(","))
                });
                rep.check("EXTPAR", f[1], &res(r));
                rep.check("EXTPAR unknown", f[2], &res(db.extract_par("nope-1", &out_par).map(|_| "ok".to_string())));
            }
            other => panic!("unknown record {}", other),
        }
    }
    rep.finish(100);
    std::fs::remove_dir_all(&home).unwrap();
}

/// Things Java cannot be asked about: the handles are usable across threads.
#[test]
fn schema_handles_are_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Schema>();
    assert_send_sync::<sedona::Kit>();
    assert_send_sync::<Type>();
    assert_send_sync::<Slot>();
    assert_send_sync::<Value>();
    assert_send_sync::<Facets>();
    assert_send_sync::<KitManifest>();
    assert_send_sync::<ManifestDb>();
    assert_send_sync::<KitDb>();
    assert_send_sync::<PlatformDb>();
    assert_send_sync::<ComponentBase>();
    let _ = Bool::True;
}
