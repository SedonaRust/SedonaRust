//! Helpers for the integration tests: a tiny scode image assembler and a
//! runner for the `svm` binary.

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::Command;

use sedona_vm::scode::*;

/// Assembles a minimal scode image: the header of ImageGen.java followed
/// by 4-byte aligned blocks.
///
/// ```text
///    0 u4 magic          8 u4 code size      16 u2 main method block
///    4 u1 major version 12 u4 data size      18 u2 test table block
///    5 u1 minor version                      20 u2 kits block
///    6 u1 block size                         22 u1 num kits
///    7 u1 ref size                           23 u1 scode flags
///                                            24 u2 resume method block
/// ```
pub struct Image {
    pub code: Vec<u8>,
}

impl Image {
    pub fn new(data_size: u32) -> Image {
        let mut code = Vec::new();
        code.extend_from_slice(&vmMagic.to_le_bytes());
        code.extend_from_slice(&[vmMajorVer, vmMinorVer, 4, 4]);
        code.extend_from_slice(&0u32.to_le_bytes()); // code size, see finish
        code.extend_from_slice(&data_size.to_le_bytes());
        code.extend_from_slice(&[0; 12]);
        Image { code }
    }

    fn align(&mut self) {
        while self.code.len() % 4 != 0 {
            self.code.push(0);
        }
    }

    /// Append a block of raw bytes, return its block index.
    pub fn block(&mut self, bytes: &[u8]) -> u16 {
        self.align();
        let bix = (self.code.len() / 4) as u16;
        self.code.extend_from_slice(bytes);
        bix
    }

    /// Append a null terminated string.
    pub fn str(&mut self, s: &str) -> u16 {
        let mut bytes = s.as_bytes().to_vec();
        bytes.push(0);
        self.block(&bytes)
    }

    /// Append a method: `u1 numParams, u1 numLocals, opcodes...`.
    pub fn method(&mut self, num_params: u8, num_locals: u8, body: &[u8]) -> u16 {
        let mut bytes = vec![num_params, num_locals];
        bytes.extend_from_slice(body);
        self.block(&bytes)
    }

    /// Append the qualified name blocks of a slot and return the body
    /// prefix `MetaSlot <slot qname block>` a debug-compiled method starts
    /// with.
    pub fn meta_slot(&mut self, kit: &str, typ: &str, slot: &str) -> Vec<u8> {
        let kit = self.str(kit);
        let typ = self.str(typ);
        let slot = self.str(slot);
        let type_qname = self.block(&[u2(kit), u2(typ)].concat());
        let slot_qname = self.block(&[u2(type_qname), u2(slot)].concat());
        [vec![MetaSlot], u2(slot_qname).to_vec()].concat()
    }

    /// The block index a block appended next will get.
    pub fn next_block(&mut self) -> u16 {
        self.align();
        (self.code.len() / 4) as u16
    }

    pub fn set_main(&mut self, bix: u16) {
        self.code[16..18].copy_from_slice(&bix.to_le_bytes());
    }

    pub fn set_resume(&mut self, bix: u16) {
        self.code[24..26].copy_from_slice(&bix.to_le_bytes());
    }

    /// Append `main(Str[] args, int argsLen)` with the given body and
    /// finish the image.
    pub fn main(mut self, num_locals: u8, body: &[u8]) -> Vec<u8> {
        let bix = self.method(2, num_locals, body);
        self.set_main(bix);
        self.finish()
    }

    pub fn finish(mut self) -> Vec<u8> {
        self.align();
        let size = self.code.len() as u32;
        self.code[8..12].copy_from_slice(&size.to_le_bytes());
        self.code
    }
}

/// Little endian u2 operand.
pub fn u2(v: u16) -> [u8; 2] {
    v.to_le_bytes()
}

/// An image whose main method is just `body`.
pub fn main_image(body: &[u8]) -> Vec<u8> {
    Image::new(16).main(0, body)
}

/// `CallNative kitId methodId numParams`
pub fn call_native(kit: u8, method: u8, num_params: u8) -> [u8; 4] {
    [CallNative, kit, method, num_params]
}

/// The repository root (the Sedona home).
pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().expect("repo root")
}

/// A fresh, empty scratch directory for a test.
pub fn scratch_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("svm-test-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create scratch dir");
    dir
}

pub struct Run {
    pub stdout: Vec<u8>,
    /// exit status
    pub exit: i32,
}

impl Run {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.stdout).into_owned()
    }

    /// stdout without the version banner (which has the build date).
    pub fn body(&self) -> String {
        let text = self.text();
        let banner = "\nSedona VM 1.2.29\nbuildDate: ";
        assert!(text.starts_with(banner), "no banner in {text:?}");
        let rest = &text[banner.len()..];
        let rest = &rest[rest.find('\n').expect("banner") + 1..];
        let tail = "endian:    little\nblockSize: 4\nrefSize:   4\n\n";
        assert!(rest.starts_with(tail), "bad banner in {text:?}");
        normalize(&rest[tail.len()..])
    }
}

/// Replace the one line which differs from run to run.
pub fn normalize(s: &str) -> String {
    s.lines()
        .map(|l| if l.starts_with("Total Time       = ") { "Total Time       = <n> ms" } else { l })
        .map(|l| format!("{l}\n"))
        .collect()
}

/// Run the `svm` binary in `cwd`.
pub fn svm(cwd: &Path, args: &[&str]) -> Run {
    let out = Command::new(env!("CARGO_BIN_EXE_svm")).current_dir(cwd).args(args).output().expect("run svm");
    assert!(out.stderr.is_empty(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    Run { stdout: out.stdout, exit: out.status.code().expect("exit code") }
}

/// `$TMPDIR/sedona-vm.lock` (`/tmp` when `TMPDIR` is unset or empty).
pub fn vm_lock_path() -> PathBuf {
    let tmp = std::env::var_os("TMPDIR").filter(|t| !t.is_empty()).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/tmp"));
    tmp.join("sedona-vm.lock")
}

/// The machine-wide VM lock, held around every VM run that binds fixed ports: here
/// `x86-test.scode -test`, whose inet::TcpSocketTest binds TCP 1972 and
/// inet::UdpSocketTest UDP 1973 (other agents' gates run the same suite, and the SOX tests
/// bind UDP 1876 under the same lock).  It is an `flock(2)` on [`vm_lock_path`], released
/// when this is dropped (also on panic) or when the process dies, so there are no stale
/// locks.  The file is never removed; the holder writes its pid into it for the "waiting"
/// message only.
///
/// The same code is in `crates/sedona-sox/tests/common/mod.rs` (whose module documentation
/// describes the protocol and the shell side, `scripts/vm-lock.sh`),
/// `crates/sedonacert/tests/common/mod.rs` and `crates/sedonac/src/test/abstract_sox_test.rs`:
/// change them together.
#[derive(Debug)]
pub struct VmLock {
    file: std::fs::File,
}

impl VmLock {
    /// Block until the lock is acquired; panics after 15 minutes (a lock held that long
    /// should fail loudly rather than hang).
    pub fn acquire() -> VmLock {
        VmLock::acquire_at(&vm_lock_path(), std::time::Duration::from_secs(15 * 60))
    }

    /// Lock the file `path` (created if missing), polling every 200 ms; a message goes to
    /// stderr after 5 s of waiting.  Panics after `timeout`.
    pub fn acquire_at(path: &Path, timeout: std::time::Duration) -> VmLock {
        use std::time::{Duration, Instant};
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
