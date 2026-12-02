//! App conversion gate (`ConvertAppFile`): `sedonac` run on `apps/{test,platUnix}.sax`
//! writes `.sab` files byte-identical to `testdata/golden/apps`, and on those golden `.sab`
//! files writes the `.sax` files the original wrote (recorded by the `sedona` crate in
//! `crates/sedona/tests/data/offline`: `<name>.sab.sax`, and `test.sab.nochk.sax` for
//! `-noChecksum`).  The log lines are the original's, recorded with
//! `reference/sedona/bin/sedonac.sh -outDir <out> apps/test.sax` (and so on) on a copy of
//! the reference tree.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn sedonac(args: &[&str]) -> (String, i32) {
    let home = common::golden_home();
    let out = Command::new(env!("CARGO_BIN_EXE_sedonac")).args(args).env("SEDONA_HOME", home).output().unwrap();
    (String::from_utf8(out.stdout).unwrap(), out.status.code().unwrap())
}

fn out_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sedonac-gate-apps-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d.canonicalize().unwrap()
}

fn offline_data(name: &str) -> PathBuf {
    common::repo_root().join("crates/sedona/tests/data/offline").join(name)
}

/// The original's report: `(name, RAM line, FLASH line)`.
const REPORTS: &[(&str, &str, &str)] = &[
    ("test", "  |  RAM:     16.5kb (16868 bytes)", "  |  FLASH:    0.6kb (609 bytes)"),
    ("platUnix", "  |  RAM:     16.3kb (16728 bytes)", "  |  FLASH:    0.6kb (566 bytes)"),
];

fn expected_log(from: &Path, to: &Path, ram: &str, flash: &str) -> String {
    format!(
        "  ConvertAppFile [{} -> {}]\n  +----------------------------------\n{}\n{}\n  +----------------------------------\n*** Success! ***\n",
        from.display(),
        to.display(),
        ram,
        flash
    )
}

#[test]
fn sax_to_sab_is_byte_identical() {
    let root = common::repo_root();
    let out = out_dir("sab");
    for (name, ram, flash) in REPORTS {
        let sax = root.join("apps").join(format!("{}.sax", name));
        let (stdout, code) = sedonac(&["-outDir", &out.to_string_lossy(), &sax.to_string_lossy()]);
        let to = out.join(format!("{}.sab", name));
        assert_eq!(stdout, expected_log(&sax, &to, ram, flash));
        assert_eq!(code, 0);
        let actual = std::fs::read(&to).unwrap();
        let golden = std::fs::read(root.join("testdata/golden/apps").join(format!("{}.sab", name))).unwrap();
        assert!(actual == golden, "{}.sab differs from the golden file", name);
    }
}

#[test]
fn sab_to_sax_matches_original() {
    let root = common::repo_root();
    for (name, ram, flash) in REPORTS {
        for nochk in [false, true] {
            if nochk && *name != "test" {
                continue;
            }
            let out = out_dir(&format!("sax-{}-{}", name, nochk));
            let sab = root.join("testdata/golden/apps").join(format!("{}.sab", name));
            let mut args = vec!["-outDir".to_string(), out.to_string_lossy().into_owned(), sab.to_string_lossy().into_owned()];
            if nochk {
                args.push("-noChecksum".to_string());
            }
            let args: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
            let (stdout, code) = sedonac(&args);
            let to = out.join(format!("{}.sax", name));
            assert_eq!(stdout, expected_log(&sab, &to, ram, flash));
            assert_eq!(code, 0);
            let expected_file = if nochk { format!("{}.sab.nochk.sax", name) } else { format!("{}.sab.sax", name) };
            let expected = std::fs::read_to_string(offline_data(&expected_file)).unwrap();
            assert_eq!(std::fs::read_to_string(&to).unwrap(), expected, "{} -> .sax (nochk={})", name, nochk);
        }
    }
}

/// Without `-outDir` the output goes next to the (canonical) input; a missing output
/// directory is "Cannot save app file" at the output file, with the cause.
#[test]
fn output_next_to_input_and_save_error() {
    let root = common::repo_root();
    let dir = out_dir("next");
    let sax = dir.join("test.sax");
    std::fs::copy(root.join("apps/test.sax"), &sax).unwrap();
    let (stdout, code) = sedonac(&[&sax.to_string_lossy()]);
    assert_eq!(stdout, expected_log(&sax, &dir.join("test.sab"), REPORTS[0].1, REPORTS[0].2));
    assert_eq!(code, 0);
    assert!(dir.join("test.sab").exists());

    let missing = dir.join("x");
    let (stdout, code) = sedonac(&["-outDir", &missing.to_string_lossy(), &sax.to_string_lossy()]);
    let to = missing.join("test.sab");
    assert_eq!(
        stdout,
        format!(
            "  ConvertAppFile [{} -> {}]\n{}: Cannot save app file\njava.io.FileNotFoundException: {} (No such file or directory)\n*** FAILED with 1 error(s) and 0 warning(s) ***\n",
            sax.display(),
            to.display(),
            to.display(),
            to.display()
        )
    );
    assert_eq!(code, 1);
}
