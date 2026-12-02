//! Rust-only checks of review fixes against the Rust VM (`target/release/svm` running
//! `platUnix.scode` + `platUnix.sab`, sox on UDP 1876), where the original's behaviour is
//! read off its source:
//!
//! * `FileTransfer.progress()` catches any `Throwable` from the `TransferListener`: a
//!   panicking listener neither kills the `SoxReceiver` (get) nor reaches the caller (put),
//!   and later requests still work.
//! * `SoxComponent.client` is a strong reference: a component keeps its client working
//!   after the last `SoxClient` handle is dropped.
//!
//! Holds the machine-wide VM lock.  A missing VM binary fails the test unless
//! `SEDONA_SOX_ALLOW_SKIP=1` is set.

mod common;

use common::{repo_root, svm_binary, VmLock};
use sedona::Buf;
use sedona_sox::dasp::DaspSocket;
use sedona_sox::java::JavaProperties;
use sedona_sox::sox::sox_file;
use sedona_sox::sox::{SharedBuf, SoxClient, TransferListener};
use std::io::{BufRead, BufReader};
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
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
        let dir = tmp_dir("review-vm");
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

fn make_home() -> PathBuf {
    let root = repo_root();
    let home = tmp_dir("review-home");
    std::fs::create_dir_all(home.join("lib")).unwrap();
    std::fs::copy(root.join("reference/sedona/lib/sedona.properties"), home.join("lib/sedona.properties")).unwrap();
    let st = Command::new("cp")
        .arg("-R")
        .arg(root.join("reference/sedona/manifests"))
        .arg(home.join("manifests"))
        .status()
        .unwrap();
    assert!(st.success());
    home
}

fn shared(b: Buf) -> SharedBuf {
    Arc::new(Mutex::new(b))
}

/// Panics on every progress call.
struct Panicker(AtomicUsize);

impl TransferListener for Panicker {
    fn progress(&self, _transfered: i32, _total: i32) {
        self.0.fetch_add(1, Ordering::SeqCst);
        panic!("progress listener failed");
    }
}

fn connect() -> SoxClient {
    let local: IpAddr = "127.0.0.1".parse().unwrap();
    let sock = DaspSocket::open(-1, None, DaspSocket::SESSION_QUEUING).unwrap();
    let c = SoxClient::new(sock, local, 1876, "admin", "");
    c.connect().unwrap();
    c
}

#[test]
fn review_fixes_against_rust_vm() {
    let svm = match svm_binary() {
        Some(s) => s,
        None => {
            common::skip("target/release/svm not built (cargo build --release -p sedona-vm)");
            return;
        }
    };
    let home = make_home();
    std::env::set_var("SEDONA_HOME", &home);
    let _lock = VmLock::acquire();
    let _vm = Vm::start(&svm);

    // panicking TransferListener: put (caller thread) and get (receiver thread)
    let c = connect();
    let mut data = Buf::new();
    for i in 0..95 {
        data.u1('a' as i32 + i % 26);
    }
    let mut h = JavaProperties::new();
    h.put("chunkSize", "10");
    let p = Arc::new(Panicker(AtomicUsize::new(0)));
    c.put_file("rv.txt", sox_file::make_buf(shared(data.clone())), Some(h.clone()), Some(p.clone()))
        .expect("put with a panicking listener");
    assert!(p.0.load(Ordering::SeqCst) >= 10);
    let p = Arc::new(Panicker(AtomicUsize::new(0)));
    let got = shared(Buf::new());
    c.get_file("rv.txt", sox_file::make_buf(got.clone()), Some(h), Some(p.clone()))
        .expect("get with a panicking listener");
    assert!(p.0.load(Ordering::SeqCst) >= 1);
    {
        let g = got.lock().unwrap();
        assert_eq!(&g.bytes[..g.size], &data.bytes[..data.size]);
    }
    // the receiver still works
    let app = c.load_app().unwrap().unwrap();
    assert!(!app.children().unwrap().is_empty());
    c.close();

    // a component keeps its client alive
    let app = {
        let c = connect();
        c.load_app().unwrap().unwrap()
    };
    let client = app.client().expect("component keeps its client");
    assert!(!client.is_closed());
    drop(client);
    let kids = app.children().expect("children through the component's client");
    assert!(!kids.is_empty());
    app.client().unwrap().close();
    drop(_vm);
    let _ = std::fs::remove_dir_all(&home);
}
