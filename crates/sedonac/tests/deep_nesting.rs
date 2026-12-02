//! Behaviour of the `sedonac` binary that only shows end to end: Java's caught
//! `StackOverflowError` on deeply nested source (`sedonac::java_stack`), `System.out`
//! ignoring a closed pipe, and `<target name="/a">` in a `dir.xml`.
//!
//! The expected outputs were checked against the original `sedonac` (Java 21); the stack
//! frames Java prints after `java.lang.StackOverflowError` are not reproduced.

mod common;

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sedonac-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// A kit `testDeep` in `dir` with one class whose method body is `body`.
fn write_kit(dir: &Path, method: &str) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(
        dir.join("kit.xml"),
        "<sedonaKit name=\"testDeep\" vendor=\"Test\" description=\"deep\">\n  <depend on=\"sys 1.2+\" />\n  <source dir=\".\"/>\n</sedonaKit>\n",
    )
    .unwrap();
    std::fs::write(dir.join("Foo.sedona"), format!("class Foo\n{{\n  {}\n}}\n", method)).unwrap();
}

/// Run sedonac on `input`, returning (stdout, stderr, exit code).
fn run(dir: &Path, input: &Path) -> (String, String, i32) {
    let out = Command::new(env!("CARGO_BIN_EXE_sedonac"))
        .arg("-outDir")
        .arg(dir.join("out"))
        .arg(input)
        .env("SEDONA_HOME", common::golden_home())
        .output()
        .unwrap();
    (String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned(), out.status.code().unwrap_or(-1))
}

const OVERFLOW_OUT: &str = "  Parse [1 files]\nInternal compiler error\njava.lang.StackOverflowError\n";

fn check(name: &str, method: &str, overflow: bool) {
    let dir = temp_dir(name);
    write_kit(&dir.join("kit"), method);
    let (stdout, stderr, code) = run(&dir, &dir.join("kit/kit.xml"));
    if overflow {
        assert_eq!(stdout, OVERFLOW_OUT, "{}", name);
        assert_eq!(stderr, "java.lang.StackOverflowError\n", "{}", name);
        assert_eq!(code, 1, "{}", name);
    } else {
        assert!(stdout.ends_with("*** Success! ***\n"), "{}: {}{}", name, stdout, stderr);
        assert_eq!(code, 0, "{}", name);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

fn parens(n: usize) -> String {
    format!("static int f() {{ return {}1{} }}", "(".repeat(n), ")".repeat(n))
}

fn plus_chain(n: usize) -> String {
    format!("static int f(int a) {{ return {} }}", vec!["a"; n].join("+"))
}

fn nested_ifs(n: usize) -> String {
    format!("static void f() {{ {}{} }}", "if (true) { ".repeat(n), "}".repeat(n))
}

/// Java compiles 1077 nested parentheses and overflows in `Parser.expr` from ~1085.
#[test]
fn nested_parentheses() {
    check("paren-ok", &parens(1000), false);
    check("paren-overflow", &parens(1100), true);
    // far past any limit: still Java's error, never a Rust stack overflow abort
    check("paren-huge", &parens(200_000), true);
}

/// `a+a+...+a`: Java overflows in `CodeAsm` from ~4573 terms.
#[test]
fn long_binary_chain() {
    check("plus-ok", &plus_chain(4500), false);
    check("plus-overflow", &plus_chain(4600), true);
    check("plus-huge", &plus_chain(300_000), true);
}

/// Nested `if`: Java overflows in `ControlFlowGraph` from ~2464 levels.
#[test]
fn nested_statements() {
    check("if-ok", &nested_ifs(2400), false);
    check("if-overflow", &nested_ifs(2500), true);
    check("if-huge", &nested_ifs(200_000), true);
}

/// `!!...!true`: the parser's unary recursion is guarded too.
#[test]
fn long_unary_chain() {
    check("not-huge", &format!("static bool f() {{ return {}true }}", "!".repeat(500_000)), true);
}

/// `new File(xmlDir, "/a")` appends the name to the directory of the dir.xml.
#[test]
fn dir_xml_absolute_target_name() {
    let dir = temp_dir("dir-abs");
    write_kit(&dir.join("a"), "static int f() { return 1 }");
    std::fs::write(dir.join("dir.xml"), "<sedonaDir>\n  <target name=\"/a\"/>\n</sedonaDir>\n").unwrap();
    let (stdout, _, code) = run(&dir, &dir.join("dir.xml"));
    assert!(stdout.starts_with("Compile [/a]\n"), "{}", stdout);
    assert!(stdout.ends_with("\n*** Success! ***\n"), "{}", stdout);
    assert_eq!(code, 0);
    let _ = std::fs::remove_dir_all(&dir);
}

fn kit_files(dir: &Path) -> usize {
    let mut n = 0;
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            n += kit_files(&p);
        } else if p.extension().is_some_and(|x| x == "kit") {
            n += 1;
        }
    }
    n
}

/// `System.out` ignores a closed pipe: `sedonac dir.xml | head -1` still compiles every
/// target and exits 0.
#[test]
fn closed_stdout_pipe() {
    let dir = temp_dir("pipe");
    write_kit(&dir.join("a"), "static int f() { return 1 }");
    let b = dir.join("b");
    write_kit(&b, "static int f() { return 2 }");
    std::fs::write(b.join("kit.xml"), std::fs::read_to_string(b.join("kit.xml")).unwrap().replace("testDeep", "testDeep2")).unwrap();
    std::fs::write(dir.join("dir.xml"), "<sedonaDir>\n  <target name=\"a\"/>\n  <target name=\"b\"/>\n</sedonaDir>\n").unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_sedonac"))
        .arg("-outDir")
        .arg(dir.join("out"))
        .arg(dir.join("dir.xml"))
        .env("SEDONA_HOME", common::golden_home())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // close the pipe before sedonac writes anything: every write gets EPIPE
    drop(child.stdout.take());
    let mut stderr = String::new();
    child.stderr.take().unwrap().read_to_string(&mut stderr).unwrap();
    let status = child.wait().unwrap();
    assert_eq!(stderr, "");
    assert_eq!(status.code(), Some(0));
    // both kits were written
    assert_eq!(kit_files(&dir.join("out")), 2);
    let _ = std::fs::remove_dir_all(&dir);
}
