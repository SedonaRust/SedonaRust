//! `CompileDir` gate: `<sedonaDir>` files whose targets are app conversions, a nested
//! directory and failing targets (`tests/data/compile_dir/fixtures`), compared with the
//! original's stdout, exit code and output files.  The kit targets of `src/kits/dir.xml`
//! need the kit pipeline and are not covered here.
//!
//! The expected data in `tests/data/compile_dir/cases` was recorded by
//! `crates/sedonac/tests/java/gen-compile-dir.sh` (run from the repository root).

mod common;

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
    let tmp = std::env::temp_dir().join(format!("sedonac-gate-compile-dir-{}", std::process::id()));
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
    copy_dir(&root.join("crates/sedonac/tests/data/compile_dir/fixtures"), &home.join("cd"));
    for app in ["test.sax", "platUnix.sax"] {
        std::fs::copy(root.join("apps").join(app), home.join("cd").join(app)).unwrap();
    }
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

#[test]
fn compile_dir_matches_original() {
    let root = common::repo_root();
    let home = build_home(&root);
    let data = root.join("crates/sedonac/tests/data/compile_dir/cases");
    // the cases of gen-compile-dir.sh
    let cases: &[(&str, &str)] = &[
        ("dir", "cd/dir.xml"),
        ("dirinput", "cd"),
        ("nested", "cd/sub/dir.xml"),
        ("bad", "cd/bad.xml"),
        ("noname", "cd/noname.xml"),
    ];
    let mut failures = Vec::new();
    for (name, input) in cases {
        let out = home.parent().unwrap().join("out").join(name);
        std::fs::create_dir_all(&out).unwrap();
        let result = Command::new(env!("CARGO_BIN_EXE_sedonac"))
            .args(["-outDir", &out.to_string_lossy(), input])
            .current_dir(&home)
            .env("SEDONA_HOME", &home)
            .output()
            .unwrap();
        let stdout = String::from_utf8(result.stdout).unwrap();
        let actual = format!(
            "{}exit={}\n",
            stdout.replace(&out.to_string_lossy().into_owned(), "$OUT").replace(&home.to_string_lossy().into_owned(), "$HOME"),
            result.status.code().unwrap()
        );
        let case = data.join(name);
        let expected = std::fs::read_to_string(case.join("stdout.txt")).unwrap();
        if actual != expected {
            failures.push(format!("{}: stdout\n--- expected\n{}--- actual\n{}", name, expected, actual));
        }
        if files(&case.join("out")) != files(&out) {
            failures.push(format!("{}: output files differ", name));
        }
    }
    let _ = std::fs::remove_dir_all(home.parent().unwrap());
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
