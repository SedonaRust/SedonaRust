//! Gate: the command line edge cases of the port give the output and exit code of the
//! original `sedonacert` (`tests/data/oracle/cli`, recorded by `tests/java/run-oracle.sh`),
//! after the normalization of `common::normalize`.

mod common;

use common::*;
use std::path::Path;

/// The cases of `run-oracle.sh`: name and arguments.
const CASES: &[(&str, &[&str])] = &[
    ("noargs", &[]),
    ("ver", &["-ver"]),
    ("help", &["-help"]),
    ("qmark", &["-?"]),
    ("bad-colon-first", &[":1876", "admin", ""]),
    ("bad-colon-last", &["localhost:", "admin", ""]),
    ("bad-port", &["localhost:abc", "admin", ""]),
    ("bad-port-range", &["localhost:99999999999", "admin", ""]),
    ("negative-port", &["localhost:-5", "admin", ""]),
    ("unknown-option", &["-foo"]),
    ("unknown-option-then-ok", &["-foo", "-ver"]),
    ("not-enough-1", &["localhost"]),
    ("not-enough-2", &["localhost", "admin"]),
    ("help-after-args", &["localhost", "admin", "-help"]),
    // connects to localhost:1876 where no device answers: "No response from hello" after
    // the 10 s hello timeout (run under the VM lock, so no other agent's VM answers)
    ("extra-args", &["localhost", "admin", "", "extra"]),
    // the message is the resolver's (gai_strerror), so the oracle is OS-specific (macOS)
    ("unknown-host", &["no.such.host.invalid", "admin", ""]),
];

fn check(work: &Work, home: &Path, name: &str, args: &[&str]) {
    let oracle = oracle_dir().join("cli");
    let expected = std::fs::read_to_string(oracle.join(format!("{}.out", name))).expect("oracle output");
    let expected_exit: i32 = std::fs::read_to_string(oracle.join(format!("{}.exit", name))).expect("oracle exit").trim().parse().unwrap();
    let dir = work.dir.join("cli");
    let (out, code) = run_sedonacert(home, &dir, args);
    assert_same(&format!("sedonacert {:?}", args), &normalize(&drop_known_deviations(&expected)), &normalize(&scrub(&out, &work.dir)));
    assert_eq!(code, expected_exit, "exit code of sedonacert {:?}", args);
}

#[test]
fn cli_cases_match_the_original() {
    if !oracle_locale() {
        return;
    }
    let work = Work::new("cli");
    let home = make_home(&work);
    // the network cases need the VM lock; take it for all of them (they are quick)
    let _lock = VmLock::acquire();
    for (name, args) in CASES {
        check(&work, &home, name, args);
    }
}

/// `java.io.PrintStream` swallows write errors: with standard output a closed pipe, the
/// usage, warning and version text are lost, the exit code is still 1 and nothing appears
/// on standard error (`println!` would panic: exit 101 and a panic message).
#[test]
fn closed_stdout_is_ignored() {
    let work = Work::new("pipe");
    let home = make_home(&work);
    let cases: &[&[&str]] = &[&["-help"], &["-ver"], &["-foo"], &["localhost"], &[":1", "a", ""], &[]];
    for args in cases {
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        let out = std::process::Command::new(sedonacert_binary())
            .args(*args)
            .current_dir(&work.dir)
            .env("SEDONA_HOME", &home)
            .env_remove("sedona_home")
            .stdin(std::process::Stdio::null())
            .stdout(writer)
            .stderr(std::process::Stdio::piped())
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(1), "exit code of sedonacert {:?}", args);
        assert_eq!(String::from_utf8_lossy(&out.stderr), "", "stderr of sedonacert {:?}", args);
    }
}

#[test]
fn every_oracle_case_is_checked() {
    let mut names: Vec<String> = std::fs::read_dir(oracle_dir().join("cli"))
        .unwrap()
        .filter_map(|e| e.unwrap().file_name().to_str().and_then(|n| n.strip_suffix(".out")).map(|n| n.to_string()))
        .collect();
    names.sort();
    let mut ours: Vec<String> = CASES.iter().map(|(n, _)| n.to_string()).collect();
    ours.sort();
    assert_eq!(names, ours);
}

#[test]
fn normalization() {
    // only the clock is normalized: the zone name is compared
    assert_eq!(
        normalize("[21:13:09 01-Dec-26 EST] [info] [cert] Connected.\nfoo\ndate:           21:13:38 01-Dec-26 EST\n"),
        "[<time> EST] [info] [cert] Connected.\nfoo\ndate:           <time> EST\n"
    );
    assert_ne!(normalize("[23:32:09 01-Dec-26 BRT] x\n"), normalize("[23:32:10 01-Dec-26 -03] x\n"));
    assert_eq!(normalize("[WARNING] x\n"), "[WARNING] x\n");
    // the lines the port omits by design are dropped from the oracle only
    let oracle = "foo\n\tat x.y(Z.java:1)\n\t... 3 more\njava.version:   21\njava.home      = /j\njava.version   = 21\nbar\n";
    assert_eq!(drop_known_deviations(oracle), "foo\nbar\n");
    assert_ne!(normalize(oracle), "foo\nbar\n");
    assert_eq!(normalize_device("a\nbuildDate: x\n-- MESSAGE [sox::SoxService] closed 7c00 (Recd cmd)\n"), "a\nbuildDate: <date>\n");
    assert_eq!(scrub("/private/var/x/run", Path::new("/private/var/x")), "<work>/run");
    assert_eq!(scrub("/var/x/run", Path::new("/private/var/x")), "<work>/run");
}

/// The known deviations are real: the oracle has the lines the port leaves out.
#[test]
fn known_deviations_are_in_the_oracle() {
    let report = std::fs::read_to_string(oracle_dir().join("sedonacert.out")).unwrap();
    assert!(report.lines().any(|l| l.starts_with("java.version:   ")));
    let ver = std::fs::read_to_string(oracle_dir().join("cli/ver.out")).unwrap();
    assert!(ver.lines().any(|l| l.starts_with("java.home      = ")));
    assert!(ver.lines().any(|l| l.starts_with("java.version   = ")));
}
