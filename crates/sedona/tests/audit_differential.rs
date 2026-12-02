//! Differential tests for the fixes made after the audit of the core port: `Abstime` on
//! the JDK's hybrid Julian/Gregorian calendar, `Properties` with escaped surrogate pairs,
//! and the `ZipInputStream` / `ZipFile` checks (entry CRC and sizes, strict UTF-8 names).
//!
//! The expected data (`tests/data/core_audit.txt`) was produced by `tests/java/GenAudit.java`
//! running the original classes from `reference/sedona/lib/sedona.jar` on Java 21:
//!
//! ```sh
//! javac -nowarn -cp reference/sedona/lib/sedona.jar -d /tmp/gen crates/sedona/tests/java/GenAudit.java
//! java -Duser.timezone=UTC -cp reference/sedona/lib/sedona.jar:/tmp/gen GenAudit crates/sedona/tests/data/core_audit.txt
//! ```
//!
//! The generator ran in the UTC time zone, so these tests set `TZ=UTC` first.

use sedona::util::properties::Properties;
use sedona::util::zip::{ZipFile, ZipInputStream};
use sedona::util::Abstime;
use std::fmt::Write as _;
use std::path::Path;
use std::sync::Once;

fn init() {
    static INIT: Once = Once::new();
    INIT.call_once(|| std::env::set_var("TZ", "UTC"));
}

fn cases(kind: &str) -> Vec<(String, String)> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/core_audit.txt");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {}", path.display(), e));
    let found: Vec<(String, String)> = text
        .lines()
        .filter_map(|l| {
            let mut f = l.splitn(3, '\t');
            let (k, input, result) = (f.next()?, f.next()?, f.next()?);
            (k == kind).then(|| (input.to_string(), result.to_string()))
        })
        .collect();
    assert!(!found.is_empty(), "no {} cases", kind);
    found
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{:02x}", x)).collect()
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

fn units(s: &str) -> String {
    s.encode_utf16().map(|u| format!("{:04x}", u)).collect()
}

fn check(kind: &str, f: impl Fn(&str) -> String) {
    check_with(kind, |e| e.to_string(), f)
}

/// `expect` maps the Java result to what the port can represent.
fn check_with(kind: &str, expect: impl Fn(&str) -> String, f: impl Fn(&str) -> String) {
    let mut bad = String::new();
    let all = cases(kind);
    for (input, expected) in &all {
        let expected = &expect(expected);
        let actual = f(input);
        if &actual != expected {
            writeln!(bad, "{} {}\n  java: {}\n  rust: {}", kind, input, expected, actual).unwrap();
        }
    }
    assert!(bad.is_empty(), "{} of {} cases differ:\n{}", bad.matches("\n  java").count(), all.len(), bad);
}

#[test]
fn abstime_parse_matches_java() {
    init();
    check("abstime_parse", |s| match Abstime::parse(s) {
        Ok(a) => a.get_millis().to_string(),
        Err(e) => e.to_java_string(),
    });
}

#[test]
fn abstime_fields_match_java() {
    init();
    check("abstime_fields", |s| {
        let a = Abstime::make(s.parse().unwrap());
        format!(
            "{} {} {} {} {} {} {} {} {}",
            a.get_year(),
            a.get_month(),
            a.get_day(),
            a.get_hour(),
            a.get_minute(),
            a.get_second(),
            a.get_millisecond(),
            a.get_weekday(),
            a.encode()
        )
    });
}

/// A Rust `String` cannot hold a lone surrogate: the port has U+FFFD where Java keeps one.
fn lone_surrogates_replaced(result: &str) -> String {
    let mut out = String::new();
    for entry in result.split_terminator(';') {
        let (k, v) = entry.split_once('=').unwrap();
        let fix = |h: &str| {
            let u: Vec<u16> = (0..h.len()).step_by(4).map(|i| u16::from_str_radix(&h[i..i + 4], 16).unwrap()).collect();
            units(&String::from_utf16_lossy(&u))
        };
        write!(out, "{}={};", fix(k), fix(v)).unwrap();
    }
    out
}

#[test]
fn properties_match_java() {
    check_with("props", lone_surrogates_replaced, |h| {
        let mut p = Properties::new();
        match p.load_bytes(&unhex(h)) {
            Ok(()) => {
                let mut kv: Vec<(String, String)> = p.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
                kv.sort();
                kv.iter().map(|(k, v)| format!("{}={};", units(k), units(v))).collect()
            }
            Err(e) => e.to_java_string(),
        }
    });
}

fn zis(b: &[u8]) -> String {
    let mut z = ZipInputStream::new(b);
    let mut s = String::from("ok ");
    loop {
        match z.next_entry() {
            Ok(Some((e, content))) => write!(s, "{}:{};", units(&e.name), hex(&content)).unwrap(),
            Ok(None) => return s,
            Err(e) => return e.to_java_string(),
        }
    }
}

fn zf(b: &[u8]) -> String {
    let z = match ZipFile::from_bytes("mem.zip", b.to_vec()) {
        Ok(z) => z,
        Err(e) => return e.to_java_string(),
    };
    let mut s = String::from("ok ");
    for e in z.entries() {
        match z.read(e) {
            Ok(content) => write!(s, "{}:{};", units(&e.name), hex(&content)).unwrap(),
            Err(e) => return e.to_java_string(),
        }
    }
    s
}

/// The name of a local header that is only a header: `ZipInputStream` decodes it strictly
/// (the JDK's offsets of the malformed sequence included), then reads an empty entry.
#[test]
fn zip_entry_names_match_java() {
    check("zipname", |h| {
        let name = unhex(h);
        let mut z = vec![0x50, 0x4b, 3, 4, 20];
        z.resize(30, 0);
        z[26] = name.len() as u8;
        z.extend_from_slice(&name);
        zis(&z)
    });
}

#[test]
fn zip_input_stream_matches_java() {
    check("zis", |h| zis(&unhex(h)));
}

#[test]
fn zip_file_matches_java() {
    check("zf", |h| zf(&unhex(h)));
}
