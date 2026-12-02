//! `sedonac.Main` (`sedonac::cli`): the command line output and exit codes, compared with
//! the original's.
//!
//! The expected outputs in `tests/data/namespace/cli/*.out` were recorded from
//! `java sedonac.Main` by `tests/java/gen-namespace.sh` (stdout, then `exit=<code>`), with
//! the Sedona home written as `$HOME`, the working directory as `$CWD` and the repository
//! as `$ROOT`; stack frames of printed exceptions are dropped (the port prints only the
//! exception's first line).  The `-ver`
//! lines `java.home` / `java.version` have no counterpart in the port (see `sedona::env`)
//! and are not recorded.

mod common;

use std::path::Path;
use std::process::Command;

fn check(name: &str, args: &[&str]) {
    let home = common::golden_home();
    let cwd = std::env::temp_dir().join(format!("sedonac-cli-cwd-{}", std::process::id()));
    std::fs::create_dir_all(&cwd).unwrap();
    let cwd = cwd.canonicalize().unwrap();
    let root = common::repo_root().to_string_lossy().into_owned();
    // `$ROOT` / `$CWD` in an argument stand for the repository root / working directory
    let args: Vec<String> =
        args.iter().map(|a| a.replace("$ROOT", &root).replace("$CWD", &cwd.to_string_lossy())).collect();
    let out = Command::new(env!("CARGO_BIN_EXE_sedonac"))
        .args(&args)
        .current_dir(&cwd)
        .env("SEDONA_HOME", home)
        .output()
        .unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    let actual = format!(
        "{}exit={}\n",
        stdout
            .replace(&home.to_string_lossy().into_owned(), "$HOME")
            .replace(&cwd.to_string_lossy().into_owned(), "$CWD")
            .replace(&root, "$ROOT"),
        out.status.code().unwrap()
    );
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/namespace/cli").join(format!("{}.out", name));
    let expected = std::fs::read_to_string(&p).unwrap();
    assert_eq!(actual, expected, "{} {:?}", name, args);
}

#[test]
fn usage() {
    check("noargs", &[]);
    check("help", &["-?"]);
    check("help2", &["-help"]);
}

#[test]
fn version() {
    check("ver", &["-ver"]);
}

#[test]
fn bad_arguments() {
    check("bad-option", &["-bogus"]);
    check("missing-outdir", &["-outDir"]);
    check("missing-kitversion", &["x.xml", "-kitVersion"]);
    check("no-input", &["-v"]);
}

#[test]
fn missing_input() {
    check("missing-input", &["does/not/exist.xml"]);
    check("extra-arg", &["does/not/exist.xml", "extra.xml"]);
    check("bad-input-dir", &["."]);
}

#[test]
fn bad_kit_version() {
    // new Version("abc") throws out of doMain: main prints the stack trace (stderr) and
    // never reaches System.exit, so the exit code is 0
    check("bad-kitversion", &["x.xml", "-kitVersion", "abc"]);
}

#[test]
fn class_name_dispatch() {
    check("userutil", &["sedona.util.UserUtil", "brian", "pass"]);
    check("userutil-usage", &["sedona.util.UserUtil"]);
    check("no-such-class", &["sedona.NoSuchClass", "a", "b"]);
    check("main-recursive", &["sedonac.Main", "-bogus"]);
}

#[test]
fn compile_summary() {
    check("failed", &["$ROOT/crates/sedonac/tests/data/namespace/kits/missingdep/kit.xml"]);
}

/// The "*** Success with N warning(s) ***" summary of a whole image compile.
#[test]
fn success_summary() {
    check("success-image", &["$ROOT/crates/sedonac/tests/data/namespace/scode/img-deprecated.xml", "-outDir", "$CWD/out"]);
}

#[test]
fn internal_error() {
    // a dependency cycle between installed kits: the original's StackOverflowError
    check("internal-error", &["$ROOT/crates/sedonac/tests/data/namespace/kits/cycle/kit.xml"]);
    // nothing but the Java exception on stderr (no Rust panic message)
    let out = Command::new(env!("CARGO_BIN_EXE_sedonac"))
        .arg(common::repo_root().join("crates/sedonac/tests/data/namespace/kits/cycle/kit.xml"))
        .env("SEDONA_HOME", common::golden_home())
        .output()
        .unwrap();
    assert_eq!(String::from_utf8(out.stderr).unwrap(), "java.lang.StackOverflowError\n");
}
