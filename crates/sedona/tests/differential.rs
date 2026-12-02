//! Differential tests against the original Java implementation.
//!
//! The expected data under `tests/data` was produced by `tests/java/Gen.java` running the
//! original classes from `reference/sedona/lib/sedona.jar` on Java 21:
//!
//! ```sh
//! (find src/kits scode platforms testdata/golden/manifests -name '*.xml'; ls apps/*.sax) | sort > /tmp/xmlfiles.txt
//! javac -cp reference/sedona/lib/sedona.jar -d /tmp/gen crates/sedona/tests/java/Gen.java
//! java -Duser.timezone=UTC -Duser.language=en -Duser.country=US \
//!      -cp reference/sedona/lib/sedona.jar:/tmp/gen Gen . crates/sedona/tests/data /tmp/xmlfiles.txt
//! ```
//!
//! Each data line records an input and what Java did with it; the tests feed the same input
//! to the port and compare.  The XML files are read from the repository (they are verbatim
//! copies of upstream), everything else is self-contained in the data files.

use sedona::buf::Buf;
use sedona::util::time_zone::TimeZone;
use sedona::util::{abstime, array_util, base64, file_util, java, text_util, user_util, vendor_util};
use sedona::util::{Abstime, Exception, Version};
use sedona::xml::{XContent, XElem, XException, XParser, XWriter};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

const NULL: &str = "~null~";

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

/// The escaping `Gen.esc` applies, one UTF-16 code unit at a time.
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
    match s {
        Some(s) => esc(s),
        None => NULL.to_string(),
    }
}

/// Undo `Gen.esc`.  A lone surrogate (which a Java string can hold and a Rust string
/// cannot) becomes U+FFFD.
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
    String::from_utf16_lossy(&units)
}

/// Does an escaped Java string contain a UTF-16 surrogate that is not part of a pair?
fn has_lone_surrogate(escaped: &str) -> bool {
    let mut units: Vec<u16> = Vec::new();
    let b = escaped.as_bytes();
    let mut i = 0;
    while i + 5 < b.len() + 1 && i < b.len() {
        if b[i] == b'\\' && i + 1 < b.len() && b[i + 1] == b'u' {
            units.push(u16::from_str_radix(&escaped[i + 2..i + 6], 16).unwrap());
            i += 6;
        } else if b[i] == b'\\' {
            units.push(0);
            i += 2;
        } else {
            units.push(0);
            i += 1;
        }
    }
    char::decode_utf16(units).any(|r| r.is_err())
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

/// `Gen.res` for a Rust result: `=` + escaped value or `!` + escaped `Throwable.toString()`.
fn res(r: Result<String, Exception>) -> String {
    match r {
        Ok(s) => format!("={}", esc(&s)),
        Err(e) => format!("!{}", esc(&e.to_java_string())),
    }
}

fn ok(s: impl Into<String>) -> Result<String, Exception> {
    Ok(s.into())
}

/// Compare a Java result with the port's.  The JDK's index-out-of-bounds messages are not
/// reproduced, only the kind of exception.
fn same(expected: &str, actual: &str) -> bool {
    if expected == actual {
        return true;
    }
    expected.starts_with('!') && actual.starts_with('!') && expected.contains("IndexOutOfBounds") && actual.contains("IndexOutOfBounds")
}

////////////////////////////////////////////////////////////////
// XML
////////////////////////////////////////////////////////////////

fn dump(e: &XElem, depth: usize, out: &mut String) {
    writeln!(
        out,
        "E\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
        depth,
        esc(&e.qname()),
        esc(e.name()),
        esc_opt(e.prefix()),
        esc_opt(e.uri()),
        e.line(),
        e.attr_size(),
        e.content_size()
    )
    .unwrap();
    writeln!(out, "S\t{}", esc(&e.to_string())).unwrap();
    for i in 0..e.attr_size() {
        let ns = e.attr_ns(i);
        writeln!(
            out,
            "A\t{}\t{}\t{}\t{}",
            esc(e.attr_name(i)),
            esc_opt(ns.map(|n| n.prefix())),
            esc_opt(ns.map(|n| n.uri())),
            esc(e.attr_value(i))
        )
        .unwrap();
    }
    for c in e.contents() {
        match c {
            XContent::Elem(kid) => dump(kid, depth + 1, out),
            XContent::Text(t) => writeln!(out, "T\t{}\t{}\t{}", t.is_cdata(), t.length(), esc(t.string())).unwrap(),
        }
    }
}

fn write(e: &XElem) -> Vec<u8> {
    let mut bytes = Vec::new();
    {
        let mut out = XWriter::new(&mut bytes);
        e.write(&mut out);
        out.flush().unwrap();
    }
    bytes
}

fn ex_str(e: &XException) -> String {
    let msg = if e.msg.is_empty() && e.class != "sedona.xml.XException" { NULL.to_string() } else { esc(&e.msg) };
    let loc = match &e.location {
        Some(l) => esc(&l.to_string()),
        None => NULL.to_string(),
    };
    format!("{}\t{}\t{}", e.class, msg, loc)
}

/// Every XML file of the repository: the parsed structure and the XWriter output must be
/// what the original produces.
#[test]
fn xml_files_match_java() {
    let index = read_data("xml_files.txt");
    let root = repo_root();
    let mut count = 0;
    for path in index.lines().filter(|l| !l.trim().is_empty()) {
        let mangled = path.replace('/', "^");
        let bytes = std::fs::read(root.join(path)).unwrap_or_else(|e| panic!("{}: {}", path, e));
        let mut p = XParser::from_bytes(path, bytes);
        let e = p.parse().unwrap_or_else(|x| panic!("{}: {}", path, x));

        let mut actual = format!("P\t{}\t{}\n", p.get_encoding().unwrap(), p.is_zipped().unwrap());
        dump(&e, 0, &mut actual);
        let expected = read_data(&format!("xml/{}.dump", mangled));
        if actual != expected {
            for (n, (a, x)) in actual.lines().zip(expected.lines()).enumerate() {
                assert_eq!(a, x, "{}: dump line {}", path, n + 1);
            }
            assert_eq!(actual.lines().count(), expected.lines().count(), "{}: dump length", path);
        }

        let out = write(&e);
        let expected_out = std::fs::read(data_dir().join(format!("xml/{}.out", mangled))).unwrap();
        assert!(out == expected_out, "{}: XWriter output differs from Java's\n--- rust\n{}\n--- java\n{}", path, String::from_utf8_lossy(&out), String::from_utf8_lossy(&expected_out));

        // what was written parses back to the same tree and is written the same again
        let again = XParser::from_bytes(path, out.clone()).parse().unwrap();
        assert!(write(&again) == out, "{}: not stable under a second round trip", path);
        assert_eq!(e.write_to_string().as_bytes(), &out[..], "{}", path);
        count += 1;
    }
    assert_eq!(count, 60, "expected the 60 XML files the data was generated from");
}

fn pull_trace(bytes: &[u8]) -> Vec<String> {
    let mut lines = Vec::new();
    let mut p = XParser::from_bytes("case.xml", bytes.to_vec());
    loop {
        match p.next() {
            Ok(t) => {
                let mut extra = String::new();
                if t == XParser::ELEM_START || t == XParser::ELEM_END {
                    extra = format!("\t{}", esc(&p.elem().unwrap().to_string()));
                }
                if t == XParser::TEXT {
                    let text = p.text().unwrap();
                    extra = format!("\t{}\t{}", text.is_cdata(), esc(text.string()));
                }
                lines.push(format!("N\t{}\t{}\t{}\t{}{}", t, p.depth(), p.line(), p.column(), extra));
                if t == XParser::EOF {
                    break;
                }
            }
            Err(e) => {
                lines.push(format!("NX\t{}", ex_str(&e)));
                break;
            }
        }
    }
    lines
}

fn tree_trace(bytes: &[u8]) -> Vec<String> {
    let mut p = XParser::from_bytes("case.xml", bytes.to_vec());
    match p.parse() {
        Ok(e) => {
            let mut text = format!("OK\t{}\t{}\n", p.get_encoding().unwrap(), p.is_zipped().unwrap());
            dump(&e, 0, &mut text);
            writeln!(text, "W\t{}", hex(&write(&e))).unwrap();
            text.lines().map(|l| l.to_string()).collect()
        }
        Err(e) => vec![format!("X\t{}", ex_str(&e))],
    }
}

/// Hand written documents, mostly malformed: the pull parser's event sequence (with line
/// and column), the tree, the XWriter output, and every error (class, message, location)
/// must be what the original produces.
#[test]
fn xml_cases_match_java() {
    let data = read_data("xml_cases.txt");
    let mut cases: Vec<(Vec<u8>, Vec<&str>)> = Vec::new();
    for line in data.lines() {
        if let Some(h) = line.strip_prefix("CASE\t") {
            cases.push((unhex(h), Vec::new()));
        } else if line == "CASE" {
            cases.push((Vec::new(), Vec::new()));
        } else {
            cases.last_mut().unwrap().1.push(line);
        }
    }
    assert!(cases.len() > 150, "only {} cases", cases.len());

    let mut lossy = 0;
    for (n, (bytes, expected)) in cases.iter().enumerate() {
        let shown = String::from_utf8_lossy(bytes);
        let shown: String = shown.chars().take(120).collect();
        let mut actual = pull_trace(bytes);
        actual.extend(tree_trace(bytes));

        // A Java string can hold half of a surrogate pair; the port's strings cannot and
        // hold U+FFFD instead.  For such documents compare everything but the affected
        // text.
        let lone = expected.iter().any(|l| has_lone_surrogate(l));
        if lone {
            lossy += 1;
            assert_eq!(actual.len(), expected.len(), "case {} {:?}", n, shown);
            for (a, x) in actual.iter().zip(expected.iter()) {
                if has_lone_surrogate(x) || x.starts_with("W\t") {
                    assert_eq!(a.split('\t').next(), x.split('\t').next(), "case {} {:?}", n, shown);
                } else {
                    assert_eq!(a, x, "case {} {:?}", n, shown);
                }
            }
            continue;
        }
        for (i, (a, x)) in actual.iter().zip(expected.iter()).enumerate() {
            assert_eq!(a, x, "case {} {:?} line {}\n--- rust\n{}\n--- java\n{}", n, shown, i, actual.join("\n"), expected.join("\n"));
        }
        assert_eq!(actual.len(), expected.len(), "case {} {:?}\n--- rust\n{}\n--- java\n{}", n, shown, actual.join("\n"), expected.join("\n"));
    }
    assert!(lossy <= 2, "{} cases needed the lone surrogate allowance", lossy);
}

////////////////////////////////////////////////////////////////
// Floats
////////////////////////////////////////////////////////////////

/// `Float.toString`, `Double.toString`, `Float.parseFloat` and `Double.parseDouble` on
/// several thousand values: specials, powers of ten and two with their neighbours,
/// subnormals, random bit patterns, exact midpoints, hex floats and malformed input.
#[test]
fn java_float_matches_java() {
    let data = read_data("java_float.txt");
    let (mut nf, mut nd, mut np) = (0, 0, 0);
    for line in data.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        match f[0] {
            "F" => {
                let v = f32::from_bits(u32::from_str_radix(f[1], 16).unwrap());
                assert_eq!(java::float_to_string(v), f[2], "Float.toString bits {}", f[1]);
                if !v.is_nan() {
                    assert_eq!(java::parse_float(f[2]).unwrap().to_bits(), v.to_bits(), "round trip {}", f[2]);
                }
                nf += 1;
            }
            "D" => {
                let v = f64::from_bits(u64::from_str_radix(f[1], 16).unwrap());
                assert_eq!(java::double_to_string(v), f[2], "Double.toString bits {}", f[1]);
                if !v.is_nan() {
                    assert_eq!(java::parse_double(f[2]).unwrap().to_bits(), v.to_bits(), "round trip {}", f[2]);
                }
                nd += 1;
            }
            "PF" => {
                let input = unesc(f[1]);
                let actual = match java::parse_float(&input) {
                    Ok(v) => format!("={:08x}", if v.is_nan() { 0x7fc0_0000 } else { v.to_bits() }),
                    Err(e) => format!("!{}", esc(&e.to_java_string())),
                };
                assert_eq!(actual, f[2], "Float.parseFloat({:?})", input);
                np += 1;
            }
            "PD" => {
                let input = unesc(f[1]);
                let actual = match java::parse_double(&input) {
                    Ok(v) => format!("={:016x}", if v.is_nan() { 0x7ff8_0000_0000_0000 } else { v.to_bits() }),
                    Err(e) => format!("!{}", esc(&e.to_java_string())),
                };
                assert_eq!(actual, f[2], "Double.parseDouble({:?})", input);
                np += 1;
            }
            other => panic!("unknown record {}", other),
        }
    }
    assert!(nf > 3000 && nd > 5000 && np > 3000, "{} {} {}", nf, nd, np);
}

////////////////////////////////////////////////////////////////
// TextUtil and friends
////////////////////////////////////////////////////////////////

fn one_char(s: &str) -> char {
    let mut it = s.chars();
    let c = it.next().expect("one char");
    assert!(it.next().is_none());
    c
}

fn arr(items: &[String]) -> String {
    let mut s = items.len().to_string();
    for i in items {
        s.push('\t');
        s.push_str(&esc(i));
    }
    s
}

/// Read `n <item>*` starting at field `at`; returns the items and the index after them.
fn read_arr(f: &[&str], at: usize) -> (Vec<String>, usize) {
    let n: usize = f[at].parse().unwrap();
    ((0..n).map(|i| unesc(f[at + 1 + i])).collect(), at + 1 + n)
}

fn version_summary(s: &str) -> Result<String, Exception> {
    let v = Version::parse(s)?;
    Ok(format!(
        "{}|{}|{}|{}|{}|{}|{}|{}|{}",
        v,
        v.size(),
        v.major(),
        v.minor(),
        v.build(),
        v.patch(),
        v.is_null(),
        v.hash_code(),
        v.to_string_len(2)
    ))
}

fn abstime_summary(millis: i64, offset: i32) -> String {
    let tz = if offset == 0 { TimeZone::utc() } else { TimeZone::fixed(offset, "Offset") };
    let a = Abstime::make_tz(millis, tz);
    format!(
        "{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
        a.encode(),
        a.get_year(),
        a.get_month(),
        a.get_day(),
        a.get_hour(),
        a.get_minute(),
        a.get_second(),
        a.get_millisecond(),
        a.get_weekday(),
        a.get_time_of_day_millis(),
        a.get_time_zone_offset(),
        a.in_daylight_time(),
        a.is_leap_day(),
        a.hash_code()
    )
}

/// Evaluate one record of `text_util.txt`; returns (expected, actual).
fn eval_text(f: &[&str]) -> (String, String) {
    let int = |i: usize| -> i32 { f[i].parse().unwrap() };
    let s = |i: usize| -> String { unesc(f[i]) };
    let last = f[f.len() - 1].to_string();
    let sign = |o: std::cmp::Ordering| (o as i32).to_string();
    let actual: String = match f[0] {
        "byteToString" => res(ok(text_util::byte_to_string(int(1)))),
        "byteToHexString" => res(ok(text_util::byte_to_hex_string(int(1)))),
        "byteToChar" => res(ok(text_util::byte_to_char(int(1), '.').to_string())),
        "intToHexString" => res(ok(text_util::int_to_hex_string(int(1)))),
        "intToHexStringMin" => res(ok(text_util::int_to_hex_string_min(int(1), int(2)))),
        "toHexStringJ" => res(ok(java::int_to_hex_string(int(1)))),
        "toHexString" => res(ok(text_util::to_hex_string(&unhex(f[1])))),
        "arrayToHex" => res(ok(array_util::to_hex(&unhex(f[1]), int(2) as usize, int(3) as usize))),
        "base64" => res(ok(base64::encode(&unhex(f[1])))),
        "base64Lines" => res(ok(base64::encode_lines(&unhex(f[1]), int(2)))),
        "arrayToString" => {
            let n: usize = f[1].parse().unwrap();
            let ints: Vec<i32> = (0..n).map(|i| f[2 + i].parse().unwrap()).collect();
            res(ok(array_util::to_string(&ints)))
        }
        "charToInt" => res(text_util::char_to_int(one_char(&s(1))).map(|v| v.to_string())),
        "hexCharToInt" => res(text_util::hex_char_to_int(one_char(&s(1))).map(|v| v.to_string())),
        "toUpperCaseChar" => res(ok(text_util::to_upper_case_char(one_char(&s(1))).to_string())),
        "toLowerCaseChar" => res(ok(text_util::to_lower_case_char(one_char(&s(1))).to_string())),
        "base64Decode" => res(base64::decode(&s(1)).map(|b| hex(&b))),
        "isHex" => res(ok(text_util::is_hex(&s(1)).to_string())),
        "parseHexLong" => res(text_util::parse_hex_long(&s(1)).map(|v| v.to_string())),
        "toLiteral" => res(text_util::to_literal(&s(1))),
        "fromLiteral" => res(text_util::from_literal(&s(1))),
        "getSpaces" => res(ok(text_util::get_spaces(int(1)).len().to_string())),
        "padRight" => res(ok(text_util::pad_right(&s(1), int(2)))),
        "pad" => res(ok(text_util::pad(&s(1), int(2)))),
        "padLeft" => res(ok(text_util::pad_left(&s(1), int(2)))),
        "truncate" => res(ok(text_util::truncate(&s(1), int(2) as usize))),
        "toUpperCase" => res(ok(text_util::to_upper_case(&s(1)))),
        "toLowerCase" => res(ok(text_util::to_lower_case(&s(1)))),
        "capitalize" => res(ok(text_util::capitalize(&s(1)))),
        "decapitalize" => res(ok(text_util::decapitalize(&s(1)))),
        "getClassName" => res(ok(text_util::get_class_name(&s(1)))),
        "getPackageName" => format!("={}", esc_opt(text_util::get_package_name(&s(1)).as_deref())),
        "trimLeft" => res(ok(text_util::trim_left(&s(1)))),
        "trimRight" => res(ok(text_util::trim_right(&s(1)))),
        "trim" => res(ok(java::trim(&s(1)))),
        "hashCode" => res(ok(java::string_hash_code(&s(1)).to_string())),
        "length" => res(ok(java::string_length(&s(1)).to_string())),
        "compareTo" => res(ok(sign(java::compare_to(&s(1), &s(2))))),
        "caseInsensitiveCompare" => res(ok(sign(text_util::case_insensitive_compare(&s(1), &s(2))))),
        "safe" => res(ok(XWriter::safe_string(&s(1), true))),
        "safeNoWs" => res(ok(XWriter::safe_string(&s(1), false))),
        "split" => {
            let expected = f[3..].join("\t");
            return (expected, format!("={}", arr(&text_util::split(&s(1), one_char(&s(2))))));
        }
        "splitAndTrim" => {
            let expected = f[3..].join("\t");
            return (expected, format!("={}", arr(&text_util::split_and_trim(&s(1), one_char(&s(2))))));
        }
        "join" => {
            let (items, _) = read_arr(f, 2);
            res(ok(text_util::join(&items, &s(1))))
        }
        "joinChar" => {
            let (items, _) = read_arr(f, 2);
            res(ok(text_util::join_char(&items, one_char(&s(1)))))
        }
        "joinRange" => {
            let (items, _) = read_arr(f, 4);
            res(ok(text_util::join_range(&items, int(2) as usize, int(3) as usize, &s(1))))
        }
        "replace" => res(text_util::replace(&s(1), &s(2), &s(3))),
        "indexOf" => res(text_util::index_of_from(&s(1), &s(2), int(3)).map(|v| v.to_string())),
        "kb" => res(ok(text_util::kb(int(1)))),
        "getBase" => res(ok(file_util::get_base(&s(1)))),
        "getExtension" => format!("={}", esc_opt(file_util::get_extension(&s(1)))),
        "checkVendorName" => res(vendor_util::check_vendor_name(&s(1)).map(|_| "ok".to_string())),
        "checkPlatformPrefix" => res(vendor_util::check_platform_prefix(&s(1), Some(&s(2))).map(|_| "ok".to_string())),
        "version" => res(version_summary(&s(1))),
        "versionCompare" => {
            let (a, b) = (Version::parse(&s(1)).unwrap(), Version::parse(&s(2)).unwrap());
            res(ok(format!("{}|{}", a.compare_to(&b), a == b)))
        }
        "abstimeParse" => res(Abstime::parse(&s(1)).map(|a| a.get_millis().to_string())),
        "abstime" => res(ok(abstime_summary(f[1].parse().unwrap(), int(2)))),
        "abstimeToString" => {
            let millis: i64 = f[1].parse().unwrap();
            // the data was generated with UTC as the default time zone
            res(ok(if millis == 0 { "null".to_string() } else { abstime::format_time(millis, &TimeZone::utc()) }))
        }
        "timestamp" => res(ok(sedona::env::format_timestamp(f[1].parse().unwrap(), &TimeZone::utc()))),
        "leapYear" => res(ok(format!("{}|{}", Abstime::is_leap_year(int(1)), Abstime::get_days_in_year(int(1))))),
        "daysInMonth" => res(Abstime::get_days_in_month(int(1), int(2)).map(|v| v.to_string())),
        "credentials" => res(ok(hex(&user_util::credentials(&s(1), &s(2))))),
        "makeDigest" => res(ok(sedona::util::sedonadev::upload::make_digest(&s(1), &s(2)))),
        other => panic!("unknown function {}", other),
    };
    (last, actual)
}

/// TextUtil, ArrayUtil, Base64, FileUtil names, VendorUtil, Version, Abstime, UserUtil and
/// the JDK string helpers on generated inputs.
#[test]
fn text_util_matches_java() {
    let data = read_data("text_util.txt");
    let mut counts: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    let mut failures = Vec::new();
    for (n, line) in data.lines().enumerate() {
        let f: Vec<&str> = line.split('\t').collect();
        let (expected, actual) = eval_text(&f);
        if !same(&expected, &actual) {
            failures.push(format!("line {}: {}\n   java: {}\n   rust: {}", n + 1, line, expected, actual));
        }
        *counts.entry(f[0].to_string()).or_default() += 1;
    }
    assert!(failures.is_empty(), "{} mismatches, first ones:\n{}", failures.len(), failures.iter().take(15).cloned().collect::<Vec<_>>().join("\n"));
    assert!(counts.len() >= 60, "only {} functions covered", counts.len());
    assert!(counts.values().sum::<usize>() > 15000);
}

////////////////////////////////////////////////////////////////
// Buf
////////////////////////////////////////////////////////////////

fn apply_op(b: &mut Buf, op: &str) {
    let parts: Vec<&str> = op.split(':').collect();
    let i = |n: usize| -> i32 { parts[n].parse().unwrap() };
    let l = |n: usize| -> i64 { parts[n].parse().unwrap() };
    let p = |n: usize| -> usize { parts[n].parse().unwrap() };
    let bytes = |n: usize| -> Vec<u8> { unhex(parts[n].trim_end_matches('.')) };
    let f4 = |n: usize| f32::from_bits(u32::from_str_radix(parts[n], 16).unwrap());
    let f8 = |n: usize| f64::from_bits(u64::from_str_radix(parts[n], 16).unwrap());
    match parts[0] {
        "BE" => b.big_endian = true,
        "LE" => b.big_endian = false,
        "u1" => b.u1(i(1)),
        "s1" => b.s1(i(1)),
        "u2" => b.u2(i(1)),
        "s2" => b.s2(i(1)),
        "i4" => b.i4(i(1)),
        "i8" => b.i8(l(1)),
        "f4" => b.f4(f4(1)),
        "f8" => b.f8(f8(1)),
        "str" => b.str(&String::from_utf8(bytes(1)).unwrap()).unwrap(),
        "bool" => b.bool(i(1) != 0),
        "u1@" => b.u1_at(p(1), i(2)),
        "u2@" => b.u2_at(p(1), i(2)),
        "s2@" => b.s2_at(p(1), i(2)),
        "i4@" => b.i4_at(p(1), i(2)),
        "i8@" => b.i8_at(p(1), l(2)),
        "f4@" => b.f4_at(p(1), f4(2)),
        "f8@" => b.f8_at(p(1), f8(2)),
        "pad" => b.pad(p(1)),
        "align" => b.align(p(1)),
        "seek" => b.seek(p(1)),
        "trunc" => b.truncate(p(1)),
        "w" => b.write(&bytes(1)),
        "app" => b.append(&Buf::from_bytes(bytes(1))),
        "clear" => b.clear(),
        "flip" => b.flip(),
        other => panic!("unknown op {}", other),
    }
}

fn apply_read(b: &mut Buf, op: &str) -> String {
    let eof = |b: &Buf, r: std::io::Result<String>| -> String {
        match r {
            Ok(v) => v,
            Err(e) => {
                assert_eq!(e.kind(), std::io::ErrorKind::UnexpectedEof);
                format!("EOF@{}", b.pos())
            }
        }
    };
    let parts: Vec<&str> = op.split(':').collect();
    match parts[0] {
        "u1" => {
            let r = b.read_u1().map(|v| v.to_string());
            eof(b, r)
        }
        "s1" => {
            let r = b.read_s1().map(|v| v.to_string());
            eof(b, r)
        }
        "u2" => {
            let r = b.read_u2().map(|v| v.to_string());
            eof(b, r)
        }
        "s2" => {
            let r = b.read_s2().map(|v| v.to_string());
            eof(b, r)
        }
        "i4" => {
            let r = b.read_i4().map(|v| v.to_string());
            eof(b, r)
        }
        "i8" => {
            let r = b.read_i8().map(|v| v.to_string());
            eof(b, r)
        }
        "f4" => {
            let r = b.read_f4().map(|v| format!("{:08x}", v.to_bits()));
            eof(b, r)
        }
        "f8" => {
            let r = b.read_f8().map(|v| format!("{:016x}", v.to_bits()));
            eof(b, r)
        }
        "bool" => {
            let r = b.read_bool().map(|v| v.to_string());
            eof(b, r)
        }
        "read" => b.read().to_string(),
        "peek" => {
            let r = b.peek().map(|v| v.to_string());
            eof(b, r)
        }
        "avail" => b.available().to_string(),
        "skip" => b.skip_bytes(parts[1].parse().unwrap()).to_string(),
        "readn" => {
            let k: usize = parts[1].parse().unwrap();
            let mut buf = vec![0u8; k];
            let got = b.read_bytes(&mut buf);
            format!("{}:{}.", got, if got > 0 { hex(&buf[..got as usize]) } else { String::new() })
        }
        "str" => {
            let r = b.read_str().map(|v| format!("{}.", esc(&v)));
            eof(b, r)
        }
        "get" => {
            if b.size() == 0 {
                "none".to_string()
            } else {
                b.get(b.size() - 1).to_string()
            }
        }
        other => panic!("unknown read {}", other),
    }
}

/// Random sequences of Buf writes (both byte orders, positional writes, padding, seeking,
/// truncation) followed by random reads: content, size, position, string forms, hash code,
/// hex dump and every value read back must be what the original produces.
#[test]
fn buf_matches_java() {
    let data = read_data("buf.txt");
    let mut current: Option<Buf> = None;
    let (mut nb, mut nr, mut nother) = (0, 0, 0);
    for (n, line) in data.lines().enumerate() {
        let f: Vec<&str> = line.split('\t').collect();
        let at = format!("line {}: {}", n + 1, line);
        match f[0] {
            "B" => {
                let mut ops = f[1].split(' ');
                let order = ops.next().unwrap();
                // every fifth case of the generator starts from a tiny buffer; the initial
                // capacity is not observable, so start small to exercise growth
                let mut b = Buf::with_capacity(nb % 7);
                apply_op(&mut b, order);
                for op in ops {
                    apply_op(&mut b, op);
                }
                assert_eq!(b.size().to_string(), f[2], "size {}", at);
                assert_eq!(b.pos().to_string(), f[3], "pos {}", at);
                assert_eq!(hex(&b.trim()), f[4], "content {}", at);
                assert_eq!(b.to_string(), f[5], "toString {}", at);
                assert_eq!(b.hash_code().to_string(), f[6], "hashCode {}", at);
                assert_eq!(b.encode_string(), f[7], "encodeString {}", at);
                assert_eq!(esc(&b.dump_to_string()), f[8], "dumpToString {}", at);
                let mut enc = Buf::new();
                b.encode_binary(&mut enc);
                assert_eq!(hex(&enc.trim()), f[9], "encodeBinary {}", at);
                assert_eq!(b.available().to_string(), f[10], "available {}", at);
                // round trips of the string forms
                assert_eq!(Buf::from_string(&b.to_string()).unwrap(), b, "{}", at);
                assert_eq!(Buf::decode_string(&b.encode_string()).unwrap(), b, "{}", at);
                enc.flip();
                assert_eq!(Buf::decode_binary(&mut enc).unwrap(), b, "{}", at);
                current = Some(b);
                nb += 1;
            }
            "R" => {
                let b = current.as_mut().expect("R after B");
                b.seek(f[1].parse().unwrap());
                for tok in &f[2..] {
                    let (op, expected) = tok.split_once('=').unwrap();
                    if op == "pos" {
                        assert_eq!(b.pos().to_string(), expected, "final pos {}", at);
                    } else {
                        assert_eq!(apply_read(b, op), expected, "read {} {}", op, at);
                    }
                }
                nr += 1;
            }
            "L" => {
                let actual = res(Buf::from_string(&unesc(f[1])).map(|b| format!("{}|{}|{}", b, b.size(), b.pos())));
                assert!(same(f[2], &actual), "{}\n rust: {}", at, actual);
                nother += 1;
            }
            "DB" => {
                let mut input = Buf::from_bytes(unhex(f[1]));
                let r = Buf::decode_binary(&mut input);
                let actual = match r {
                    Ok(b) => format!("={}|{}", b, input.pos()),
                    Err(e) => {
                        let ex = Exception::from(e);
                        // the JDK's EOFException here has no message
                        if ex.class == "java.io.EOFException" {
                            "!java.io.EOFException".to_string()
                        } else {
                            format!("!{}", esc(&ex.to_java_string()))
                        }
                    }
                };
                assert_eq!(actual, f[2], "{}", at);
                nother += 1;
            }
            "STR" => {
                let mut b = Buf::new();
                let actual = res(b.str(&unesc(f[1])).map(|_| b.to_string()));
                assert_eq!(actual, f[2], "{}", at);
                nother += 1;
            }
            other => panic!("unknown record {}", other),
        }
    }
    assert_eq!((nb, nr), (400, 400));
    assert!(nother > 20);
}

////////////////////////////////////////////////////////////////
// Properties
////////////////////////////////////////////////////////////////

/// `java.util.Properties.load` on `lib/sedona.properties`, hand written corner cases and
/// random soups of separators, comments, continuations and escapes.
#[test]
fn properties_match_java() {
    let data = read_data("properties.txt");
    let mut n = 0;
    for (line_no, line) in data.lines().enumerate() {
        let f: Vec<&str> = line.split('\t').collect();
        assert_eq!(f[0], "P");
        let input = unhex(f[1]);
        let expected = f[2..].join("\t");
        let mut p = sedona::util::Properties::new();
        let actual = match p.load_bytes(&input) {
            Ok(()) => {
                let mut pairs: Vec<(String, String)> = p.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
                pairs.sort_by(|a, b| java::compare_to(&a.0, &b.0));
                let mut s = format!("={}", pairs.len());
                for (k, v) in pairs {
                    write!(s, "\t{}\t{}", esc(&k), esc(&v)).unwrap();
                }
                s
            }
            Err(e) => format!("!{}", esc(&e.to_java_string())),
        };
        assert_eq!(actual, expected, "line {}: input {:?}", line_no + 1, String::from_utf8_lossy(&input));
        n += 1;
    }
    assert!(n > 300);
}
