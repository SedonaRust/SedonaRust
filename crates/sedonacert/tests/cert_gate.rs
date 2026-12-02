//! Gate: the port certifies a device (the Rust VM running platUnix) with the same result as
//! the original `sedonacert` (`tests/data/oracle`, recorded by `tests/java/run-oracle.sh`):
//!
//! * the output, after the normalization of `common::normalize`, and the exit code;
//! * every file it writes under `./sedona-cert` (the backups of the device's app and image
//!   it fetched, the `.sax` it converted, the `addKit` app, manifest and image it built):
//!   byte-identical;
//! * the device's output (which sessions the tool opened and closed, the restarts and the
//!   staged files the VM moved), after `common::normalize_device`.

mod common;

use common::*;
use std::path::Path;

fn files(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    v.sort();
    v
}

#[test]
fn certification_matches_the_original() {
    if !oracle_locale() {
        return;
    }
    let Some(svm) = svm_binary() else {
        return skip("target/release/svm not built (cargo build --release -p sedona-vm)");
    };
    let oracle = oracle_dir();
    let work = Work::new("gate");
    let home = make_home(&work);

    let lock = VmLock::acquire();
    let device = Device::start(&work, &svm);
    let run = work.dir.join("run");
    let (out, code) = run_sedonacert(&home, &run, &["localhost", "admin", ""]);
    let device_out = device.stop();
    drop(lock);

    // output and exit code
    let expected = std::fs::read_to_string(oracle.join("sedonacert.out")).unwrap();
    let expected_exit: i32 = std::fs::read_to_string(oracle.join("sedonacert.exit")).unwrap().trim().parse().unwrap();
    assert_same("sedonacert output", &normalize(&drop_known_deviations(&expected)), &normalize(&scrub(&out, &work.dir)));
    assert_eq!(code, expected_exit, "exit code");

    // ./sedona-cert
    let want = oracle.join("sedona-cert");
    let got = run.join("sedona-cert");
    assert_eq!(files(&got), files(&want), "files in sedona-cert");
    for f in files(&want) {
        let (a, b) = (std::fs::read(want.join(&f)).unwrap(), std::fs::read(got.join(&f)).unwrap());
        assert!(a == b, "sedona-cert/{} differs from the oracle ({} vs {} bytes)", f, a.len(), b.len());
    }

    // the device's side
    let expected_device = std::fs::read_to_string(oracle.join("device.out")).unwrap();
    assert_same("device output", &normalize_device(&expected_device), &normalize_device(&scrub(&device_out, &work.dir)));
}
