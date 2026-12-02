//! The VM lock helper itself (`common::VmLock`), on a scratch lock file so these tests never
//! wait for (or block) the machine-wide lock: exclusion, release on drop and on panic,
//! release when the holder is killed, and exclusion against the shell implementation
//! (`scripts/vm-lock.sh`, an flock through python3 on an inherited descriptor).

mod common;

use common::{repo_root, vm_lock_path, VmLock};
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

fn scratch_lock(tag: &str) -> PathBuf {
    let tmp = std::env::var_os("TMPDIR").filter(|t| !t.is_empty()).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/tmp"));
    let p = tmp.join(format!("sedona-vm-lock-test-{}-{}.lock", tag, std::process::id()));
    let _ = std::fs::remove_file(&p);
    p
}

#[test]
fn lock_path_is_a_file_in_tmpdir() {
    assert_eq!(vm_lock_path().file_name().and_then(|n| n.to_str()), Some("sedona-vm.lock"));
}

#[test]
fn second_holder_waits_until_the_first_releases() {
    let path = scratch_lock("wait");
    let first = VmLock::acquire_at(&path, Duration::from_secs(10));
    assert!(path.is_file());
    assert_eq!(std::fs::read_to_string(&path).unwrap().trim(), std::process::id().to_string());
    let (tx, rx) = mpsc::channel();
    let p = path.clone();
    let waiter = std::thread::spawn(move || {
        let _second = VmLock::acquire_at(&p, Duration::from_secs(30));
        tx.send(Instant::now()).unwrap();
    });
    // still blocked while the first one is held
    assert!(rx.recv_timeout(Duration::from_millis(800)).is_err());
    let released = Instant::now();
    drop(first);
    let got = rx.recv_timeout(Duration::from_secs(10)).expect("second holder never got the lock");
    assert!(got >= released);
    waiter.join().unwrap();
    let _ = std::fs::remove_file(&path);
}

#[test]
fn released_on_panic_and_times_out_while_held() {
    let path = scratch_lock("panic");
    let p = path.clone();
    let r = std::thread::spawn(move || {
        let _lock = VmLock::acquire_at(&p, Duration::from_secs(10));
        panic!("released by unwinding");
    })
    .join();
    assert!(r.is_err());
    // released: we can take it again at once
    let held = VmLock::acquire_at(&path, Duration::from_secs(1));
    let p = path.clone();
    let r = std::thread::spawn(move || VmLock::acquire_at(&p, Duration::from_millis(500))).join();
    assert!(r.is_err(), "a held lock must time out");
    drop(held);
    let _ = std::fs::remove_file(&path);
}

/// A shell holding the lock through `scripts/vm-lock.sh` excludes the Rust lock, and its
/// lock is released at once when it is killed (SIGKILL: no cleanup runs).
#[test]
fn shell_holder_excludes_and_kill_releases() {
    // the script locks $TMPDIR/sedona-vm.lock: give it a scratch TMPDIR (with a trailing
    // slash, which the script strips)
    let dir = scratch_lock("shell-dir");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("sedona-vm.lock");
    let script = repo_root().join("scripts/vm-lock.sh");
    let mut child = Command::new("bash")
        .arg("-c")
        .arg(r#". "$1" && take_vm_lock && echo locked && exec sleep 60"#)
        .arg("vm-lock-test")
        .arg(&script)
        .env("TMPDIR", format!("{}/", dir.display()))
        .stdout(Stdio::piped())
        .spawn()
        .expect("bash");
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap()).read_line(&mut line).unwrap();
    assert_eq!(line.trim(), "locked");
    let p = path.clone();
    let r = std::thread::spawn(move || VmLock::acquire_at(&p, Duration::from_millis(600))).join();
    assert!(r.is_err(), "the shell's lock must exclude the Rust lock");
    child.kill().unwrap();
    child.wait().unwrap();
    let start = Instant::now();
    let _lock = VmLock::acquire_at(&path, Duration::from_secs(5));
    assert!(start.elapsed() < Duration::from_secs(2), "a killed holder's lock must be free at once");
    let _ = std::fs::remove_dir_all(&dir);
}
