//! Shared helpers for the `sedona-sox` integration tests.
//!
//! # The VM lock
//!
//! A Sedona app with a `sox::SoxService` binds UDP port 1876 (and the VM test suite,
//! `svm x86-test.scode -test`, binds TCP 1972 and UDP 1973), and several agents may run
//! VMs on this machine at once.  Every test (or script) that starts a VM must hold the
//! machine-wide lock: an `flock(2)` on the regular file `$TMPDIR/sedona-vm.lock` (`/tmp`
//! when `TMPDIR` is unset).  The kernel releases an `flock` when the last descriptor of the
//! open file is closed, which also happens when the holder is killed, so a killed run never
//! leaves a stale lock behind and nobody has to take one over.  The file itself is never
//! removed (removing it would let a waiter lock a new file while the old one is still held).
//! The holder writes its pid into it, for the "waiting" message only.
//!
//! [`VmLock`] holds the locked file; dropping it (also when the test panics: unwinding runs
//! the drop) releases the lock.  Shell scripts source `scripts/vm-lock.sh`, which takes the
//! same lock on file descriptor 9 through python3 (macOS has no `flock(1)`):
//!
//! ```sh
//! . "$ROOT/scripts/vm-lock.sh"
//! take_vm_lock || exit 1      # held by fd 9 (and the children that inherit it) until exit
//! ```
//!
//! The same code is in `crates/sedonacert/tests/common/mod.rs`,
//! `crates/svm/tests/common/mod.rs` and `crates/sedonac/src/test/abstract_sox_test.rs`
//! (`VmLock`): change them together.

#![allow(dead_code)]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// `$TMPDIR/sedona-vm.lock` (`/tmp` when `TMPDIR` is unset or empty).
pub fn vm_lock_path() -> PathBuf {
    let tmp = std::env::var_os("TMPDIR").filter(|t| !t.is_empty()).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/tmp"));
    tmp.join("sedona-vm.lock")
}

/// The machine-wide VM lock; see the module documentation.
#[derive(Debug)]
pub struct VmLock {
    file: std::fs::File,
}

impl VmLock {
    /// Block until the lock is acquired.  Panics after `timeout` (a lock held for that long
    /// should fail the test loudly rather than hang it).
    pub fn acquire_timeout(timeout: Duration) -> VmLock {
        VmLock::acquire_at(&vm_lock_path(), timeout)
    }

    /// [`VmLock::acquire_timeout`] with a 15 minute timeout (the VM test suite under qemu
    /// alone takes minutes).
    pub fn acquire() -> VmLock {
        VmLock::acquire_timeout(Duration::from_secs(15 * 60))
    }

    /// Lock the file `path` (created if missing), polling every 200 ms; a message goes to
    /// stderr after 5 s of waiting.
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
                        panic!("timed out after {:?} waiting for VM lock {}", timeout, path.display());
                    }
                    std::thread::sleep(Duration::from_millis(200));
                }
                Err(std::fs::TryLockError::Error(e)) => panic!("cannot lock VM lock {}: {}", path.display(), e),
            }
        }
        // for the "waiting" message of others only: the lock is the flock, not the contents
        let _ = file.set_len(0);
        let _ = (&file).write_all(format!("{}\n", std::process::id()).as_bytes());
        VmLock { file }
    }
}

impl Drop for VmLock {
    fn drop(&mut self) {
        // closing the file releases the lock as well; unlock first to say so
        let _ = self.file.unlock();
    }
}

/// The repository root (the Sedona home), two levels above this crate.
pub fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().expect("repo root")
}

/// The Rust VM binary (`target/release/svm`), if built.
pub fn svm_binary() -> Option<PathBuf> {
    let p = repo_root().join("target/release/svm");
    p.exists().then_some(p)
}

/// A prerequisite of a gate test is missing (the VM binary, a JDK): fail, so a broken
/// setup never reports green.  With `SEDONA_SOX_ALLOW_SKIP=1` in the environment the test
/// prints `SKIPPED: <reason>` and passes instead (for machines without the tools).
/// Returns only when skipping is allowed; the caller then returns.
pub fn skip(reason: &str) {
    if std::env::var_os("SEDONA_SOX_ALLOW_SKIP").is_some_and(|v| v == "1") {
        eprintln!("SKIPPED: {}", reason);
    } else {
        panic!("{} (set SEDONA_SOX_ALLOW_SKIP=1 to skip instead)", reason);
    }
}

/// Why [`javac`] failed.
#[derive(Debug, Clone)]
pub enum JavacError {
    /// javac is not on PATH (a missing tool: [`skip`]-able).
    Missing(String),
    /// javac ran and failed (a broken harness: always a failure).
    Failed(String),
}

impl JavacError {
    /// Fail, or skip when the tool is missing and skipping is allowed.
    pub fn fail_or_skip(&self) {
        match self {
            JavacError::Missing(m) => skip(m),
            JavacError::Failed(m) => panic!("{}", m),
        }
    }
}

/// `javac -nowarn -d <out> -cp <classpath> <source>`; the error carries javac's output.
pub fn javac(out: &std::path::Path, classpath: &std::path::Path, source: &std::path::Path) -> Result<(), JavacError> {
    std::fs::create_dir_all(out).map_err(|e| JavacError::Failed(format!("cannot create {}: {}", out.display(), e)))?;
    let o = std::process::Command::new("javac")
        .arg("-nowarn")
        .arg("-d")
        .arg(out)
        .arg("-cp")
        .arg(classpath)
        .arg(source)
        .output()
        .map_err(|e| JavacError::Missing(format!("cannot run javac (JDK 21 on PATH?): {}", e)))?;
    if o.status.success() {
        Ok(())
    } else {
        Err(JavacError::Failed(format!(
            "javac {} failed ({}):\n{}{}",
            source.display(),
            o.status,
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        )))
    }
}
