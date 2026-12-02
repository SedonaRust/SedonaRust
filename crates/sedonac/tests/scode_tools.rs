//! The standalone scode tools of `sedonac.util` (`SCodeParser`, `SCodeValidator`,
//! `SCodeGen`), run through the command line's class-name dispatch, compared with the
//! original's output recorded in `tests/data/scode/tools` by
//!
//! ```sh
//! crates/sedonac/tests/java/gen-scode.sh      # from the repository root
//! ```
//!
//! (`java -cp sedona.jar:sedonac.jar sedonac.util.<Tool> <args>`; the data directory is
//! written as `$DATA`).  `SCodeValidator` fails part way through `x86-test.scode` in the
//! original too (an alignment check on a `LoadConstStatic` argument); the recorded stdout
//! ends there.

mod common;

use std::path::PathBuf;
use std::process::Command;

fn data_dir() -> PathBuf {
    common::repo_root().join("crates/sedonac/tests/data/scode")
}

fn run_tool(args: &[&str]) -> String {
    let data = data_dir();
    let data_s = data.to_string_lossy().into_owned();
    let args: Vec<String> = args.iter().map(|a| a.replace("$DATA", &data_s)).collect();
    let out = Command::new(env!("CARGO_BIN_EXE_sedonac")).args(&args).current_dir(common::repo_root()).output().unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!stderr.contains("panicked"), "{:?}: {}", args, stderr);
    String::from_utf8(out.stdout).unwrap().replace(&data_s, "$DATA")
}

fn check(expected: &str, args: &[&str]) {
    let actual = run_tool(args);
    let expected = std::fs::read_to_string(data_dir().join("tools").join(expected)).unwrap();
    if actual != expected {
        let line = actual.lines().zip(expected.lines()).position(|(a, b)| a != b);
        panic!("{:?}: output differs at line {:?} (lengths {} vs {})", args, line.map(|l| l + 1), actual.len(), expected.len());
    }
}

#[test]
fn scode_parser() {
    check("parser-x86-test.out", &["sedonac.util.SCodeParser", "$DATA/x86-test.scode"]);
    check("parser-platWin32.out", &["sedonac.util.SCodeParser", "$DATA/platWin32.scode"]);
}

#[test]
fn scode_validator() {
    check("validator-x86-test.out", &["sedonac.util.SCodeValidator", "$DATA/x86-test.scode"]);
    check("validator-x86-test-1a0.out", &["sedonac.util.SCodeValidator", "$DATA/x86-test.scode", "1a0"]);
    check("validator-platUnix-400.out", &["sedonac.util.SCodeValidator", "$DATA/platUnix.scode", "400"]);
    // bix * blockSize wraps like a Java int (0x40000000 * 4 = 0: the method at offset 0;
    // 0x7ffffff0 * 4 = -64: the original fails reading at a negative index)
    check("validator-x86-test-40000000.out", &["sedonac.util.SCodeValidator", "$DATA/x86-test.scode", "40000000"]);
    check("validator-x86-test-7ffffff0.out", &["sedonac.util.SCodeValidator", "$DATA/x86-test.scode", "7ffffff0"]);
}

/// `SCodeGen` on the original's opcode data (`reference/.../sedonac/util/scode.txt`, copied
/// to `tests/data/scode/tools/scode.txt` so the test does not depend on the reference tree):
/// the generated files and stdout must match the original's.
#[test]
fn scode_gen() {
    let data = data_dir().join("tools/scode.txt");
    let out_dir = std::env::temp_dir().join(format!("sedonac-scodegen-{}", std::process::id()));
    std::fs::create_dir_all(&out_dir).unwrap();
    let out_dir = out_dir.canonicalize().unwrap();
    for lang in ["java", "h"] {
        let tmpl = data_dir().join("tools").join(format!("{}.tmpl", lang));
        let out = out_dir.join(format!("gen.{}", lang));
        let stdout = run_tool(&["sedonac.util.SCodeGen", lang, &data.to_string_lossy(), &tmpl.to_string_lossy(), &out.to_string_lossy()])
            .replace(&*out_dir.to_string_lossy(), "$OUT");
        let expected_stdout = std::fs::read_to_string(data_dir().join("tools").join(format!("gen-{}.stdout", lang))).unwrap();
        assert_eq!(stdout, expected_stdout, "SCodeGen {} stdout", lang);
        let actual = std::fs::read_to_string(&out).unwrap();
        let expected = std::fs::read_to_string(data_dir().join("tools").join(format!("gen-{}.out", lang))).unwrap();
        assert_eq!(actual, expected, "SCodeGen {}", lang);
    }
}

/// `Buf.readFrom(File)` on a missing file: the `FileNotFoundException` of
/// `new FileInputStream` (`<path> (No such file or directory)`, no Rust `os error` text).
#[test]
fn missing_file() {
    let missing = std::env::temp_dir().join(format!("sedonac-no-such-{}.scode", std::process::id()));
    for tool in ["sedonac.util.SCodeParser", "sedonac.util.SCodeValidator"] {
        let out = Command::new(env!("CARGO_BIN_EXE_sedonac")).arg(tool).arg(&missing).output().unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(stderr.lines().next(), Some(&*format!("java.io.FileNotFoundException: {} (No such file or directory)", missing.display())), "{}", tool);
    }
}
