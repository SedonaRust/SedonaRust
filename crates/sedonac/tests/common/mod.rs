//! Shared setup for the sedonac integration tests: a temporary Sedona home holding the
//! golden kits, used as the process-wide `sedona::env` home.
#![allow(dead_code)]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::OnceLock;

/// The repository root (also the original's Sedona home layout).
pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().expect("repo root")
}

/// Create (once per test process) a Sedona home in the temp directory with
/// `lib/sedona.properties` from the repository and every kit of `testdata/golden/kits`
/// installed as `kits/<name>/<file>.kit`, and make it the process-wide home.  Returns the
/// canonical path of the home.
pub fn golden_home() -> &'static Path {
    static HOME: OnceLock<PathBuf> = OnceLock::new();
    HOME.get_or_init(|| {
        let root = repo_root();
        let home = std::env::temp_dir().join(format!("sedonac-test-home-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join("lib")).unwrap();
        std::fs::copy(root.join("lib/sedona.properties"), home.join("lib/sedona.properties")).unwrap();
        let golden = root.join("testdata/golden/kits");
        for entry in std::fs::read_dir(&golden).unwrap() {
            let path = entry.unwrap().path();
            let file = path.file_name().unwrap().to_string_lossy().into_owned();
            if !file.ends_with(".kit") {
                continue;
            }
            let name = file.split('-').next().unwrap().to_string();
            let dir = home.join("kits").join(&name);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::copy(&path, dir.join(&file)).unwrap();
        }
        // fixture kits (tests/data/namespace/homekits, see tests/java/gen-namespace.sh):
        // manifest-only kits with a dependency cycle (cyca, cycb), a kit without source
        // (nosrc) and one with unresolvable IR (badir)
        let fixtures = root.join("crates/sedonac/tests/data/namespace/homekits");
        for entry in std::fs::read_dir(&fixtures).unwrap() {
            let dir = entry.unwrap().path();
            let name = dir.file_name().unwrap().to_string_lossy().into_owned();
            if name == "src" || !dir.is_dir() {
                continue;
            }
            for kit in std::fs::read_dir(&dir).unwrap() {
                let path = kit.unwrap().path();
                if path.extension().is_some_and(|e| e == "kit") {
                    let to = home.join("kits").join(&name);
                    std::fs::create_dir_all(&to).unwrap();
                    std::fs::copy(&path, to.join(path.file_name().unwrap())).unwrap();
                }
            }
        }
        let home = home.canonicalize().unwrap();
        let env = sedona::env::Env::init(&home);
        assert_eq!(env.home, home, "sedona::env was initialized before the test home was set up");
        home
    })
}

/// A `Write` that appends to a shared buffer (for capturing a `CompilerLog`).
#[derive(Clone, Default)]
pub struct SharedBuf(pub Rc<std::cell::RefCell<Vec<u8>>>);

impl SharedBuf {
    /// Return and clear the captured text.
    pub fn take(&self) -> String {
        let bytes = std::mem::take(&mut *self.0.borrow_mut());
        String::from_utf8(bytes).unwrap()
    }
}

impl Write for SharedBuf {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// A compiler whose log is captured in the returned buffer.
pub fn captured_compiler() -> (sedonac::Compiler, SharedBuf) {
    let buf = SharedBuf::default();
    let log = sedonac::CompilerLog::with_out(Box::new(buf.clone()));
    (sedonac::Compiler::with_log(Rc::new(log)), buf)
}
