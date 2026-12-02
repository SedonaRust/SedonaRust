//! The VM gate: `svm testdata/golden/scode/x86-test.scode -test` against
//! `testdata/golden/svm32-test.out`, the output of the original 32-bit C VM
//! for the same image.
//!
//! The run takes about two and a half minutes; most of it is tests sleeping
//! and inet::TcpSocketTest waiting for a connect to an unreachable address
//! to time out.  `scripts/vm-gate.sh` is the same check as a shell script.
//!
//! inet::TcpSocketTest binds TCP port 1972 and inet::UdpSocketTest UDP port 1973, so the
//! run holds the machine-wide VM lock (`common::VmLock`, the lock `scripts/vm-gate.sh` and
//! the SOX tests take too): two suites at once would fail each other's binds.

mod common;

use common::*;

/// Tests whose number of verifies depends on how long `Sys.sleep` and the
/// code around it really take, with the range to accept.
///
/// timing::TimerTest asserts once per 50ms cycle for a fixed duration on a
/// clock with 10ms resolution: 257 if a cycle never overruns its tick, one
/// less per phase and tick lost.  The original under qemu gets 249, 248,
/// 249, 247 in four runs of `-utest timing::TimerTest`.
const TIMING_DEPENDENT: &[(&str, u32, u32)] = &[("timing::TimerTest.test", 215, 257)];

/// Tests which print measured times; only their verifies are compared.
const PRINTS_TIMINGS: &[&str] = &["func::LPTest.test", "func::TickTockTest.test"];

struct TestRun {
    name: String,
    /// what the test printed between its name and its verify count
    output: String,
    verifies: u32,
}

/// Split the output of `-test` into its header, the tests and the summary.
///
/// A test's output follows its name without a separator.  `names`, if
/// given, are the names to expect; otherwise a name ends at the first
/// character which cannot be part of a method name.
fn parse(text: &str, names: Option<&[&str]>) -> (String, Vec<TestRun>, String) {
    const START: &str = "-- svm test ";
    let first = text.find(START).expect("no tests in output");
    let header = text[..first].to_string();
    let mut tests = Vec::new();
    let mut rest = &text[first..];
    let mut summary = String::new();
    while let Some(body) = rest.strip_prefix(START) {
        // the qualified name is kit::Type.method; whatever the test prints
        // follows it immediately
        let name_len = match names {
            Some(names) => {
                let name = names.get(tests.len()).expect("more tests than expected");
                assert!(body.starts_with(name), "expected test {name}, got {:?}", &body[..body.len().min(60)]);
                name.len()
            }
            None => {
                let dot = body.find('.').expect("test name");
                dot + 1 + body[dot + 1..].find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).expect("test name end")
            }
        };
        let name = body[..name_len].to_string();
        let (close, verifies) = body[name_len..]
            .match_indices(" [")
            .find_map(|(i, _)| {
                let tail = &body[name_len + i + 2..];
                let digits = tail.find(" verifies]\n")?;
                let n: u32 = tail[..digits].parse().ok()?;
                Some((name_len + i, n))
            })
            .unwrap_or_else(|| panic!("no verify count for {name}"));
        let output = body[name_len..close].to_string();
        let after = &body[close..];
        let after = &after[after.find("]\n").unwrap() + 2..];
        tests.push(TestRun { name, output, verifies });
        if after.starts_with(START) {
            rest = after;
        } else {
            summary = after.to_string();
            break;
        }
    }
    (header, tests, summary)
}

/// The progress dots some tests print while they wait are as many as the
/// waiting takes iterations (possibly none): a line of nothing but dots
/// becomes an empty line, any other run of two or more dots `<dots>`.
/// (`scripts/vm-gate.sh` does the same.)
fn squeeze_dots(s: &str) -> String {
    let mut out = String::new();
    for (i, line) in s.split('\n').enumerate() {
        if i > 0 {
            out.push('\n');
        }
        if line.chars().all(|c| c == '.') {
            continue;
        }
        let mut dots = 0;
        for c in line.chars().chain(std::iter::once('\0')) {
            if c == '.' {
                dots += 1;
                continue;
            }
            out.push_str(if dots >= 2 { "<dots>" } else { &"."[..dots] });
            dots = 0;
            if c != '\0' {
                out.push(c);
            }
        }
    }
    out
}

#[test]
fn x86_test_scode_runs_like_the_original() {
    let root = repo_root();
    let scode = root.join("testdata/golden/scode/x86-test.scode");
    let golden = std::fs::read_to_string(root.join("testdata/golden/svm32-test.out")).expect("golden output");

    // the tests create files in the working directory
    let dir = scratch_dir("golden-suite");
    // TCP 1972 / UDP 1973 are fixed: one suite at a time on this machine
    let lock = VmLock::acquire();
    let run = svm(&dir, &[scode.to_str().unwrap(), "-test"]);
    drop(lock);
    let _ = std::fs::remove_dir_all(&dir);
    let text = run.text();

    let (golden_header, golden_tests, golden_summary) = parse(&golden, None);
    let names: Vec<&str> = golden_tests.iter().map(|t| t.name.as_str()).collect();
    let (header, tests, summary) = parse(&text, Some(&names));

    // banner and "-- Running all svm tests..."
    let strip_date = |h: &str| h.lines().filter(|l| !l.starts_with("buildDate: ")).collect::<Vec<_>>().join("\n");
    assert_eq!(strip_date(&header), strip_date(&golden_header));

    // the same tests in the same order
    assert_eq!(
        tests.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(),
        golden_tests.iter().map(|t| t.name.as_str()).collect::<Vec<_>>()
    );
    assert_eq!(tests.len(), 152);

    let mut problems = Vec::new();
    let mut expected_total = 0;
    for (t, g) in tests.iter().zip(&golden_tests) {
        if let Some((_, min, max)) = TIMING_DEPENDENT.iter().find(|m| m.0 == t.name) {
            expected_total += t.verifies;
            if t.verifies < *min || t.verifies > *max {
                problems.push(format!("{}: {} verifies, expected {min}..={max} (original {})", t.name, t.verifies, g.verifies));
            }
        } else {
            expected_total += g.verifies;
            if t.verifies != g.verifies {
                problems.push(format!("{}: {} verifies, original {}", t.name, t.verifies, g.verifies));
            }
        }
        if !PRINTS_TIMINGS.contains(&t.name.as_str()) && squeeze_dots(&t.output) != squeeze_dots(&g.output) {
            problems.push(format!("{}: printed {:?}, original {:?}", t.name, squeeze_dots(&t.output), squeeze_dots(&g.output)));
        }
    }
    assert!(problems.is_empty(), "{} tests differ from the original:\n{}", problems.len(), problems.join("\n"));

    // totals
    let total: u32 = tests.iter().map(|t| t.verifies).sum();
    assert_eq!(total, expected_total);
    assert_eq!(golden_tests.iter().map(|t| t.verifies).sum::<u32>(), 66710);
    let expected_summary = golden_summary.replace("Assert Successes = 66710", &format!("Assert Successes = {total}"));
    assert_eq!(normalize(&summary), normalize(&expected_summary));
    assert!(summary.contains("Assert Failures  = 0\n"));
    assert!(summary.ends_with("--\n-- All svm tests passed\n--\n"));
    assert_eq!(run.exit, 0);

    // with exact timing this is the original's 66710
    let timing: i64 = TIMING_DEPENDENT
        .iter()
        .map(|m| {
            let ours = tests.iter().find(|t| t.name == m.0).unwrap().verifies as i64;
            let theirs = golden_tests.iter().find(|g| g.name == m.0).unwrap().verifies as i64;
            theirs - ours
        })
        .sum();
    assert_eq!(total as i64 + timing, 66710);
}

#[test]
fn parse_and_squeeze() {
    let text = "\nhdr\n-- Running all svm tests...\n-- svm test a::B.c [3 verifies]\n-- svm test a::B.d  x [1] y....\n.. [12 verifies]\n\nVM Completed\n";
    let (header, tests, summary) = parse(text, None);
    assert_eq!(header, "\nhdr\n-- Running all svm tests...\n");
    assert_eq!(tests.len(), 2);
    assert_eq!((tests[0].name.as_str(), tests[0].output.as_str(), tests[0].verifies), ("a::B.c", "", 3));
    assert_eq!((tests[1].name.as_str(), tests[1].output.as_str(), tests[1].verifies), ("a::B.d", "  x [1] y....\n..", 12));
    assert_eq!(summary, "\nVM Completed\n");
    // names given: output may start with anything
    let (_, tests, _) = parse("-- svm test a::B.cERROR: x\n [0 verifies]\n", Some(&["a::B.c"]));
    assert_eq!((tests[0].name.as_str(), tests[0].output.as_str()), ("a::B.c", "ERROR: x\n"));
    assert_eq!(squeeze_dots("a.b..c.....\n.\n\n...\nd.. e"), "a.b<dots>c<dots>\n\n\n\nd<dots> e");
}

/// The lock of `common::VmLock`: a second holder waits until the first releases, a held
/// lock times out, and a lock is free again after a panic (on a scratch lock file, so this
/// never waits for the machine-wide one).
#[test]
fn vm_lock_excludes_until_released() {
    let path = scratch_dir("vm-lock").join("sedona-vm.lock");
    let first = VmLock::acquire_at(&path, std::time::Duration::from_secs(10));
    let p = path.clone();
    let r = std::thread::spawn(move || VmLock::acquire_at(&p, std::time::Duration::from_millis(500))).join();
    assert!(r.is_err(), "a held lock must time out");
    drop(first);
    let p = path.clone();
    let r = std::thread::spawn(move || {
        let _lock = VmLock::acquire_at(&p, std::time::Duration::from_secs(1));
        panic!("released by unwinding");
    })
    .join();
    assert!(r.is_err());
    let _again = VmLock::acquire_at(&path, std::time::Duration::from_secs(1));
    if let Some(dir) = path.parent() {
        let _ = std::fs::remove_dir_all(dir);
    }
}
