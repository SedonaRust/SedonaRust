//! Platform staging gate (`InitStagePlatform`, `StageNatives`, `GenNativeTable`,
//! `StagePlatform`, `-stageSim`): the staged trees of `platforms/src/generic/{unix,win32}`
//! and of the fixtures in `tests/data/platform/fixtures` compared with the original's.
//!
//! The expected data in `tests/data/platform/cases` was recorded by
//! `crates/sedonac/tests/java/gen-platform.sh` (run from the repository root; it runs the
//! original `sedonac.jar` in a Sedona home built in `$TMPDIR`); see that script for the
//! format.  This test builds the same home (golden kits, `src/kits`, `platforms`,
//! `reference/sedona/src/native`, the fixtures) and compares, per case, stdout and the
//! exit code, the list of staged files, copied files by size and CRC-32, generated files
//! by content (timestamps masked), and for an embedded manifest that `pm.zip` holds
//! `.par/platformManifest.xml` and `platformManifest.c` holds `pm.zip` (the deflate bytes
//! and zip times are not reproducible).
//!
//! Needs `reference/sedona/src/native` (`scripts/setup-reference.sh`); without it the test
//! fails.

mod common;

use sedona::util::zip::ZipFile;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let dest = to.join(path.file_name().unwrap());
        if path.is_dir() {
            copy_dir(&path, &dest);
        } else {
            std::fs::copy(&path, &dest).unwrap();
        }
    }
}

fn build_home(root: &Path) -> PathBuf {
    let tmp = std::env::temp_dir().join(format!("sedonac-gate-platform-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let home = tmp.join("home");
    std::fs::create_dir_all(home.join("lib")).unwrap();
    std::fs::copy(root.join("lib/sedona.properties"), home.join("lib/sedona.properties")).unwrap();
    for entry in std::fs::read_dir(root.join("testdata/golden/kits")).unwrap() {
        let path = entry.unwrap().path();
        let file = path.file_name().unwrap().to_string_lossy().into_owned();
        if !file.ends_with(".kit") {
            continue;
        }
        let dir = home.join("kits").join(file.split('-').next().unwrap());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(&path, dir.join(&file)).unwrap();
    }
    copy_dir(&root.join("src/kits"), &home.join("src/kits"));
    copy_dir(&root.join("reference/sedona/src/native"), &home.join("src/native"));
    copy_dir(&root.join("platforms"), &home.join("platforms"));
    copy_dir(&root.join("crates/sedonac/tests/data/platform/fixtures"), &home.join("fixtures"));
    std::fs::create_dir_all(home.join("fixtures/empty")).unwrap();
    home.canonicalize().unwrap()
}

/// Mask the `Env.timestamp()` lines the way the generator does.
fn mask_timestamps(s: &str) -> String {
    let mut out = String::new();
    for line in s.split_inclusive('\n') {
        let (body, nl) = match line.strip_suffix('\n') {
            Some(b) => (b, "\n"),
            None => (line, ""),
        };
        let masked = ["// auto generated sedonac ", "// "].iter().find_map(|prefix| {
            let rest = body.strip_prefix(prefix)?;
            let b = rest.as_bytes();
            let is_ts = b.len() == 17
                && b[0].is_ascii_digit()
                && b[1].is_ascii_digit()
                && b[2] == b'-'
                && b[3..6].iter().all(|c| c.is_ascii_alphabetic())
                && b[6] == b'-'
                && b[7..11].iter().all(|c| c.is_ascii_digit())
                && b[11] == b' '
                && b[14] == b':';
            is_ts.then(|| format!("{}$TIMESTAMP", prefix))
        });
        out.push_str(masked.as_deref().unwrap_or(body));
        out.push_str(nl);
    }
    out
}

fn walk(dir: &Path, base: &Path, acc: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            walk(&path, base, acc);
        } else {
            acc.push(path.strip_prefix(base).unwrap().to_path_buf());
        }
    }
}

/// The bytes of the `uint8_t pmImage[]` array of `platformManifest.c`, and `pmSize`.
fn c_array_bytes(c: &str) -> (Vec<u8>, usize) {
    let size = c.lines().find_map(|l| l.strip_prefix("const unsigned int pmSize = ")).unwrap().trim_end_matches(';').parse().unwrap();
    let start = c.find("{\n").unwrap() + 2;
    let end = c.rfind("\n};").unwrap();
    let bytes = c[start..end].split([',', '\n']).filter(|s| !s.is_empty()).map(|s| u8::from_str_radix(s.trim_start_matches("0x"), 16).unwrap()).collect();
    (bytes, size)
}

fn check_case(home: &Path, case_dir: &Path, args: &[&str]) -> Vec<String> {
    let name = case_dir.file_name().unwrap().to_string_lossy().into_owned();
    let out = home.parent().unwrap().join("out").join(&name);
    let args: Vec<String> = args.iter().map(|a| a.replace("$OUT", &out.to_string_lossy())).collect();
    let result = Command::new(env!("CARGO_BIN_EXE_sedonac")).args(&args).current_dir(home).env("SEDONA_HOME", home).output().unwrap();
    let stdout = String::from_utf8(result.stdout).unwrap();
    let actual = format!(
        "{}exit={}\n",
        stdout.replace(&out.to_string_lossy().into_owned(), "$OUT").replace(&home.to_string_lossy().into_owned(), "$HOME"),
        result.status.code().unwrap()
    );
    let mut failures = Vec::new();
    let expected = std::fs::read_to_string(case_dir.join("stdout.txt")).unwrap();
    if actual != expected {
        failures.push(format!("{}: stdout\n--- expected\n{}--- actual\n{}", name, expected, actual));
    }

    // staged files
    let mut files = Vec::new();
    if out.is_dir() {
        walk(&out, &out, &mut files);
    }
    let mut actual_files: BTreeMap<String, PathBuf> = BTreeMap::new();
    for f in files {
        actual_files.insert(f.to_string_lossy().into_owned(), out.join(&f));
    }
    let listing = std::fs::read_to_string(case_dir.join("files.txt")).unwrap();
    let mut expected_names = Vec::new();
    for line in listing.lines() {
        let mut parts = line.split(' ');
        let rel = parts.next().unwrap().to_string();
        expected_names.push(rel.clone());
        let Some(path) = actual_files.get(&rel) else {
            failures.push(format!("{}: missing staged file {}", name, rel));
            continue;
        };
        let bytes = std::fs::read(path).unwrap();
        match parts.next().unwrap() {
            "generated" => {
                let expected = std::fs::read_to_string(case_dir.join("gen").join(&rel)).unwrap();
                let actual = mask_timestamps(&String::from_utf8(bytes).unwrap());
                if actual != expected {
                    failures.push(format!("{}: {} differs\n--- expected\n{}--- actual\n{}", name, rel, expected, actual));
                }
            }
            "zip" => {
                if rel == "pm.zip" {
                    let zip = ZipFile::from_bytes("pm.zip", bytes).unwrap();
                    let entry = zip.read_entry("platformManifest.xml").unwrap().unwrap();
                    let manifest = std::fs::read(out.join(".par/platformManifest.xml")).unwrap();
                    if entry != manifest || zip.entries().len() != 1 {
                        failures.push(format!("{}: pm.zip does not hold the platform manifest", name));
                    }
                } else {
                    let (array, size) = c_array_bytes(&String::from_utf8(bytes).unwrap());
                    let zip = std::fs::read(out.join("pm.zip")).unwrap();
                    if array != zip || size != zip.len() {
                        failures.push(format!("{}: platformManifest.c does not hold pm.zip", name));
                    }
                }
            }
            size => {
                let crc = parts.next().unwrap();
                let actual = format!("{} {:08x}", bytes.len(), sedona::util::crc32::crc32(&bytes));
                if actual != format!("{} {}", size, crc) {
                    failures.push(format!("{}: copied file {} differs", name, rel));
                }
            }
        }
    }
    let extra: Vec<&String> = actual_files.keys().filter(|k| !expected_names.contains(k)).collect();
    if !extra.is_empty() {
        failures.push(format!("{}: unexpected staged files {:?}", name, extra));
    }
    failures
}

#[test]
fn staged_trees_match_original() {
    let root = common::repo_root();
    assert!(
        root.join("reference/sedona/src/native/vm").is_dir(),
        "reference/sedona/src/native missing (run scripts/setup-reference.sh)"
    );
    let home = build_home(&root);
    let data = root.join("crates/sedonac/tests/data/platform/cases");
    let unix = "platforms/src/generic/unix/generic-unix.xml";
    let win = "platforms/src/generic/win32/generic-win32.xml";
    // the cases of gen-platform.sh
    let cases: &[(&str, &[&str])] = &[
        ("unix", &["-outDir", "$OUT", unix]),
        ("unix-sim", &["-stageSim", "-outDir", "$OUT", unix]),
        ("unix-v", &["-v", "-outDir", "$OUT", unix]),
        ("win32", &["-outDir", "$OUT", win]),
        ("win32-sim", &["-stageSim", "-outDir", "$OUT", win]),
        ("stubs", &["-stageSim", "-v", "-outDir", "$OUT", "fixtures/stubs.xml"]),
        ("noid", &["-outDir", "$OUT", "fixtures/noid.xml"]),
        ("nooutdir", &[unix]),
        ("badpath", &["-outDir", "$OUT", "fixtures/badpath.xml"]),
        ("missingsrc", &["-outDir", "$OUT", "fixtures/missingsrc.xml"]),
        ("emptydir", &["-outDir", "$OUT", "fixtures/emptydir.xml"]),
        ("nofile", &["-outDir", "$OUT", "fixtures/nofile.xml"]),
        ("missingkit", &["-outDir", "$OUT", "fixtures/missingkit.xml"]),
        ("badvendor", &["-outDir", "$OUT", "fixtures/badvendor.xml"]),
        ("badprefix", &["-outDir", "$OUT", "fixtures/badprefix.xml"]),
        ("badendian", &["-outDir", "$OUT", "fixtures/badendian.xml"]),
        ("badinclude", &["-outDir", "$OUT", "fixtures/badinclude.xml"]),
        ("badid", &["-outDir", "$OUT", "fixtures/badid.xml"]),
        // java.io.File normalization of -outDir and of nativeSource paths
        ("normpath", &["-v", "-outDir", "$OUT//", "fixtures/normpath.xml"]),
        ("outdirslash", &["-outDir", "$OUT/", unix]),
    ];
    let mut failures = Vec::new();
    for (name, args) in cases {
        failures.extend(check_case(&home, &data.join(name), args));
    }

    // GenNativeTable failures: the datetimeStd kit replaced by a variant
    let kit_name = "datetimeStd-fc5628d7-1.2.29.kit";
    let kit = home.join("kits/datetimeStd").join(kit_name);
    let saved = std::fs::read(&kit).unwrap();
    for v in ["noid", "bigmethod", "bigkit", "negmethod"] {
        std::fs::copy(root.join("crates/sedonac/tests/data/platform/kits").join(v).join(kit_name), &kit).unwrap();
        let name = format!("natives-{}", v);
        failures.extend(check_case(&home, &data.join(&name), &["-outDir", "$OUT", "fixtures/natives.xml"]));
    }
    std::fs::write(&kit, saved).unwrap();
    let _ = std::fs::remove_dir_all(home.parent().unwrap());
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
