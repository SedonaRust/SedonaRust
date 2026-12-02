//! Gate of `sedona.sox.Main` (and the other `sedona.dasp` / `sedona.web` mains) as
//! dispatched by `sedonac <class> ...` (`crates/sedonac/src/cli.rs`): the Rust `sedonac`
//! binary and the original (`java sedonac.Main` on `reference/sedona/lib`) run the same
//! commands against the Rust VM (`platUnix` app, sox on UDP 1876) and print the same
//! stdout, exit code and first stderr line (the Java stack frames that follow have no
//! counterpart).
//!
//! The `sedonac` binary is `target/debug/sedonac`; it is built with
//! `cargo build -p sedonac` when missing or older than this crate's sources.
//!
//! Holds the machine-wide VM lock (port 1876).  A missing VM binary or JDK fails the test
//! unless `SEDONA_SOX_ALLOW_SKIP=1` is set.

mod common;

use common::{repo_root, svm_binary, VmLock};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

fn tmp_dir(name: &str) -> PathBuf {
    let tmp = std::env::var_os("TMPDIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/tmp"));
    let dir = tmp.join(format!("sedona-sox-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The VM process in a fresh directory; killed on drop (also on panic).
struct Vm {
    child: Child,
    dir: PathBuf,
}

impl Vm {
    fn start(svm: &Path) -> Vm {
        let root = repo_root();
        let dir = tmp_dir("cli-vm");
        std::fs::copy(root.join("testdata/golden/scode/platUnix.scode"), dir.join("platUnix.scode")).unwrap();
        std::fs::copy(root.join("testdata/golden/apps/platUnix.sab"), dir.join("app.sab")).unwrap();
        let mut child = Command::new(svm)
            .args(["platUnix.scode", "app.sab"])
            .current_dir(&dir)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let stdout = child.stdout.take().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(|l| l.ok()) {
                println!("[s] {}", line);
                if line.contains("[sys::App] running") {
                    let _ = tx.send(());
                }
            }
        });
        let vm = Vm { child, dir };
        rx.recv_timeout(Duration::from_secs(30)).expect("VM did not start");
        vm
    }
}

impl Drop for Vm {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// `target/debug/sedonac`, rebuilt when missing or older than the sources it embeds.
fn sedonac_binary() -> PathBuf {
    let root = repo_root();
    let bin = root.join("target/debug/sedonac");
    let newest_src = ["crates/sedona-sox/src", "crates/sedonac/src", "crates/sedona/src"]
        .iter()
        .flat_map(|d| walk(&root.join(d)))
        .filter_map(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok())
        .max();
    let bin_time = std::fs::metadata(&bin).and_then(|m| m.modified()).ok();
    if bin_time.is_none() || newest_src.is_some_and(|s| Some(s) > bin_time) {
        let st = Command::new(env!("CARGO"))
            .args(["build", "-q", "-p", "sedonac", "--bin", "sedonac"])
            .current_dir(&root)
            .status()
            .expect("cannot run cargo");
        assert!(st.success(), "cargo build -p sedonac failed");
    }
    bin
}

fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                out.extend(walk(&p));
            } else {
                out.push(p);
            }
        }
    }
    out
}

/// stdout, exit code and the first stderr line, with the scratch path masked.
fn run(mut cmd: Command, scratch: &Path) -> String {
    let out = cmd.output().expect("cannot run");
    let mask = |s: &str| s.replace(&scratch.display().to_string(), "<scratch>");
    let stdout = mask(&String::from_utf8_lossy(&out.stdout));
    let stderr = mask(&String::from_utf8_lossy(&out.stderr));
    format!(
        "{}[exit {}]\n[stderr] {}\n",
        stdout,
        out.status.code().unwrap_or(-1),
        stderr.lines().next().unwrap_or("")
    )
}

#[test]
fn sox_main_matches_java() {
    let root = repo_root();
    let svm = match svm_binary() {
        Some(s) => s,
        None => {
            common::skip("target/release/svm not built (cargo build --release -p sedona-vm)");
            return;
        }
    };
    if Command::new("java").arg("-version").output().is_err() {
        common::skip("java not on PATH");
        return;
    }
    let sedonac = sedonac_binary();

    // a home with the reference's lib/sedona.properties and manifests (both sides)
    let home = tmp_dir("cli-home");
    std::fs::create_dir_all(home.join("lib")).unwrap();
    std::fs::copy(root.join("reference/sedona/lib/sedona.properties"), home.join("lib/sedona.properties")).unwrap();
    assert!(Command::new("cp")
        .arg("-R")
        .arg(root.join("reference/sedona/manifests"))
        .arg(home.join("manifests"))
        .status()
        .unwrap()
        .success());
    let scratch = tmp_dir("cli-scratch");
    std::fs::write(scratch.join("upload.txt"), "hello from the cli test\n".repeat(40)).unwrap();
    let upload = scratch.join("upload.txt").display().to_string();
    let missing = scratch.join("missing.txt").display().to_string();
    // java.io.File normalizes what it prints (duplicate / trailing separators)
    let upload_dup = format!("{}//upload.txt", scratch.display());
    let missing_dup = format!("{}//missing.txt/", scratch.display());

    let commands: Vec<Vec<String>> = [
        vec!["sedona.sox.Main"],
        vec!["sedona.sox.Main", "a", "b", "c"],
        vec!["sedona.sox.Main", "127.0.0.1:x", "admin", "", "version"],
        vec!["sedona.sox.Main", "127.0.0.1", "admin", "", "version"],
        vec!["sedona.sox.Main", "127.0.0.1:1876", "admin", "", "VERSION", "extra"],
        vec!["sedona.sox.Main", "127.0.0.1", "admin", "wrong", "version"],
        vec!["sedona.sox.Main", "127.0.0.1", "admin", "", "foo"],
        vec!["sedona.sox.Main", "127.0.0.1", "admin", "", "get"],
        vec!["sedona.sox.Main", "127.0.0.1", "admin", "", "get", "app.sab"],
        vec!["sedona.sox.Main", "127.0.0.1", "admin", "", "put"],
        vec!["sedona.sox.Main", "127.0.0.1", "admin", "", "put", &missing],
        vec!["sedona.sox.Main", "127.0.0.1", "admin", "", "put", &upload],
        vec!["sedona.sox.Main", "127.0.0.1", "admin", "", "put", &missing_dup],
        vec!["sedona.sox.Main", "127.0.0.1", "admin", "", "put", &upload_dup],
        vec!["sedona.dasp.SendWindow"],
        vec!["sedona.dasp.ReceiveWindow", "x"],
        vec!["sedona.web.WebUtil"],
    ]
    .iter()
    .map(|c| c.iter().map(|s| s.to_string()).collect())
    .collect();

    let _lock = VmLock::acquire();
    let _vm = Vm::start(&svm);
    let lib = root.join("reference/sedona/lib");
    for args in &commands {
        let mut j = Command::new("java");
        j.arg(format!("-Dsedona.home={}", home.display()))
            .arg("-cp")
            .arg(format!("{}:{}", lib.join("sedonac.jar").display(), lib.join("sedona.jar").display()))
            .arg("sedonac.Main")
            .args(args)
            .current_dir(&scratch);
        let java = run(j, &scratch);
        let mut r = Command::new(&sedonac);
        r.args(args).env("SEDONA_HOME", &home).current_dir(&scratch);
        let rust = run(r, &scratch);
        println!("== {:?}\n-- java\n{}-- rust\n{}", args, java, rust);
        assert_eq!(rust, java, "sedonac {:?}", args);
    }
    drop(_vm);
    let _ = std::fs::remove_dir_all(&home);
    let _ = std::fs::remove_dir_all(&scratch);
}
