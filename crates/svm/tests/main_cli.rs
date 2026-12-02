//! The command line of `svm` (main.c) against the original.
//!
//! `tests/golden/main_cli.txt` is the output of the original 32-bit VM,
//! started as `bin/svm32` in a directory holding `scode/x86-test.scode`,
//! for the argument lists in `COMMANDS`: for each "### <args>", what it
//! printed, "exit=<status>".

mod common;

use common::*;
use sedona_vm::scode::*;

const COMMANDS: &[&[&str]] = &[
    &[],
    &["--ver"],
    &["--?"],
    &["nosuch.scode"],
    &["--home=/nonexistent", "scode/x86-test.scode"],
    &["--home="],
    &["--home=scode", "x86-test.scode", "-ver"],
    &["scode/x86-test.scode", "-ver"],
    &["scode/x86-test.scode", "-bogus"],
    &["scode/x86-test.scode"],
    &["scode/x86-test.scode", "-utest", "sys::StrTest"],
    &["scode/x86-test.scode", "-utest", "nosuch::Test"],
    &["bin/svm32"],
    &["-x", "scode/x86-test.scode", "-ver"],
];

fn golden() -> Vec<(String, String, i32)> {
    let text = include_str!("golden/main_cli.txt");
    let mut result = Vec::new();
    let mut cur: Option<(String, String)> = None;
    for line in text.lines() {
        if let Some(args) = line.strip_prefix("### ") {
            cur = Some((args.to_string(), String::new()));
        } else if line == "###" {
            cur = Some((String::new(), String::new()));
        } else if let Some(code) = line.strip_prefix("exit=") {
            let (args, out) = cur.take().expect("exit without command");
            result.push((args, out, code.parse().unwrap()));
        } else if let Some((_, out)) = cur.as_mut() {
            out.push_str(line);
            out.push('\n');
        }
    }
    result
}

fn strip(s: &str) -> String {
    normalize(s).lines().filter(|l| !l.starts_with("buildDate: ")).map(|l| format!("{l}\n")).collect()
}

#[test]
fn command_line_like_the_original() {
    let dir = scratch_dir("cli");
    std::fs::create_dir_all(dir.join("scode")).unwrap();
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    std::fs::copy(repo_root().join("testdata/golden/scode/x86-test.scode"), dir.join("scode/x86-test.scode")).unwrap();
    // "svm bin/svm32" loads a file which is not scode
    std::fs::write(dir.join("bin/svm32"), b"\x7fELF not an scode image").unwrap();

    let golden = golden();
    assert_eq!(golden.len(), COMMANDS.len());
    let exe = env!("CARGO_BIN_EXE_svm");
    for (args, (golden_args, out, exit)) in COMMANDS.iter().zip(&golden) {
        assert_eq!(&args.join(" "), golden_args);
        let run = svm(&dir, args);
        // the usage shows argv[0]
        let text = run.text().replace(exe, "bin/svm32");
        assert_eq!(strip(&text), strip(out), "svm {}", args.join(" "));
        assert_eq!(run.exit, *exit, "svm {}", args.join(" "));
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// main returns `code`; the resume method returns 0.
fn image_returning(code: u8) -> Vec<u8> {
    let mut img = Image::new(16);
    let resume = img.method(2, 0, &[LoadI0, ReturnPop]);
    img.set_resume(resume);
    img.main(0, &[LoadIntU1, code, ReturnPop])
}

/// `--plat`: runs kits.scode with the single argument "app.sab" from the
/// working directory, after moving staged files into place.  The expected
/// output is the original's for the same files.
#[test]
fn platform_mode() {
    let dir = scratch_dir("plat");

    // nothing there
    let run = svm(&dir, &["--plat"]);
    assert_eq!(run.body(), "Running SVM in Platform Mode\nCannot load input file (4): kits.scode\n");
    assert_eq!(run.exit, 4);

    // hibernate (255), resumed, then a clean exit
    std::fs::write(dir.join("kits.scode"), image_returning(255)).unwrap();
    let run = svm(&dir, &["--plat"]);
    assert_eq!(run.body(), "Running SVM in Platform Mode\n-- Simulated hibernate --\nQuitting\n");
    assert_eq!(run.exit, 0);

    // staged files replace the current ones; an error code ends the VM
    std::fs::write(dir.join("kits.scode.stage"), image_returning(42)).unwrap();
    std::fs::write(dir.join("app.sab.stage"), b"hi\n").unwrap();
    std::fs::write(dir.join("app.sab"), b"old\n").unwrap();
    let run = svm(&dir, &["--plat"]);
    assert_eq!(
        run.body(),
        "Running SVM in Platform Mode\nMoving kits.scode.stage to kits.scode\nMoving app.sab.stage to app.sab\nCannot run VM (42)\n"
    );
    assert_eq!(run.exit, 42);
    assert_eq!(std::fs::read(dir.join("app.sab")).unwrap(), b"hi\n");
    assert!(!dir.join("kits.scode.stage").exists());
    assert!(!dir.join("app.sab.stage").exists());

    // main gets { "app.sab" }, 1: return args[0][4] + argsLen = 's' + 1
    let body = [LoadParam0, LoadI0, LoadRefArray, LoadI4, Load8BitArray, LoadParam1, IntAdd, ReturnPop];
    std::fs::write(dir.join("kits.scode"), main_image(&body)).unwrap();
    let parent = dir.parent().unwrap();
    let home = format!("--home={}", dir.file_name().unwrap().to_str().unwrap());
    let run = svm(parent, &[&home, "--plat", "ignored"]);
    assert_eq!(run.body(), "Running SVM in Platform Mode\nCannot run VM (116)\n");
    assert_eq!(run.exit, 116);

    std::fs::remove_dir_all(&dir).unwrap();
}

/// Like the C process, svm dies of SIGPIPE when the reader of its stdout goes
/// away (`svm app.scode | head`), instead of running on into a dead pipe.
#[cfg(unix)]
#[test]
fn dies_of_sigpipe() {
    use std::io::Read;
    use std::os::unix::process::ExitStatusExt;
    use std::process::{Command, Stdio};

    let dir = scratch_dir("sigpipe");
    // loop forever: StdOutStream.doWrite('\n')
    let image = main_image(&[&[LoadIntU1, b'\n'][..], &[CallNativeVoid, 0, 41, 1], &[Jump, (-6i8) as u8]].concat());
    std::fs::write(dir.join("loop.scode"), image).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_svm"))
        .current_dir(&dir)
        .arg("loop.scode")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("run svm");
    let mut out = child.stdout.take().expect("stdout");
    let mut buf = [0u8; 256];
    out.read_exact(&mut buf).expect("read svm output");
    drop(out);

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    let status = loop {
        if let Some(status) = child.try_wait().expect("wait svm") {
            break Some(status);
        }
        if std::time::Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    std::fs::remove_dir_all(&dir).unwrap();
    let status = status.expect("svm still running after its stdout was closed");
    // SIGPIPE is 13 on every unix the port builds for
    assert_eq!(status.signal(), Some(13), "{status:?}");
}
