//! Track C2 error corpus through the command line: `sedonac <kit.xml>` on every kit of
//! `tests/data/frontend/static-cases` that the original stops on before `Assemble`
//! (errors from `CheckErrors`, `NormalizeExpr`, `ResolveNatives`, `StaticAnalysis`, the
//! analyses' warnings, and internal errors) prints exactly what the original prints.
//!
//! The expected outputs in `tests/data/frontend/static-cli/*.out` were recorded from
//! `java sedonac.Main` (stdout, then `exit=<code>`) by
//!
//! ```sh
//! crates/sedonac/tests/java/gen-static-cli.sh     # from the repository root
//! ```
//!
//! with the Sedona home written as `$HOME` and the repository as `$ROOT`; stack frames of
//! printed exceptions are dropped (the port prints only the exception's first line).

mod common;

use std::process::Command;

#[test]
fn static_cases_cli() {
    let home = common::golden_home();
    let root = common::repo_root();
    let root_s = root.to_string_lossy().into_owned();
    let cwd = std::env::temp_dir().join(format!("sedonac-sa-cli-cwd-{}", std::process::id()));
    std::fs::create_dir_all(&cwd).unwrap();
    let expected_dir = root.join("crates/sedonac/tests/data/frontend/static-cli");
    let mut names: Vec<String> = std::fs::read_dir(&expected_dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".out"))
        .map(|n| n.trim_end_matches(".out").to_string())
        .collect();
    names.sort();
    assert!(!names.is_empty());

    let mut failures = Vec::new();
    for name in &names {
        let kit = root.join("crates/sedonac/tests/data/frontend/static-cases").join(name).join("kit.xml");
        let out = Command::new(env!("CARGO_BIN_EXE_sedonac"))
            .arg(&kit)
            .current_dir(&cwd)
            .env("SEDONA_HOME", home)
            .output()
            .unwrap();
        let stdout = String::from_utf8(out.stdout).unwrap();
        let actual = format!(
            "{}exit={}\n",
            stdout.replace(&home.to_string_lossy().into_owned(), "$HOME").replace(&root_s, "$ROOT"),
            out.status.code().unwrap()
        );
        let expected = std::fs::read_to_string(expected_dir.join(format!("{}.out", name))).unwrap();
        if actual != expected {
            failures.push(format!("{}:\n--- expected\n{}--- actual\n{}", name, expected, actual));
        }
    }
    assert!(failures.is_empty(), "{} of {} differ:\n{}", failures.len(), names.len(), failures.join("\n"));
}
