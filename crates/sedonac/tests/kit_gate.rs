//! The kit gate (track D, kit back end: `Assemble`, `FieldLayout`, `BuildManifest`,
//! `OptimizeIr`, `WriteKit`, `WriteDoc`, `WriteMd`).
//!
//! * `kit_gate`: compile every target of `src/kits/dir.xml`, in its order, with the Rust
//!   `sedonac` into a temporary Sedona home (`-outDir <home>`, so each kit compiles against
//!   the kits compiled before it), then compare every produced `.kit` with
//!   `testdata/golden/kits` (zip entry list and order, and every entry's bytes; only
//!   `buildHost` / `buildTime` in `manifest.xml` may differ) and every manifest with
//!   `testdata/golden/manifests` (same exception).
//! * `kit_back_end_matches_original`: the cases recorded from the original `sedonac.jar` by
//!   `crates/sedonac/tests/java/gen-kit-gate.sh` (run from the repository root) in
//!   `tests/data/kitgate/cases`: `-doc` / `-md` (`-www`, `-v`) for sys, control and inet,
//!   `-noOptimize`, `-kitVersion`, and the CodeAsm errors of the fixture kit
//!   `tests/data/kitgate/src/asmerr` (a sparse switch leaves its loop on the loop stack,
//!   so a later `continue` reports "continue outside of loop").  Compares stdout (+ exit code) and the files written to
//!   the output directory (`.kit` files by entries as above, manifests modulo
//!   `buildHost` / `buildTime`, the rest byte for byte).  The `-v` output lists the source
//!   files in `File.listFiles()` order, i.e. the file system's directory order, and
//!   `WriteMd`'s `Delete [...]` lines follow the order of the files `WriteDoc` created; the
//!   stdout comparison sorts those runs of lines (`dir_order_insensitive`) so the recording
//!   also holds on another file system.

mod common;

use sedona::util::zip::ZipFile;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

/// A fresh Sedona home in the temp directory with `lib/sedona.properties`; with `golden`
/// the golden kits are installed under `kits/`.
fn make_home(tag: &str, golden: bool) -> PathBuf {
    let root = common::repo_root();
    let tmp = std::env::temp_dir().join(format!("sedonac-kit-gate-{}-{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let home = tmp.join("home");
    std::fs::create_dir_all(home.join("lib")).unwrap();
    std::fs::copy(root.join("lib/sedona.properties"), home.join("lib/sedona.properties")).unwrap();
    if golden {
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
    }
    home.canonicalize().unwrap()
}

fn sedonac(home: &Path, args: &[String]) -> (String, i32) {
    let result = Command::new(env!("CARGO_BIN_EXE_sedonac")).args(args).current_dir(home).env("SEDONA_HOME", home).output().unwrap();
    (String::from_utf8_lossy(&result.stdout).into_owned(), result.status.code().unwrap_or(-1))
}

/// Blank out the `buildHost` / `buildTime` attribute values of a manifest.
fn strip_build(bytes: &[u8]) -> String {
    let s = String::from_utf8_lossy(bytes).into_owned();
    let mut out = String::with_capacity(s.len());
    let mut rest = s.as_str();
    'outer: loop {
        for attr in ["buildHost=\"", "buildTime=\""] {
            if let Some(i) = rest.find(attr) {
                // take the earliest of the two
                let other = if attr.starts_with("buildHost") { "buildTime=\"" } else { "buildHost=\"" };
                if rest.find(other).is_some_and(|j| j < i) {
                    continue;
                }
                let start = i + attr.len();
                out.push_str(&rest[..start]);
                let end = rest[start..].find('"').map_or(rest.len(), |e| start + e);
                rest = &rest[end..];
                continue 'outer;
            }
        }
        out.push_str(rest);
        break;
    }
    out
}

/// Compare two kit zips: entry list and order, entry contents (manifest modulo build
/// host / time).  Returns the differences.
fn compare_kits(expected: &Path, actual: &Path) -> Vec<String> {
    let label = expected.file_name().unwrap().to_string_lossy().into_owned();
    let e = ZipFile::open(expected).unwrap();
    let a = match ZipFile::open(actual) {
        Ok(a) => a,
        Err(err) => return vec![format!("{}: cannot open {}: {}", label, actual.display(), err)],
    };
    let en: Vec<&str> = e.entries().iter().map(|x| x.name.as_str()).collect();
    let an: Vec<&str> = a.entries().iter().map(|x| x.name.as_str()).collect();
    let mut failures = Vec::new();
    if en != an {
        failures.push(format!("{}: entries differ\n  expected {:?}\n  actual   {:?}", label, en, an));
    }
    for entry in e.entries() {
        let Some(other) = a.get_entry(&entry.name) else { continue };
        let x = e.read(entry).unwrap();
        let y = a.read(other).unwrap();
        let same = if entry.name == "manifest.xml" { strip_build(&x) == strip_build(&y) } else { x == y };
        if !same {
            failures.push(format!(
                "{}: entry {} differs\n--- expected\n{}\n--- actual\n{}",
                label,
                entry.name,
                String::from_utf8_lossy(&x),
                String::from_utf8_lossy(&y)
            ));
        }
    }
    failures
}

/// Every file under `dir`, by path relative to it.
fn files(dir: &Path) -> BTreeMap<String, PathBuf> {
    fn walk(base: &Path, dir: &Path, acc: &mut BTreeMap<String, PathBuf>) {
        if !dir.is_dir() {
            return;
        }
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(base, &path, acc);
            } else {
                let rel = path.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/");
                acc.insert(rel, path);
            }
        }
    }
    let mut acc = BTreeMap::new();
    walk(dir, dir, &mut acc);
    acc
}

/// The targets of `src/kits/dir.xml`, in order.
fn dir_targets(root: &Path) -> Vec<PathBuf> {
    let xml = std::fs::read_to_string(root.join("src/kits/dir.xml")).unwrap();
    let mut acc = Vec::new();
    for line in xml.lines() {
        let line = line.trim();
        if line.starts_with("<!--") {
            continue;
        }
        if let Some(rest) = line.strip_prefix("<target name=\"") {
            let name = rest.split('"').next().unwrap();
            acc.push(root.join("src/kits").join(name));
        }
    }
    acc
}

#[test]
fn kit_gate() {
    let root = common::repo_root();
    let home = make_home("all", false);
    let mut failures = Vec::new();

    // compile
    for target in dir_targets(&root) {
        let target = target.canonicalize().unwrap();
        let args = vec!["-outDir".to_string(), home.to_string_lossy().into_owned(), target.to_string_lossy().into_owned()];
        let (stdout, code) = sedonac(&home, &args);
        if code != 0 || !stdout.contains("*** Success! ***") {
            failures.push(format!("{}: exit {}\n{}", target.display(), code, stdout));
        }
    }

    // kits
    let golden_kits = root.join("testdata/golden/kits");
    let mut checked = 0;
    for entry in std::fs::read_dir(&golden_kits).unwrap() {
        let path = entry.unwrap().path();
        let file = path.file_name().unwrap().to_string_lossy().into_owned();
        if !file.ends_with(".kit") {
            continue;
        }
        let name = file.split('-').next().unwrap();
        let actual = home.join("kits").join(name).join(&file);
        if !actual.is_file() {
            failures.push(format!("{}: not produced (kits/{}: {:?})", file, name, files(&home.join("kits").join(name)).keys().collect::<Vec<_>>()));
            continue;
        }
        failures.extend(compare_kits(&path, &actual));
        checked += 1;
    }
    assert_eq!(checked, 22, "golden kits checked\n{}", failures.join("\n"));

    // manifests
    let golden_manifests = files(&root.join("testdata/golden/manifests"));
    let actual_manifests = files(&home.join("manifests"));
    if golden_manifests.keys().collect::<Vec<_>>() != actual_manifests.keys().collect::<Vec<_>>() {
        failures.push(format!(
            "manifests differ: expected {:?}, actual {:?}",
            golden_manifests.keys().collect::<Vec<_>>(),
            actual_manifests.keys().collect::<Vec<_>>()
        ));
    }
    for (rel, path) in &golden_manifests {
        let Some(actual) = actual_manifests.get(rel) else { continue };
        if strip_build(&std::fs::read(path).unwrap()) != strip_build(&std::fs::read(actual).unwrap()) {
            failures.push(format!("manifest {} differs", rel));
        }
    }

    let _ = std::fs::remove_dir_all(home.parent().unwrap());
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The cases of `gen-kit-gate.sh`: name, whether only `out/api` is recorded, arguments.
const CASES: &[(&str, bool, &[&str])] = &[
    ("doc-sys", true, &["-doc", "-outDir", "$OUT", "$ROOT/src/kits/sys"]),
    ("md-sys", true, &["-md", "-outDir", "$OUT", "$ROOT/src/kits/sys"]),
    ("doc-control", true, &["-doc", "-outDir", "$OUT", "$ROOT/src/kits/control"]),
    ("md-control", true, &["-md", "-outDir", "$OUT", "$ROOT/src/kits/control"]),
    ("docmd-www-control", true, &["-doc", "-md", "-www", "-v", "-outDir", "$OUT", "$ROOT/src/kits/control/kit.xml"]),
    ("doc-www-inet", true, &["-doc", "-www", "-outDir", "$OUT", "$ROOT/src/kits/inet"]),
    ("noopt-sys", false, &["-noOptimize", "-outDir", "$OUT", "$ROOT/src/kits/sys"]),
    ("noopt-inet", false, &["-noOptimize", "-v", "-outDir", "$OUT", "$ROOT/src/kits/inet"]),
    ("kitver-datetimeStd", false, &["-kitVersion", "1.2.30", "-outDir", "$OUT", "$ROOT/src/kits/datetimeStd"]),
    ("kitver-noopt-soxcert", false, &["-kitVersion", "7.0.1", "-noOptimize", "-outDir", "$OUT", "$ROOT/src/kits/soxcert"]),
    ("asmerr", false, &["-outDir", "$OUT", "$ROOT/crates/sedonac/tests/data/kitgate/src/asmerr"]),
    ("longname-doc", true, &["-doc", "-outDir", "$OUT", "$ROOT/crates/sedonac/tests/data/kitgate/src/longname"]),
    ("longname-md", true, &["-md", "-outDir", "$OUT", "$ROOT/crates/sedonac/tests/data/kitgate/src/longname"]),
    ("joinrevert", false, &["-outDir", "$OUT", "$ROOT/crates/sedonac/tests/data/kitgate/src/joinrevert"]),
];

fn check_case(root: &Path, home: &Path, case_dir: &Path, api_only: bool, args: &[&str]) -> Vec<String> {
    let name = case_dir.file_name().unwrap().to_string_lossy().into_owned();
    let out = home.parent().unwrap().join("out").join(&name);
    let (out_s, home_s, root_s) =
        (out.to_string_lossy().into_owned(), home.to_string_lossy().into_owned(), root.to_string_lossy().into_owned());
    let args: Vec<String> = args.iter().map(|a| a.replace("$OUT", &out_s).replace("$ROOT", &root_s)).collect();
    let (stdout, code) = sedonac(home, &args);
    let actual = format!("{}exit={}\n", stdout.replace(&out_s, "$OUT").replace(&home_s, "$HOME").replace(&root_s, "$ROOT"), code);
    let mut failures = Vec::new();
    let expected = std::fs::read_to_string(case_dir.join("stdout.txt")).unwrap();
    if dir_order_insensitive(&actual) != dir_order_insensitive(&expected) {
        failures.push(format!("{}: stdout\n--- expected\n{}--- actual\n{}", name, expected, actual));
    }

    let expected_files = files(&case_dir.join("out"));
    let actual_files = files(&if api_only { out.join("api") } else { out.clone() });
    let actual_files: BTreeMap<String, PathBuf> =
        if api_only { actual_files.into_iter().map(|(k, v)| (format!("api/{}", k), v)).collect() } else { actual_files };
    if expected_files.keys().collect::<Vec<_>>() != actual_files.keys().collect::<Vec<_>>() {
        failures.push(format!(
            "{}: output files\n  expected {:?}\n  actual   {:?}",
            name,
            expected_files.keys().collect::<Vec<_>>(),
            actual_files.keys().collect::<Vec<_>>()
        ));
    }
    for (rel, path) in &expected_files {
        let Some(actual) = actual_files.get(rel) else { continue };
        if rel.ends_with(".kit") {
            failures.extend(compare_kits(path, actual).into_iter().map(|f| format!("{}: {}", name, f)));
            continue;
        }
        let (x, y) = (std::fs::read(path).unwrap(), std::fs::read(actual).unwrap());
        let same = if rel.starts_with("manifests/") { strip_build(&x) == strip_build(&y) } else { x == y };
        if !same {
            failures.push(format!(
                "{}: {} differs\n--- expected\n{}\n--- actual\n{}",
                name,
                rel,
                String::from_utf8_lossy(&x),
                String::from_utf8_lossy(&y)
            ));
        }
    }
    failures
}

#[test]
fn kit_back_end_matches_original() {
    let root = common::repo_root();
    let home = make_home("cases", true);
    let data = root.join("crates/sedonac/tests/data/kitgate/cases");
    let mut failures = Vec::new();
    for (name, api_only, args) in CASES {
        failures.extend(check_case(&root, &home, &data.join(name), *api_only, args));
    }
    let _ = std::fs::remove_dir_all(home.parent().unwrap());
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Sort each run of consecutive lines whose order is the file system's directory order:
/// the `-v` source list of `InitKitCompile` (`File.listFiles`) and the `Delete [...]` lines
/// of `FileUtil.delete` (`WriteMd` deleting the `api` dir `WriteDoc` wrote, in the order of
/// files created during the run).  The recording and the test share that order on the
/// same checkout, but not necessarily on another file system.
fn dir_order_insensitive(s: &str) -> String {
    fn key(line: &str) -> u8 {
        if line.starts_with("    Delete [") {
            1
        } else if line.starts_with("    ") && !line.starts_with("     ") && line.ends_with(".sedona") {
            2
        } else {
            0
        }
    }
    let mut out = Vec::new();
    let mut run: Vec<&str> = Vec::new();
    let mut run_key = 0;
    for line in s.split('\n') {
        let k = key(line);
        if k != run_key || k == 0 {
            run.sort_unstable();
            out.append(&mut run);
        }
        run_key = k;
        if k == 0 {
            out.push(line);
        } else {
            run.push(line);
        }
    }
    run.sort_unstable();
    out.append(&mut run);
    out.join("\n")
}

#[test]
fn dir_order_runs_sorted() {
    let s = "  InitKitCompile\n    $ROOT/b.sedona\n    $ROOT/a.sedona\n  X\n    Delete [d/z]\n    Delete [d/a]\nexit=0\n";
    assert_eq!(
        dir_order_insensitive(s),
        "  InitKitCompile\n    $ROOT/a.sedona\n    $ROOT/b.sedona\n  X\n    Delete [d/a]\n    Delete [d/z]\nexit=0\n"
    );
}

#[test]
fn strip_build_attrs() {
    let s = strip_build(b"<k\n   buildHost=\"h\"\n   buildTime=\"2026\"\n>");
    assert_eq!(s, "<k\n   buildHost=\"\"\n   buildTime=\"\"\n>");
}
