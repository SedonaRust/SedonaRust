//! `sedonac -test` gate: the whole suite passes (exit 0, `ALL TESTS PASSED`, nothing on
//! stderr), the test lines (`-- <class>.<method> [N verifies]`) of every class but the
//! SOX/DASP ones equal those of the original's run in `testdata/golden/sedonac-test.out`,
//! and the output of `DaspTest`, `SoxTest`, `SecurityTest` and `PstoreTest` equals the
//! oracle transcripts `crates/sedona-sox/tests/data/oracle/<Test>.raw.out` (the original
//! Java tests against the Rust VM: the golden file has the original's "Cannot run program
//! svm" failures for them), both normalized like
//! `crates/sedona-sox/tests/java/normalize_oracle.py` does (ported below; see that script
//! for the rules): the client lines, the number of keep-alive drops, and the VM's `[s] `
//! lines, one block per VM run.
//!
//! The SOX tests exec `svm` through `PATH` (as the original's `Runtime.exec` does), which
//! gets `<home>/bin` first, holding a copy of `target/release/svm`; that must be built
//! (`cargo build --release -p sedona-vm --bin svm`).  They take the machine-wide VM lock
//! themselves.  The whole suite takes a few minutes.

mod common;

use std::collections::BTreeMap;
use std::process::Command;

/// The classes compared against the oracle transcripts instead of the golden file.
const ORACLE: &[&str] = &["DaspTest", "SoxTest", "SecurityTest", "PstoreTest"];

fn run(args: &[&str]) -> (String, String, i32) {
    let home = common::golden_home();
    let cwd = std::env::temp_dir().join(format!("sedonac-gate-test-cwd-{}", std::process::id()));
    std::fs::create_dir_all(&cwd).unwrap();
    // the SOX tests exec the bare name "svm": <home>/bin first in PATH
    let mut path = std::ffi::OsString::from(home.join("bin"));
    if let Some(p) = std::env::var_os("PATH") {
        path.push(":");
        path.push(p);
    }
    let out = Command::new(env!("CARGO_BIN_EXE_sedonac")).args(args).current_dir(&cwd).env("SEDONA_HOME", home).env("PATH", path).output().unwrap();
    (String::from_utf8(out.stdout).unwrap(), String::from_utf8_lossy(&out.stderr).into_owned(), out.status.code().unwrap())
}

/// Install the Rust VM as `<home>/bin/svm`.
fn install_svm() {
    let svm = common::repo_root().join("target/release/svm");
    assert!(svm.exists(), "{} is missing: cargo build --release -p sedona-vm --bin svm", svm.display());
    let bin = common::golden_home().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::copy(&svm, bin.join("svm")).unwrap();
}

/// The lines, split at `\n` only (a stray `\r` stays, as in the oracle files).
fn lines(s: &str) -> Vec<String> {
    let mut v: Vec<String> = s.split('\n').map(|l| l.to_string()).collect();
    if v.last().map(|l| l.is_empty()).unwrap_or(false) {
        v.pop();
    }
    v
}

/// Drop the trailing blank line + `ALL TESTS PASSED` / `SOME TESTS FAILED` summary.
fn strip_summary(mut lines: Vec<String>) -> Vec<String> {
    let n = lines.len();
    if n >= 2 && lines[n - 2].is_empty() && (lines[n - 1].starts_with("ALL TESTS ") || lines[n - 1].starts_with("SOME TESTS ")) {
        lines.truncate(n - 2);
    }
    lines
}

/// Split at the `-- sedonac.test.<Class>.` headers: class -> its lines.
fn sections(lines: &[String]) -> BTreeMap<String, Vec<String>> {
    let mut secs: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut cur: Option<String> = None;
    for l in lines {
        if let Some(rest) = l.strip_prefix("-- sedonac.test.") {
            if let Some((class, _)) = rest.split_once('.') {
                cur = Some(class.to_string());
            }
        }
        if let Some(c) = &cur {
            secs.entry(c.clone()).or_default().push(l.clone());
        }
    }
    secs
}

/// The test lines of the classes without an oracle, in suite order.
fn test_lines(lines: &[String]) -> Vec<String> {
    let mut cur_is_oracle = false;
    let mut res = Vec::new();
    for l in lines {
        if let Some(rest) = l.strip_prefix("-- sedonac.test.") {
            if let Some((class, _)) = rest.split_once('.') {
                cur_is_oracle = ORACLE.contains(&class);
            }
        }
        if !cur_is_oracle && l.starts_with("-- ") {
            res.push(l.clone());
        }
    }
    res
}

const KEEPALIVE_DROP: &str = "  DROPPING msgType=5 ";

/// `normalize_oracle.split_streams`: (client lines, VM lines); a `[s] ` line printed in
/// the middle of a client line is split off, and the client part joined with the next line.
fn split_streams(lines: &[String]) -> (Vec<String>, Vec<String>) {
    let (mut client, mut server) = (Vec::new(), Vec::new());
    let mut pending = String::new();
    for l in lines {
        let l = std::mem::take(&mut pending) + l;
        if l.starts_with("[s] ") {
            server.push(l);
            continue;
        }
        match l.find("[s] ") {
            Some(i) if i > 0 => {
                server.push(l[i..].to_string());
                pending = l[..i].to_string();
            }
            _ => client.push(l),
        }
    }
    if !pending.is_empty() {
        client.push(pending);
    }
    (client, server)
}

/// `normalize_oracle.normalize_client`: the home -> `<home>`, timings -> `[<ms>]`, DASP
/// sequence numbers -> `+<offset>` from the first after the last `[>] Connect` line, the
/// keep-alive drops removed and counted.
fn normalize_client(lines: &[String], home: Option<&str>) -> (Vec<String>, usize) {
    let (mut res, mut drops, mut base) = (Vec::new(), 0, None::<i64>);
    for l in lines {
        let mut l = l.clone();
        if let Some(home) = home {
            l = l.replace(&format!("/private{}", home), "<home>").replace(home, "<home>");
        }
        if l == KEEPALIVE_DROP {
            drops += 1;
            continue;
        }
        if l.starts_with("[>] Connect") {
            base = None;
        }
        l = normalize_ms(&l);
        if let Some(rest) = l.strip_prefix("  DROPPING ") {
            let neg = rest.starts_with('-');
            let digits = if neg { &rest[1..] } else { rest };
            let n = digits.bytes().take_while(|b| b.is_ascii_digit()).count();
            if n > 0 && digits[n..].starts_with(' ') {
                let v: i64 = digits[..n].parse().unwrap();
                let seq = if neg { -v } else { v };
                let b = *base.get_or_insert(seq);
                l = format!("  DROPPING +{}{}", (seq - b).rem_euclid(65536), &digits[n..]);
            }
        }
        res.push(l);
    }
    (res, drops)
}

/// `normalize_oracle.normalize_server`: buildDate -> `<date>`, one block per VM run.
fn normalize_server(lines: &[String]) -> Vec<Vec<String>> {
    let mut blocks: Vec<Vec<String>> = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        let l = if l.starts_with("[s] buildDate: ") { "[s] buildDate: <date>".to_string() } else { l.clone() };
        let starts = l == "[s] " && lines.get(i + 1).map(|n| n.starts_with("[s] Sedona VM ")).unwrap_or(false);
        if starts || blocks.is_empty() {
            blocks.push(Vec::new());
        }
        blocks.last_mut().unwrap().push(l);
    }
    blocks
}

fn is_closed(l: &str) -> bool {
    l.strip_prefix("[s] -- MESSAGE [sox::SoxService] closed ").map(|r| r.split_once(' ').map(|(id, rest)| !id.is_empty() && rest.starts_with('(')).unwrap_or(false)).unwrap_or(false)
}

/// `normalize_oracle.same_vm_run`: equal, but either side may lack the final "closed" line.
fn same_vm_run(exp: &[String], act: &[String]) -> bool {
    if act.len() == exp.len() + 1 && is_closed(&act[act.len() - 1]) {
        return exp == &act[..exp.len()];
    }
    if exp.len() == act.len() + 1 && is_closed(&exp[exp.len() - 1]) {
        return &exp[..act.len()] == act;
    }
    exp == act
}

/// `[123 ms]` / `[123ms]` -> `[<ms>]`
fn normalize_ms(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('[') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        let n = after.bytes().take_while(|b| b.is_ascii_digit()).count();
        let tail = &after[n..];
        let unit = if tail.starts_with(" ms]") {
            4
        } else if tail.starts_with("ms]") {
            3
        } else {
            0
        };
        if n > 0 && unit > 0 {
            out.push_str("[<ms>]");
            rest = &tail[unit..];
        } else {
            out.push('[');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

fn suite_matches_golden_and_oracle() {
    install_svm();
    let home = common::golden_home().to_string_lossy().into_owned();
    let (stdout, stderr, code) = run(&["-test"]);
    assert_eq!(code, 0, "sedonac -test failed:\n{}\n{}", stdout, stderr);
    // the oracle transcripts were captured with stderr merged and have none
    assert_eq!(stderr, "", "sedonac -test wrote to stderr");
    let (all, server) = split_streams(&lines(&stdout));
    let summary = all.last().unwrap();
    assert!(summary.starts_with("ALL TESTS PASSED "), "{}", summary);
    assert_eq!(all[all.len() - 2], "");

    // the classes without an oracle: their lines equal the golden ones
    let golden = std::fs::read_to_string(common::repo_root().join("testdata/golden/sedonac-test.out")).unwrap();
    let expected = test_lines(&strip_summary(lines(&golden)));
    assert!(expected.len() >= 30, "{:?}", expected);
    let port = strip_summary(all);
    assert_eq!(test_lines(&port), expected);

    // the SOX/DASP classes: the client side equal to the oracle's, as many keep-alive drops
    let secs = sections(&port);
    let mut exp_runs = Vec::new();
    let mut order: Vec<&str> = ORACLE.to_vec();
    order.sort_by_key(|c| port.iter().position(|l| l.starts_with(&format!("-- sedonac.test.{}.", c))));
    for class in order {
        let raw = std::fs::read_to_string(common::repo_root().join(format!("crates/sedona-sox/tests/data/oracle/{}.raw.out", class))).unwrap();
        let (raw_client, raw_server) = split_streams(&lines(&raw));
        let (expected, exp_drops) = normalize_client(&strip_summary(raw_client), None);
        let (actual, act_drops) = normalize_client(secs.get(class).map(|v| v.as_slice()).unwrap_or(&[]), Some(&home));
        assert_eq!(actual, expected, "{} differs from the oracle", class);
        assert_eq!(act_drops, exp_drops, "{}: number of {:?} lines", class, KEEPALIVE_DROP);
        exp_runs.extend(normalize_server(&raw_server).into_iter().map(|b| (class, b)));
    }

    // the VM side: one VM run per class with a VM transcript, in the order they ran
    let act_runs = normalize_server(&server);
    assert_eq!(act_runs.len(), exp_runs.len(), "VM runs: {:?}", act_runs);
    for ((class, exp), act) in exp_runs.iter().zip(&act_runs) {
        assert!(same_vm_run(exp, act), "the VM output of {} differs from the oracle:\n{:#?}\n{:#?}", class, exp, act);
    }
}

fn single_test_by_simple_name() {
    let (stdout, _, code) = run(&["-test", "KitDbTest"]);
    let golden = std::fs::read_to_string(common::repo_root().join("testdata/golden/sedonac-test.out")).unwrap();
    let expected: Vec<String> = lines(&golden).into_iter().filter(|l| l.starts_with("-- sedonac.test.KitDbTest.")).collect();
    let verifies: i32 = expected.iter().map(|l| l.rsplit('[').next().unwrap().split(' ').next().unwrap().parse::<i32>().unwrap()).sum();
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines[..expected.len()], expected.iter().map(|s| s.as_str()).collect::<Vec<_>>()[..]);
    assert!(lines[lines.len() - 1].starts_with(&format!("ALL TESTS PASSED {} total verifies [", verifies)));
    assert_eq!(code, 0);

    // an unknown name runs nothing
    let (stdout, _, code) = run(&["-test", "NoSuchTest"]);
    assert!(stdout.starts_with("\nALL TESTS PASSED 0 total verifies ["), "{}", stdout);
    assert_eq!(code, 0);
}

#[test]
fn normalization() {
    assert_eq!(normalize_ms("x [12ms] y [3 ms] [a] [5 s]"), "x [<ms>] y [<ms>] [a] [5 s]");
    let l = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let (client, server) = split_streams(&l(&[
        "[s] x",
        "[>] Connect...",
        "  DROPPING 65534 z 0",
        "  DROPPING msgType=5 ",
        "a /h/test",
        "  DROPPING 1 k 0 1 3",
        "[>] Connect...",
        "  DROPPING -3 m 115",
        "-- sedonac.test.X.test[s] y",
        " [3 verifies]",
    ]));
    assert_eq!(server, l(&["[s] x", "[s] y"]));
    assert_eq!(
        normalize_client(&client, Some("/h")),
        (l(&["[>] Connect...", "  DROPPING +0 z 0", "a <home>/test", "  DROPPING +3 k 0 1 3", "[>] Connect...", "  DROPPING +0 m 115", "-- sedonac.test.X.test [3 verifies]"]), 1)
    );
    let runs = normalize_server(&l(&["[s] ", "[s] Sedona VM 1", "[s] buildDate: x", "[s] -- MESSAGE [sox::SoxService] closed f200 (e4)", "[s] ", "[s] Sedona VM 1"]));
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[0][2], "[s] buildDate: <date>");
    assert!(same_vm_run(&runs[0][..3], &runs[0]));
    assert!(same_vm_run(&runs[0], &runs[0][..3]));
    assert!(!same_vm_run(&runs[0][..2], &runs[0]));
}

/// One test: `KitDbTest` writes into the shared home's `kits/testKitDb`, so the runs must
/// not overlap.
#[test]
fn test_suite_gate() {
    suite_matches_golden_and_oracle();
    single_test_by_simple_name();
}
