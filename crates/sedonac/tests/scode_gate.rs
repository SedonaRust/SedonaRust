//! The scode gate (track E, image compile): `scode/*.xml` compiled against the golden kits
//! must give byte-identical images, the same command line output, and the same `-layout`
//! dump as the original.
//!
//! Expected data (`tests/data/scode`) was recorded from the original `sedonac.jar` by
//!
//! ```sh
//! crates/sedonac/tests/java/gen-scode.sh      # from the repository root
//! ```
//!
//! which installs `testdata/golden/kits` (plus `tests/data/scode/kits`: the
//! `communityWebServer` kit that `webServer.xml` needs and that has no golden kit, compiled
//! from `src/kits` by the original) in a temporary Sedona home and runs
//! `java sedonac.Main [-layout] -outDir <out> <repo>/scode/<name>.xml`.  `x86-test.scode`
//! and `platUnix.scode` are also compared with `testdata/golden/scode` directly.
//!
//! The kits are the golden ones, not kits compiled by the Rust port (that is the kit
//! gate's job), so this gate depends only on the IR reader and the image pipeline.
//!
//! `svm_runs_the_rust_x86_test_image` (ignored by default) runs the Rust VM (0 failures)
//! (`target/release/svm`, build it first with `cargo build --release -p sedona-vm`) on the
//! image the port produced: `cargo test -p sedonac --test scode_gate -- --ignored`.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

/// A Sedona home with the golden kits and `tests/data/scode/kits`, created once per test
/// process.
fn home() -> &'static Path {
    static HOME: OnceLock<PathBuf> = OnceLock::new();
    HOME.get_or_init(|| {
        let root = common::repo_root();
        let home = std::env::temp_dir().join(format!("sedonac-scode-home-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join("lib")).unwrap();
        std::fs::copy(root.join("lib/sedona.properties"), home.join("lib/sedona.properties")).unwrap();
        for dir in [root.join("testdata/golden/kits"), root.join("crates/sedonac/tests/data/scode/kits")] {
            for entry in std::fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                let file = path.file_name().unwrap().to_string_lossy().into_owned();
                if !file.ends_with(".kit") {
                    continue;
                }
                let name = file.split('-').next().unwrap().to_string();
                let to = home.join("kits").join(&name);
                std::fs::create_dir_all(&to).unwrap();
                std::fs::copy(&path, to.join(&file)).unwrap();
            }
        }
        home.canonicalize().unwrap()
    })
}

fn data_dir() -> PathBuf {
    common::repo_root().join("crates/sedonac/tests/data/scode")
}

/// Run the port's `sedonac [-layout] -outDir <tmp> <repo>/scode/<name>.xml`; returns the
/// normalized stdout (`exit=<code>` appended) and the output directory.
fn run(name: &str, layout: bool) -> (String, PathBuf) {
    run_input(&common::repo_root().join("scode").join(format!("{}.xml", name)), layout)
}

fn run_input(input: &Path, layout: bool) -> (String, PathBuf) {
    let home = home();
    let root = common::repo_root();
    let name = input.file_stem().unwrap().to_string_lossy().into_owned();
    let out = std::env::temp_dir().join(format!("sedonac-scode-out-{}-{}-{}", std::process::id(), name, layout));
    let _ = std::fs::remove_dir_all(&out);
    std::fs::create_dir_all(&out).unwrap();
    let out = out.canonicalize().unwrap();

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_sedonac"));
    if layout {
        cmd.arg("-layout");
    }
    let result = cmd.arg("-outDir").arg(&out).arg(&input).env("SEDONA_HOME", home).output().unwrap();
    let stdout = String::from_utf8(result.stdout).unwrap();
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert!(!stderr.contains("panicked at"), "{}: {}", name, stderr);
    let actual = format!(
        "{}exit={}\n",
        stdout
            .replace(&home.to_string_lossy().into_owned(), "$HOME")
            .replace(&out.to_string_lossy().into_owned(), "$OUT")
            .replace(&root.join("scode").to_string_lossy().into_owned(), "$SCODE")
            .replace(&data_dir().join("inputs").to_string_lossy().into_owned(), "$IN"),
        result.status.code().unwrap_or(-1)
    );
    (actual, out)
}

/// Assert two images are equal, reporting the first differing offset.
fn assert_same_bytes(name: &str, actual: &[u8], expected: &[u8]) {
    if actual == expected {
        return;
    }
    let first = actual.iter().zip(expected).position(|(a, b)| a != b).unwrap_or(actual.len().min(expected.len()));
    panic!("{}: image differs at offset {} (0x{:x}); sizes {} vs {} (expected)", name, first, first, actual.len(), expected.len());
}

fn check(name: &str, golden: Option<&str>) {
    let (stdout, out) = run(name, false);
    let expected = std::fs::read_to_string(data_dir().join(format!("{}.out", name))).unwrap();
    let image = std::fs::read(out.join(format!("{}.scode", name)));

    let expected_image = std::fs::read(data_dir().join(format!("{}.scode", name))).unwrap();
    let image = image.unwrap_or_else(|e| panic!("{}: no image ({}); output:\n{}", name, e, stdout));
    assert_same_bytes(name, &image, &expected_image);
    if let Some(golden) = golden {
        let golden = std::fs::read(common::repo_root().join("testdata/golden/scode").join(golden)).unwrap();
        assert_same_bytes(name, &image, &golden);
    }
    assert_eq!(stdout, expected, "{}: command line output", name);
}

fn check_layout(name: &str) {
    let (stdout, _) = run(name, true);
    let expected = std::fs::read_to_string(data_dir().join(format!("{}-layout.out", name))).unwrap();
    if stdout != expected {
        let line = stdout.lines().zip(expected.lines()).position(|(a, b)| a != b);
        panic!("{}: -layout output differs at line {:?}\n--- actual ---\n{}", name, line.map(|l| l + 1), stdout);
    }
}

#[test]
fn x86_test_matches_golden() {
    check("x86-test", Some("x86-test.scode"));
}

#[test]
fn plat_unix_matches_golden() {
    check("platUnix", Some("platUnix.scode"));
}

#[test]
fn plat_win32_matches_original() {
    check("platWin32", None);
}

#[test]
fn web_server_matches_original() {
    check("webServer", None);
}

#[test]
fn x86_test_layout() {
    check_layout("x86-test");
}

#[test]
fn plat_unix_layout() {
    check_layout("platUnix");
}

#[test]
fn plat_win32_layout() {
    check_layout("platWin32");
}

#[test]
fn web_server_layout() {
    check_layout("webServer");
}

/// `tests/data/scode/inputs/*.xml`: big endian, `armDouble`, block size 2, block size 8 with
/// 8-byte refs (an internal error in the original), `sys` alone, and error cases, among
/// them block sizes 3, 0, -4 and 300 (internal errors: a message-less
/// `IllegalStateException`, `/ by zero`, and an `i8 not aligned` `RuntimeException`).  The
/// image (if any) and the command line output must match the original's.
#[test]
fn extra_inputs_match_original() {
    let dir = data_dir().join("inputs");
    let mut inputs: Vec<PathBuf> =
        std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "xml")).collect();
    inputs.sort();
    assert!(inputs.len() >= 9);
    for input in inputs {
        let name = input.file_stem().unwrap().to_string_lossy().into_owned();
        let (stdout, out) = run_input(&input, false);
        let expected = std::fs::read_to_string(dir.join(format!("{}.out", name))).unwrap();
        assert_eq!(stdout, expected, "{}: command line output", name);
        let expected_image = std::fs::read(dir.join(format!("{}.scode", name))).ok();
        let image = std::fs::read(out.join(format!("{}.scode", name))).ok();
        match (image, expected_image) {
            (Some(a), Some(e)) => assert_same_bytes(&name, &a, &e),
            (None, None) => {}
            (a, e) => panic!("{}: image written by port: {}, by original: {}", name, a.is_some(), e.is_some()),
        }
    }
}

/// The VM on the port's image: the Rust VM runs `x86-test.scode` with `-test` and reports
/// "Assert Failures  = 0".  The image is byte-identical to the golden one, so anything
/// else is the VM's (`crates/svm`).  The exact success counts are `scripts/vm-gate.sh`'s
/// job: a few tests (pricomp, `timing::TimerTest`) count polling cycles, so their counts
/// depend on how late sleeps return on the host.
#[test]
#[ignore = "slow (minutes); needs target/release/svm (cargo build --release -p sedona-vm)"]
fn svm_runs_the_rust_x86_test_image() {
    let svm = common::repo_root().join("target/release/svm");
    assert!(svm.exists(), "build the VM first: cargo build --release -p sedona-vm");
    let (_, out) = run("x86-test", false);
    let cwd = out.join("svm-cwd");
    std::fs::create_dir_all(&cwd).unwrap();
    // x86-test binds TCP 1972 / UDP 1973: hold the machine-wide VM lock while it runs
    let _lock = sedonac::test::abstract_sox_test::VmLock::acquire();
    let result = Command::new(&svm).arg(out.join("x86-test.scode")).arg("-test").current_dir(&cwd).output().unwrap();
    let stdout = String::from_utf8_lossy(&result.stdout).into_owned();
    let tail = || stdout.lines().rev().take(10).collect::<Vec<_>>().join("\n");
    assert!(result.status.success(), "svm exit {:?}, output tail:\n{}", result.status, tail());
    assert!(stdout.lines().any(|l| l.starts_with("Assert Successes")), "no assert counts, output tail:\n{}", tail());
    assert!(stdout.lines().any(|l| l.trim_end() == "Assert Failures  = 0"), "output tail:\n{}", tail());
}
