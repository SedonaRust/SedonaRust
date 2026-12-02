//! Documentation gate (`compileDocs`: `TableOfContents`, `CheckHtmlLinks`): `sedonac` on
//! the repository's `doc/toc.xml` and on the fixtures in `tests/data/docs` (`links`: link
//! checking, `tocerr`: unmapped / incomplete chapters, `badtoc.xml`) with `-doc`, `-md`,
//! `-www`, `-v`, compared with the original's stdout, exit code and output files.
//!
//! The expected data in `tests/data/docs/cases` was recorded by
//! `crates/sedonac/tests/java/gen-docs.sh` (run from the repository root).  The kit list
//! of `api.html` comes from `KitDb.kits()`, i.e. directory order, which depends on the
//! file system; its `<li>` lines are compared as a sorted list, and their order is checked
//! against the directory order of the test home's `kits` (`File.listFiles()`).

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

fn copy_dir(from: &Path, to: &Path, skip: Option<&str>) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        if skip.is_some_and(|s| path.file_name().unwrap() == s) {
            continue;
        }
        let dest = to.join(path.file_name().unwrap());
        if path.is_dir() {
            copy_dir(&path, &dest, None);
        } else {
            std::fs::copy(&path, &dest).unwrap();
        }
    }
}

fn build_home(root: &Path) -> PathBuf {
    let tmp = std::env::temp_dir().join(format!("sedonac-gate-docs-{}", std::process::id()));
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
    copy_dir(&root.join("doc"), &home.join("doc"), None);
    copy_dir(&root.join("crates/sedonac/tests/data/docs"), &home.join("docs"), Some("cases"));
    home.canonicalize().unwrap()
}

fn files(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut acc = BTreeMap::new();
    if dir.is_dir() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            acc.insert(path.file_name().unwrap().to_string_lossy().into_owned(), std::fs::read(&path).unwrap());
        }
    }
    acc
}

/// `api.html` with its kit lines sorted.
fn normalize_api(bytes: &[u8]) -> String {
    let s = String::from_utf8(bytes.to_vec()).unwrap();
    let mut out = Vec::new();
    let mut kits = Vec::new();
    for line in s.split_inclusive('\n') {
        if line.starts_with("  <li><b><a href='") {
            kits.push(line);
        } else {
            kits.sort();
            out.append(&mut kits);
            out.push(line);
        }
    }
    kits.sort();
    out.append(&mut kits);
    out.concat()
}

/// The kit names of the `<li>` lines of `api.html`, in order.
fn api_kits(bytes: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(bytes)
        .lines()
        .filter_map(|l| l.strip_prefix("  <li><b><a href='"))
        .map(|l| l.split('/').next().unwrap().to_string())
        .collect()
}

/// `KitDb.kits()` of the test home: the directories of `kits`, in directory order.
fn home_kits(home: &Path) -> Vec<String> {
    std::fs::read_dir(home.join("kits"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_dir())
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect()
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

    let expected_files = files(&case_dir.join("out"));
    let actual_files = files(&out);
    let names: Vec<&String> = expected_files.keys().collect();
    if names != actual_files.keys().collect::<Vec<_>>() {
        failures.push(format!("{}: output files {:?} != {:?}", name, actual_files.keys().collect::<Vec<_>>(), names));
    }
    for (file, bytes) in &expected_files {
        let Some(actual) = actual_files.get(file) else { continue };
        let same = if file == "api.html" {
            let order = api_kits(actual);
            let listed: Vec<String> = home_kits(home).into_iter().filter(|k| order.contains(k)).collect();
            if order != listed {
                failures.push(format!("{}: api.html kit order {:?} != directory order {:?}", name, order, listed));
            }
            normalize_api(bytes) == normalize_api(actual)
        } else {
            bytes == actual
        };
        if !same {
            failures.push(format!(
                "{}: {} differs\n--- expected\n{}--- actual\n{}",
                name,
                file,
                String::from_utf8_lossy(bytes),
                String::from_utf8_lossy(actual)
            ));
        }
    }
    failures
}

#[test]
fn compile_docs_matches_original() {
    let root = common::repo_root();
    let home = build_home(&root);
    let data = root.join("crates/sedonac/tests/data/docs/cases");
    // the cases of gen-docs.sh
    let cases: &[(&str, &[&str])] = &[
        ("doc-none", &["-outDir", "$OUT", "doc/toc.xml"]),
        ("doc-doc", &["-doc", "-outDir", "$OUT", "doc/toc.xml"]),
        ("doc-md", &["-md", "-outDir", "$OUT", "doc/toc.xml"]),
        ("doc-all", &["-doc", "-md", "-www", "-v", "-outDir", "$OUT", "doc/toc.xml"]),
        ("links", &["-doc", "-outDir", "$OUT", "docs/links/toc.xml"]),
        ("links-www", &["-doc", "-www", "-md", "-v", "-outDir", "$OUT", "docs/links/toc.xml"]),
        ("tocerr", &["-doc", "-outDir", "$OUT", "docs/tocerr/toc.xml"]),
        ("badtoc", &["-doc", "-outDir", "$OUT", "docs/badtoc.xml"]),
    ];
    let mut failures = Vec::new();
    for (name, args) in cases {
        failures.extend(check_case(&home, &data.join(name), args));
    }
    let _ = std::fs::remove_dir_all(home.parent().unwrap());
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
