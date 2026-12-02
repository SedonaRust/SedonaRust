//! Shared helpers for the `sedonacert` gate tests.
//!
//! # The setup
//!
//! The gate runs the Rust `sedonacert` the way `tests/java/run-oracle.sh` runs the original
//! one, in a scratch directory `<work>` with the same layout:
//!
//! * `<work>/home`: the Sedona home of the tool (`SEDONA_HOME`): `lib/` and `platforms/db`
//!   of this repository, the kits of `testdata/golden/kits` (placed in `kits/<name>/` as
//!   the kit database expects) and `testdata/golden/manifests`.  The oracle uses a copy of
//!   `reference/sedona` instead, whose kits are the originals; the golden kits are those
//!   very files (and `scripts/sedonac-gate.sh` checks that `sedonac` rebuilds them).
//! * `<work>/device`: the device, running `svm --plat` (`target/release/svm`, with
//!   `TZ=UTC`) on `kits.scode` = `testdata/golden/scode/platUnix.scode` and `app.sab` =
//!   `testdata/golden/apps/platUnix.sab`.
//! * `<work>/run` and `<work>/cli`: the working directories of `sedonacert`.
//!
//! # The VM lock
//!
//! A device binds UDP port 1876, and other agents may run VMs on this machine: every test
//! that starts a VM (or connects to `localhost:1876`) holds the machine-wide lock, an
//! `flock(2)` on `$TMPDIR/sedona-vm.lock` that the kernel releases when its holder exits or
//! is killed ([`VmLock`]; the protocol is described in `crates/sedona-sox/tests/common`).
//!
//! # Normalization
//!
//! [`normalize`] is applied to the oracle and to the port's output alike.  It removes only
//! what differs from run to run:
//!
//! * the clock of a log line (`[21:13:09 01-Dec-26 EST] ...`) -> `[<time> EST] ...`, and of
//!   the report's `date:` value -> `<time> EST`.  The zone name is kept and compared:
//!   `sedonacert` runs with the pinned [`TOOL_TZ`] (as in `run-oracle.sh`);
//! * the scratch directory -> `<work>` (`run-oracle.sh` already did that for the oracle).
//!
//! # Known deviations
//!
//! [`drop_known_deviations`] is applied to the ORACLE only: it removes the lines the port
//! does not print by design (see the crate documentation), so the port printing them (or
//! anything else in their place) still fails the gate:
//!
//! * the stack frames under an exception (`\tat ...`, `\t... n more`);
//! * the report's `java.version:` line;
//! * the `java.home = ` / `java.version = ` lines of `-ver`.

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

////////////////////////////////////////////////////////////////
// Paths and prerequisites
////////////////////////////////////////////////////////////////

/// The repository root (the Sedona home), two levels above this crate.
pub fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().expect("repo root")
}

/// `tests/data/oracle`
pub fn oracle_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/oracle")
}

/// The Rust VM binary (`target/release/svm`), if built.
pub fn svm_binary() -> Option<PathBuf> {
    let p = repo_root().join("target/release/svm");
    p.exists().then_some(p)
}

/// The port's binary.
pub fn sedonacert_binary() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_sedonacert"))
}

/// A prerequisite of a gate test is missing (the VM binary): fail, so a broken setup never
/// reports green.  With `SEDONA_SOX_ALLOW_SKIP=1` in the environment the test prints
/// `SKIPPED: <reason>` and passes instead.  Returns only when skipping is allowed.
pub fn skip(reason: &str) {
    if std::env::var_os("SEDONA_SOX_ALLOW_SKIP").is_some_and(|v| v == "1") {
        eprintln!("SKIPPED: {}", reason);
    } else {
        panic!("{} (set SEDONA_SOX_ALLOW_SKIP=1 to skip instead)", reason);
    }
}

////////////////////////////////////////////////////////////////
// VM lock
////////////////////////////////////////////////////////////////

/// `$TMPDIR/sedona-vm.lock` (`/tmp` when `TMPDIR` is unset or empty).
pub fn vm_lock_path() -> PathBuf {
    let tmp = std::env::var_os("TMPDIR").filter(|t| !t.is_empty()).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/tmp"));
    tmp.join("sedona-vm.lock")
}

/// The machine-wide VM lock: an `flock(2)` on [`vm_lock_path`], released when this is
/// dropped (also on panic) or when the process dies, so there are no stale locks.  The file
/// is never removed; the holder writes its pid into it for the "waiting" message only.
///
/// The same code is in `crates/sedona-sox/tests/common/mod.rs` (whose module documentation
/// describes the protocol and the shell side, `scripts/vm-lock.sh`),
/// `crates/svm/tests/common/mod.rs` and `crates/sedonac/src/test/abstract_sox_test.rs`:
/// change them together.
#[derive(Debug)]
pub struct VmLock {
    file: std::fs::File,
}

impl VmLock {
    /// Block until the lock is acquired; panics after 15 minutes (a lock held that long
    /// should fail loudly rather than hang).
    pub fn acquire() -> VmLock {
        VmLock::acquire_at(&vm_lock_path(), Duration::from_secs(15 * 60))
    }

    /// Lock the file `path` (created if missing), polling every 200 ms; a message goes to
    /// stderr after 5 s of waiting.  Panics after `timeout`.
    pub fn acquire_at(path: &Path, timeout: Duration) -> VmLock {
        let file = match std::fs::OpenOptions::new().create(true).write(true).open(path) {
            Ok(f) => f,
            Err(e) => panic!("cannot open VM lock {}: {}", path.display(), e),
        };
        let start = Instant::now();
        let mut warned = false;
        loop {
            match file.try_lock() {
                Ok(()) => break,
                Err(std::fs::TryLockError::WouldBlock) => {
                    if !warned && start.elapsed() > Duration::from_secs(5) {
                        let owner = std::fs::read_to_string(path).unwrap_or_default();
                        eprintln!("waiting for VM lock {} (owner pid {})", path.display(), owner.trim());
                        warned = true;
                    }
                    if start.elapsed() > timeout {
                        panic!("timed out waiting for VM lock {}", path.display());
                    }
                    std::thread::sleep(Duration::from_millis(200));
                }
                Err(std::fs::TryLockError::Error(e)) => panic!("cannot lock VM lock {}: {}", path.display(), e),
            }
        }
        // for the "waiting" message of others only: the lock is the flock, not the contents
        let _ = file.set_len(0);
        let _ = std::io::Write::write_all(&mut &file, format!("{}\n", std::process::id()).as_bytes());
        VmLock { file }
    }
}

impl Drop for VmLock {
    fn drop(&mut self) {
        // closing the file releases the lock as well; unlock first to say so
        let _ = self.file.unlock();
    }
}

#[cfg(test)]
mod vm_lock_tests {
    use super::*;

    /// A second holder waits until the first releases; a held lock times out.
    #[test]
    fn vm_lock_excludes_until_dropped() {
        let path = std::env::temp_dir().join(format!("sedona-vm-lock-test-cert-{}.lock", std::process::id()));
        let first = VmLock::acquire_at(&path, Duration::from_secs(10));
        let p = path.clone();
        let r = std::thread::spawn(move || VmLock::acquire_at(&p, Duration::from_millis(500))).join();
        assert!(r.is_err(), "a held lock must time out");
        drop(first);
        let _again = VmLock::acquire_at(&path, Duration::from_secs(1));
        let _ = std::fs::remove_file(&path);
    }
}

////////////////////////////////////////////////////////////////
// Scratch setup
////////////////////////////////////////////////////////////////

/// A scratch directory, removed when dropped (kept with `KEEP=1`).
pub struct Work {
    pub dir: PathBuf,
}

impl Work {
    pub fn new(tag: &str) -> Work {
        let tmp = std::env::var_os("TMPDIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/tmp"));
        let dir = tmp.join(format!("sedonacert-{}-{}-{}", tag, std::process::id(), nanos()));
        std::fs::create_dir_all(&dir).expect("create work dir");
        let dir = dir.canonicalize().expect("canonical work dir");
        Work { dir }
    }

    pub fn home(&self) -> PathBuf {
        self.dir.join("home")
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        if std::env::var_os("KEEP").is_some_and(|v| v == "1") {
            eprintln!("kept {}", self.dir.display());
        } else {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }
}

fn nanos() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let name = e.file_name();
        if name == ".DS_Store" {
            continue;
        }
        let p = e.path();
        if p.is_dir() {
            copy_dir(&p, &to.join(&name));
        } else {
            std::fs::copy(&p, to.join(&name)).unwrap();
        }
    }
}

/// Build `<work>/home` (see the module documentation).
pub fn make_home(work: &Work) -> PathBuf {
    let root = repo_root();
    let golden = root.join("testdata/golden");
    let home = work.home();
    copy_dir(&root.join("lib"), &home.join("lib"));
    copy_dir(&root.join("platforms/db"), &home.join("platforms/db"));
    copy_dir(&golden.join("manifests"), &home.join("manifests"));
    for e in std::fs::read_dir(golden.join("kits")).unwrap() {
        let p = e.unwrap().path();
        let file = p.file_name().unwrap().to_string_lossy().into_owned();
        let Some(name) = file.split('-').next() else { continue };
        let dir = home.join("kits").join(name);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(&p, dir.join(&file)).unwrap();
    }
    home
}

/// A device: `svm --plat` in `<work>/device`, killed when dropped.
pub struct Device {
    child: Child,
    pub log: PathBuf,
}

impl Device {
    /// Set up `<work>/device` and start the VM (the caller holds the VM lock).
    pub fn start(work: &Work, svm: &Path) -> Device {
        let golden = repo_root().join("testdata/golden");
        let dir = work.dir.join("device");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(svm, dir.join("svm")).unwrap();
        std::fs::copy(golden.join("scode/platUnix.scode"), dir.join("kits.scode")).unwrap();
        std::fs::copy(golden.join("apps/platUnix.sab"), dir.join("app.sab")).unwrap();
        let log = work.dir.join("device.raw");
        let out = std::fs::File::create(&log).unwrap();
        let err = out.try_clone().unwrap();
        let child = Command::new(dir.join("svm"))
            .arg("--plat")
            .current_dir(&dir)
            .env("TZ", "UTC")
            .stdin(Stdio::null())
            .stdout(out)
            .stderr(err)
            .spawn()
            .expect("start svm");
        // wait until the SoxService listens
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(20) {
            if std::fs::read_to_string(&log).unwrap_or_default().contains("[sys::App] running") {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        Device { child, log }
    }

    /// Stop the VM and return its output.
    pub fn stop(mut self) -> String {
        let _ = self.child.kill();
        let _ = self.child.wait();
        std::fs::read_to_string(&self.log).unwrap_or_default()
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The time zone `sedonacert` runs in, here and in `run-oracle.sh`: UTC-5 all year, so the
/// recorded zone name stays valid in every season whatever the machine's own zone.  Java and
/// the port name it after the default format locale (`EST` in `en_US` / `en_CA`, where the
/// oracle was recorded; `GMT-05:00` in `en_GB`), so the gate needs such a locale
/// ([`oracle_locale`]).
pub const TOOL_TZ: &str = "America/Panama";

/// Whether this machine's default format locale is one the oracle can be compared in: Java
/// and the port both take the month and zone names of the timestamps from it (`15-Jul-24
/// EST` in `en_US` / `en_CA`, where the oracle was recorded; `15-juil.-24` in `fr`).  If
/// not, [`skip`]: the gate's precondition does not hold, which is not a bug of the port.
pub fn oracle_locale() -> bool {
    use sedona::util::{abstime, locale::Locale, time_zone::TimeZone};
    let tz = TimeZone::for_java_id(TOOL_TZ).expect("TOOL_TZ is a Java id");
    let locale = Locale::default_format();
    let got = abstime::format_time_in(1_721_044_800_000, &tz, locale);
    if got == "07:00:00 15-Jul-24 EST" {
        return true;
    }
    skip(&format!("the default format locale {} prints {:?} where the oracle has 07:00:00 15-Jul-24 EST", locale.key(), got));
    false
}

/// Run the port's `sedonacert` with `args` in `dir` (stdout and stderr merged, as the
/// oracle script records them).
pub fn run_sedonacert(home: &Path, dir: &Path, args: &[&str]) -> (String, i32) {
    std::fs::create_dir_all(dir).unwrap();
    let log = dir.with_extension("raw");
    let out = std::fs::File::create(&log).unwrap();
    let err = out.try_clone().unwrap();
    let status = Command::new(sedonacert_binary())
        .args(args)
        .current_dir(dir)
        .env("SEDONA_HOME", home)
        .env_remove("sedona_home")
        .env("TZ", TOOL_TZ)
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(err)
        .status()
        .expect("run sedonacert");
    let text = std::fs::read_to_string(&log).unwrap();
    let _ = std::fs::remove_file(&log);
    (text, status.code().unwrap_or(-1))
}

/// `Command::output` with the exit code.
pub fn output(cmd: &mut Command) -> Output {
    cmd.output().expect("run command")
}

////////////////////////////////////////////////////////////////
// Normalization
////////////////////////////////////////////////////////////////

/// Replace the scratch directory (with or without macOS's `/private` prefix) by `<work>`.
pub fn scrub(text: &str, work: &Path) -> String {
    let w = work.to_string_lossy().into_owned();
    let mut s = text.to_string();
    if let Some(stripped) = w.strip_prefix("/private") {
        s = s.replace(&w, "<work>").replace(stripped, "<work>");
    } else {
        s = s.replace(&format!("/private{}", w), "<work>").replace(&w, "<work>");
    }
    s
}

/// The normalization both sides get (see the module documentation).
pub fn normalize(text: &str) -> String {
    let mut out = String::new();
    for line in text.lines() {
        let line = if let Some(rest) = line.strip_prefix("date:           ") {
            match strip_clock(rest) {
                Some(zone) => format!("date:           <time>{}", zone),
                None => line.to_string(),
            }
        } else if let Some(rest) = line.strip_prefix('[').and_then(strip_clock) {
            format!("[<time>{}", rest)
        } else {
            line.to_string()
        };
        out.push_str(&line);
        out.push('\n');
    }
    out
}

/// The lines of the ORACLE that the port does not print by design (see the module
/// documentation).
pub fn drop_known_deviations(oracle: &str) -> String {
    let mut out = String::new();
    for line in oracle.lines() {
        let frame = line.starts_with("\tat ") || (line.starts_with("\t... ") && line.ends_with(" more"));
        let java = line.starts_with("java.version:   ") || line.starts_with("java.home      = ") || line.starts_with("java.version   = ");
        if !frame && !java {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// `HH:MM:SS DD-Mon-YY<rest>` (an `Abstime.toString()` without its zone) -> `Some(rest)`.
fn strip_clock(s: &str) -> Option<&str> {
    let b = s.as_bytes();
    let digits = |r: std::ops::Range<usize>| r.clone().all(|i| b.get(i).is_some_and(|c| c.is_ascii_digit()));
    let letters = |r: std::ops::Range<usize>| r.clone().all(|i| b.get(i).is_some_and(|c| c.is_ascii_alphabetic()));
    let ok = digits(0..2)
        && b.get(2) == Some(&b':')
        && digits(3..5)
        && b.get(5) == Some(&b':')
        && digits(6..8)
        && b.get(8) == Some(&b' ')
        && digits(9..11)
        && b.get(11) == Some(&b'-')
        && letters(12..15)
        && b.get(15) == Some(&b'-')
        && digits(16..18);
    if ok {
        Some(&s[18..])
    } else {
        None
    }
}

/// The VM's output: the build date differs between builds, and the last line can be the
/// `closed <id>` of the final session or missing (the VM is killed right after the tool
/// exits).
pub fn normalize_device(text: &str) -> String {
    let mut lines: Vec<String> = text
        .lines()
        .map(|l| if l.starts_with("buildDate: ") { "buildDate: <date>".to_string() } else { l.to_string() })
        .collect();
    if lines.last().is_some_and(|l| l.contains("[sox::SoxService] closed ")) {
        lines.pop();
    }
    lines.join("\n") + "\n"
}

/// Line-by-line comparison with a readable failure message.
pub fn assert_same(what: &str, expected: &str, actual: &str) {
    if expected == actual {
        return;
    }
    let e: Vec<&str> = expected.lines().collect();
    let a: Vec<&str> = actual.lines().collect();
    let mut msg = format!("{} differs from the oracle\n", what);
    for i in 0..e.len().max(a.len()) {
        let (x, y) = (e.get(i).copied(), a.get(i).copied());
        if x != y {
            msg.push_str(&format!("  first difference at line {}:\n    oracle: {:?}\n    port:   {:?}\n", i + 1, x, y));
            break;
        }
    }
    msg.push_str(&format!("--- oracle ---\n{}--- port ---\n{}", expected, actual));
    panic!("{}", msg);
}
