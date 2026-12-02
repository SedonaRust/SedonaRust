//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   12 Jun 07  Brian Frank  Creation
//

//! Port of `sedonac.test.AbstractSoxTest`: the base of `SoxTest`, `SecurityTest` and
//! `PstoreTest`.  `test()` builds the test's app, compiles an image of its kits into
//! `{home}/test`, spawns the VM on it and runs the test's `doTest` against it over SOX.
//!
//! As in the original, `{home}/bin/svm` is first copied into the test directory ("so we
//! mimic a live installation": the provisioning tests read it back over SOX), then the VM
//! is started there as `svm kits.scode app.sab`, the bare name looked up in `PATH`
//! (`Runtime.exec`): the gate puts `{home}/bin` (holding the Rust VM, a copy of
//! `target/release/svm`) first in `PATH`; with no `svm` in `PATH` the tests fail with the
//! original's "Cannot run program" error.  Its stdout is echoed with a `[s] ` prefix by a
//! thread that is not joined; at the end the VM gets SIGTERM (`Process.destroy()`).
//!
//! The VM's `sox::SoxService` binds UDP port 1876, which other processes on this machine
//! may be using for their own VMs: while a VM runs the test holds the machine-wide lock,
//! an `flock(2)` on `$TMPDIR/sedona-vm.lock`, see [`VmLock`].

use super::Test;
use crate::compiler::Compiler;
use sedona::offline::{CompRef, OfflineApp, OfflineComponent};
use sedona::util::{file_util, user_util};
use sedona::{Buf, Component, Schema, Slot, Type, Value};
use sedona_sox::dasp::DaspSocket;
use sedona_sox::sox::{SoxClient, SoxComponent};
use std::fmt::Display;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub const TREE: i32 = SoxComponent::TREE;
pub const CONFIG: i32 = SoxComponent::CONFIG;
pub const RUNTIME: i32 = SoxComponent::RUNTIME;
pub const LINKS: i32 = SoxComponent::LINKS;

////////////////////////////////////////////////////////////////
// Exceptions
////////////////////////////////////////////////////////////////

/// A Java call that can throw: the value, or the exception escapes the test method (a
/// panic with its `toString()`, which `Test::run_method` prints).
pub fn ok<T, E: Display>(r: Result<T, E>) -> T {
    r.unwrap_or_else(|e| std::panic::panic_any(e.to_string()))
}

/// Dereferencing `null`.
pub fn npe() -> ! {
    std::panic::panic_any("java.lang.NullPointerException".to_string())
}

/// A non-null reference.
pub fn some<T>(o: Option<T>) -> T {
    o.unwrap_or_else(|| npe())
}

/// What a `catch (Exception e)` caught: a checked exception (`Err`), or an unchecked one
/// (`RuntimeException`: `NullPointerException`, `IllegalArgumentException`, ... and the
/// test's own `TestException`), which the port raises as a panic carrying its `toString()`.
pub enum Caught {
    Ex(sedona_sox::Error),
    Unchecked(String),
}

impl Caught {
    /// `e.printStackTrace()`: `toString()` on stderr (no frames, as everywhere in the port).
    pub fn print_stack_trace(&self) {
        match self {
            Caught::Ex(e) => e.print_stack_trace(),
            Caught::Unchecked(s) => eprintln!("{}", s),
        }
    }
}

/// `try { f() } catch (Exception e)`: Java's `catch (Exception e)` also catches the
/// unchecked exceptions thrown inside the client, so a panic in `f` is caught as well
/// (`Test::run_method` silences the panic hook while a test method runs).
pub fn catch_exception<T>(f: impl FnOnce() -> sedona_sox::Result<T>) -> Result<T, Caught> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(Ok(v)) => Ok(v),
        Ok(Err(e)) => Err(Caught::Ex(e)),
        Err(p) => Err(Caught::Unchecked(panic_string(p))),
    }
}

/// The `toString()` a panic payload carries (the port panics with `String`s).
pub fn panic_string(p: Box<dyn std::any::Any + Send>) -> String {
    match p.downcast::<String>() {
        Ok(s) => *s,
        Err(p) => match p.downcast::<&'static str>() {
            Ok(s) => s.to_string(),
            Err(_) => "java.lang.RuntimeException".to_string(),
        },
    }
}

/// `catch (Exception e) { ex = e; }`: whether `f` threw (checked or unchecked).
pub fn threw<T>(f: impl FnOnce() -> sedona_sox::Result<T>) -> bool {
    catch_exception(f).is_err()
}

////////////////////////////////////////////////////////////////
// Offline components
////////////////////////////////////////////////////////////////

/// What the tests read from an `OfflineComponent` of the app they built (after
/// `assignIds`): `comp.id()`, `comp.type`, `comp.name()`.
#[derive(Clone)]
pub struct OComp {
    pub r: CompRef,
    pub id: i32,
    pub type_: Type,
    pub name: String,
}

impl OComp {
    pub fn of(app: &OfflineApp, r: CompRef) -> OComp {
        let c = app.comp(r);
        OComp { r, id: c.id(), type_: c.type_().clone(), name: c.name() }
    }

    /// `comp.type.slot(name, true)`
    pub fn slot(&self, name: &str) -> Slot {
        ok(self.type_.slot_checked(name))
    }
}

/// `schema.type(qname)`
pub fn type_named(schema: &Schema, qname: &str) -> Type {
    some(ok(schema.type_named(qname)))
}

/// `new OfflineComponent(schema.type(qname), name)`
pub fn new_comp(schema: &Schema, qname: &str, name: &str) -> OfflineComponent {
    ok(OfflineComponent::with_name(type_named(schema, qname), name))
}

/// `addAdmin(users, name, pass)`
pub fn add_admin(app: &mut OfflineApp, users: CompRef, name: &str, pass: &str) -> CompRef {
    let schema = app.comp(users).type_().schema().clone();
    let u = ok(app.add(users, new_comp(&schema, "sys::User", name)));
    let c = app.comp_mut(u);
    ok(c.set_buf_named("cred", Buf::from_bytes(user_util::credentials(name, pass).to_vec())));
    ok(c.set_int_named("perm", 0xffffffff_u32 as i32));
    ok(c.set_int_named("prov", 0xff));
    u
}

////////////////////////////////////////////////////////////////
// AbstractSoxTest
////////////////////////////////////////////////////////////////

/// The subclass part: `buildApp` and `doTest`.
pub trait AbstractSoxTest {
    fn sox(&mut self) -> &mut SoxEnv;

    /// `buildApp()`: also sets `sox().schema`.
    fn build_app(&mut self, t: &mut Test) -> OfflineApp;

    /// `doTest()`
    fn do_test(&mut self, t: &mut Test);
}

/// The fields of `AbstractSoxTest`: `proc`, `sock`, `schema`, `client` (plus the VM lock).
#[derive(Default)]
pub struct SoxEnv {
    pub proc: Option<VmProcess>,
    pub sock: Option<Arc<DaspSocket>>,
    pub schema: Option<Schema>,
    pub client: Option<SoxClient>,
    lock: Option<VmLock>,
}

/// `test()`
pub fn test<T: AbstractSoxTest>(x: &mut T, t: &mut Test) {
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        start_server(x, t);
        x.do_test(t);
    }));
    // finally
    let r2 = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        sedona::component::set_test_mode(false);
        stop_client(x.sox());
        stop_server(x.sox());
    }));
    // whatever happens, the VM is gone and the lock released here
    let env = x.sox();
    if let Some(mut p) = env.proc.take() {
        p.destroy();
    }
    env.lock = None;
    // an exception thrown by the finally block replaces the pending one, as in Java
    if let Err(p) = r2 {
        std::panic::resume_unwind(p);
    }
    if let Err(p) = r {
        std::panic::resume_unwind(p);
    }
}

//////////////////////////////////////////////////////////////////////////
// Client
//////////////////////////////////////////////////////////////////////////

fn stop_client(env: &mut SoxEnv) {
    // try { client.close(); } catch (Exception e) {}: a null client is ignored
    if let Some(c) = &env.client {
        c.close();
    }
}

//////////////////////////////////////////////////////////////////////////
// Server App
//////////////////////////////////////////////////////////////////////////

fn start_server<T: AbstractSoxTest>(x: &mut T, t: &mut Test) {
    x.sox().sock = Some(ok(DaspSocket::open(-1, None, DaspSocket::SESSION_QUEUING)));
    let app = x.build_app(t);
    let sab = write_app_file(t, &app);
    let scode = write_scode_file(t, &app.schema);
    let env = x.sox();
    spawn_app(env, t, &scode, &sab);
}

fn write_app_file(t: &mut Test, app: &OfflineApp) -> PathBuf {
    let file = t.test_dir().join("app.sab");
    let mut buf = ok(app.encode_app_binary());
    buf.flip();
    // buf.writeTo(file)
    let r = std::fs::File::create(&file).and_then(|mut f| buf.write_to(&mut f));
    if let Err(e) = r {
        std::panic::panic_any(sedona::util::Exception::from(e).to_java_string());
    }
    file
}

fn write_scode_file(t: &mut Test, schema: &Schema) -> PathBuf {
    // write build file
    let file = t.test_dir().join("kits.xml");
    let mut s = String::new();
    s.push_str("<sedonaCode endian='little' blockSize='4'\n");
    s.push_str("   refSize='4' main='sys::Sys.main' debug='true' test='true'>\n");
    for kit in schema.kits() {
        s.push_str(&format!("<depend on='{} 0+'/>\n", kit.name));
    }
    s.push_str("</sedonaCode>\n");
    if let Err(e) = std::fs::write(&file, s) {
        std::panic::panic_any(sedona::util::Exception::from(e).to_java_string());
    }

    // compile build file
    out_print!("-- Compile {}", file.display());
    let _ = std::io::stdout().flush();
    let mut c = Compiler::new();
    ok(c.compile(&file));
    t.test_dir().join("kits.scode")
}

fn spawn_app(env: &mut SoxEnv, t: &mut Test, scode: &Path, sab: &Path) {
    // copy svm to tempDir (so we mimic a live installation)
    let exe = sedona::env::home().join("bin").join(svm_name());
    let exe_name = svm_name();
    ok(file_util::copy_file(&exe, &t.test_dir().join(exe_name)));

    let scode_name = scode.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let sab_name = sab.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let cmd = format!("{} {} {}", exe_name, scode_name, sab_name);
    out_println!("###### {} ######", cmd);

    // UDP port 1876 is shared with every other VM on this machine
    env.lock = Some(VmLock::acquire());

    // Runtime.exec(cmd, null, testDir()): the bare name, looked up in PATH (not the copy
    // just made, nor bin/svm unless <home>/bin is in PATH)
    let dir = t.test_dir();
    env.proc = Some(VmProcess::spawn(exe_name, &[&scode_name, &sab_name], &dir));
}

fn stop_server(env: &mut SoxEnv) {
    some(env.sock.as_ref()).close();
    if let Some(mut p) = env.proc.take() {
        p.destroy();
    }
    env.lock = None;
}

/// `getSvmName()`
pub fn svm_name() -> &'static str {
    if cfg!(windows) {
        "svm.exe"
    } else {
        "svm"
    }
}

impl SoxEnv {
    pub fn client(&self) -> &SoxClient {
        some(self.client.as_ref())
    }

    pub fn schema(&self) -> &Schema {
        some(self.schema.as_ref())
    }

    pub fn sock(&self) -> Arc<DaspSocket> {
        some(self.sock.clone())
    }

    ////////////////////////////////////////////////////////////////
    // Simple Reads/Invokes
    ////////////////////////////////////////////////////////////////

    pub fn read(&self, comp: &OComp, slot_name: &str) -> sedona_sox::Result<Value> {
        let slot = comp.type_.slot_checked(slot_name)?;
        self.client().read_prop_id(comp.id, &slot)
    }

    pub fn read_bool(&self, comp: &OComp, slot_name: &str) -> sedona_sox::Result<bool> {
        Ok(self.read(comp, slot_name)?.as_bool()?)
    }

    pub fn read_byte(&self, comp: &OComp, slot_name: &str) -> sedona_sox::Result<i32> {
        Ok(self.read(comp, slot_name)?.as_byte()?)
    }

    pub fn read_short(&self, comp: &OComp, slot_name: &str) -> sedona_sox::Result<i32> {
        Ok(self.read(comp, slot_name)?.as_short()?)
    }

    pub fn read_int(&self, comp: &OComp, slot_name: &str) -> sedona_sox::Result<i32> {
        Ok(self.read(comp, slot_name)?.as_int()?)
    }

    pub fn read_long(&self, comp: &OComp, slot_name: &str) -> sedona_sox::Result<i64> {
        Ok(self.read(comp, slot_name)?.as_long()?)
    }

    pub fn read_float(&self, comp: &OComp, slot_name: &str) -> sedona_sox::Result<f32> {
        Ok(self.read(comp, slot_name)?.as_float()?)
    }

    pub fn read_double(&self, comp: &OComp, slot_name: &str) -> sedona_sox::Result<f64> {
        Ok(self.read(comp, slot_name)?.as_double()?)
    }

    pub fn read_buf(&self, comp: &OComp, slot_name: &str) -> sedona_sox::Result<Buf> {
        Ok(self.read(comp, slot_name)?.as_buf()?.clone())
    }

    pub fn read_str(&self, comp: &OComp, slot_name: &str) -> sedona_sox::Result<String> {
        Ok(self.read(comp, slot_name)?.as_str()?.to_string())
    }

    pub fn write(&self, comp: &OComp, slot_name: &str, val: i32) -> sedona_sox::Result<()> {
        let slot = comp.type_.slot_checked(slot_name)?;
        self.client().write_id(comp.id, &slot, &Value::int(val))
    }

    pub fn invoke(&self, comp: &OComp, slot_name: &str, arg: Option<&Value>) -> sedona_sox::Result<()> {
        let slot = comp.type_.slot_checked(slot_name)?;
        self.client().invoke_id(comp.id, &slot, arg)
    }

    pub fn invoke_int(&self, comp: &OComp, slot_name: &str, arg: i32) -> sedona_sox::Result<()> {
        self.invoke(comp, slot_name, Some(&Value::int(arg)))
    }
}

//////////////////////////////////////////////////////////////////////////
// Utils
//////////////////////////////////////////////////////////////////////////

pub fn trace(msg: &str) {
    out_println!("[>] {}", msg);
}

pub fn pause() {
    std::thread::sleep(Duration::from_millis(100));
}

/// `Thread.sleep(ms)`
pub fn sleep(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

////////////////////////////////////////////////////////////////
// The VM process
////////////////////////////////////////////////////////////////

/// `proc` plus the "ProcOut" thread that echoes its stdout as `[s] <line>`.  Destroyed
/// (terminated and reaped) by [`VmProcess::destroy`] or on drop.
pub struct VmProcess {
    child: Option<Child>,
    out: Option<JoinHandle<()>>,
}

impl VmProcess {
    /// `Runtime.exec(cmd, null, dir)`; the VM's stderr is not read (as in the original).
    /// `program` is a bare name, looked up in `PATH` as the JDK does.
    fn spawn(program: &str, args: &[&str], dir: &Path) -> VmProcess {
        let child = Command::new(program).args(args).current_dir(dir).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
        let mut child = match child {
            Ok(c) => c,
            // the JDK's (jspawnhelper) message: "Exec failed, error: 2 (No such file or
            // directory) ", with that trailing space
            Err(e) => std::panic::panic_any(format!(
                "java.io.IOException: Cannot run program \"{}\" (in directory \"{}\"): Exec failed, error: {} ({}) ",
                program,
                dir.display(),
                e.raw_os_error().unwrap_or(0),
                strerror(&e)
            )),
        };
        let out = child.stdout.take().and_then(|stdout| {
            std::thread::Builder::new()
                .name("ProcOut".to_string())
                .spawn(move || {
                    let mut input = BufReader::new(stdout);
                    let mut line = Vec::new();
                    loop {
                        line.clear();
                        match input.read_until(b'\n', &mut line) {
                            Ok(0) => break,
                            Ok(_) => {
                                // BufferedReader.readLine: \n, \r or \r\n end a line
                                while matches!(line.last(), Some(b'\n') | Some(b'\r')) {
                                    line.pop();
                                }
                                out_println!("[s] {}", String::from_utf8_lossy(&line));
                            }
                            Err(e) => {
                                eprintln!("{}", sedona::util::Exception::from(e).to_java_string());
                                break;
                            }
                        }
                    }
                })
                .ok()
        });
        VmProcess { child: Some(child), out }
    }

    /// `proc.destroy(); proc.waitFor();`: SIGTERM (`Process.destroy()` on Unix), then
    /// reap.  The "ProcOut" thread is not joined (nor is it in the original): it prints
    /// the VM's last lines when it gets to them, possibly after the test's next lines.
    fn destroy(&mut self) {
        if let Some(mut child) = self.child.take() {
            terminate(&mut child);
            let _ = child.wait();
        }
        self.out.take();
    }
}

/// `Process.destroy()`: SIGTERM on Unix (sent with kill(1), which needs no `unsafe`;
/// `Child::kill` would send SIGKILL), `TerminateProcess` elsewhere.  The child is not
/// reaped yet, so its pid cannot have been reused.
fn terminate(child: &mut Child) {
    if cfg!(unix) {
        if let Ok(None) = child.try_wait() {
            let sent = Command::new("kill")
                .arg("-TERM")
                .arg(child.id().to_string())
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if sent {
                return;
            }
        } else {
            return;
        }
    }
    let _ = child.kill();
}

/// The C library's message for an OS error (`strerror`): the `io::Error` text without
/// its " (os error N)" suffix.
fn strerror(e: &std::io::Error) -> String {
    let s = e.to_string();
    match s.rfind(" (os error ") {
        Some(i) => s[..i].to_string(),
        None => s,
    }
}

impl Drop for VmProcess {
    fn drop(&mut self) {
        self.destroy();
    }
}

////////////////////////////////////////////////////////////////
// The VM lock
////////////////////////////////////////////////////////////////

/// The machine-wide VM lock on the fixed ports (UDP 1876 here; the VM test suite's TCP 1972
/// / UDP 1973 too): an `flock(2)` on the regular file `$TMPDIR/sedona-vm.lock` (`/tmp`
/// when `TMPDIR` is unset or empty).  Dropping the lock releases it, which also happens
/// when the test fails (unwinding), and the kernel releases it when the process dies, so a
/// killed run leaves no stale lock.  The file is never removed; the holder writes its pid
/// into it for the "waiting" message only.
///
/// Not in the original (`AbstractSoxTest` just spawns `svm`).  The same code is in
/// `crates/sedona-sox/tests/common/mod.rs` (whose module documentation describes the
/// protocol and the shell side, `scripts/vm-lock.sh`), `crates/sedonacert/tests/common/mod.rs`
/// and `crates/svm/tests/common/mod.rs`: change them together.
pub struct VmLock {
    file: std::fs::File,
}

impl VmLock {
    pub fn path() -> PathBuf {
        let tmp = std::env::var_os("TMPDIR").filter(|t| !t.is_empty()).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/tmp"));
        tmp.join("sedona-vm.lock")
    }

    /// Block until the lock is acquired (at most 15 minutes: a lock held that long fails
    /// the test rather than hanging it).  Messages go to stderr only.
    pub fn acquire() -> VmLock {
        VmLock::acquire_at(&VmLock::path(), Duration::from_secs(15 * 60))
    }

    /// Lock the file `path` (created if missing), polling every 200 ms; a message goes to
    /// stderr after 5 s of waiting.
    fn acquire_at(path: &Path, timeout: Duration) -> VmLock {
        let file = match std::fs::OpenOptions::new().create(true).write(true).open(path) {
            Ok(f) => f,
            Err(e) => std::panic::panic_any(format!("java.io.IOException: cannot open VM lock {}: {}", path.display(), e)),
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
                        std::panic::panic_any(format!(
                            "java.lang.IllegalStateException: timed out after {}s waiting for VM lock {}",
                            timeout.as_secs(),
                            path.display()
                        ));
                    }
                    std::thread::sleep(Duration::from_millis(200));
                }
                Err(std::fs::TryLockError::Error(e)) => {
                    std::panic::panic_any(format!("java.io.IOException: cannot lock VM lock {}: {}", path.display(), e))
                }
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

#[cfg(test)]
mod vm_lock_tests {
    use super::*;

    /// A second holder waits until the first releases, a held lock times out, and a killed
    /// holder's lock is free at once (no stale-lock takeover any more).
    #[test]
    fn vm_lock_excludes_and_is_released_by_drop_and_death() {
        let dir = std::env::temp_dir().join(format!("sedonac-vm-lock-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("sedona-vm.lock");

        let first = VmLock::acquire_at(&path, Duration::from_secs(10));
        assert_eq!(std::fs::read_to_string(&path).unwrap().trim(), std::process::id().to_string());
        let p = path.clone();
        let r = std::thread::spawn(move || VmLock::acquire_at(&p, Duration::from_millis(500))).join();
        assert!(r.is_err(), "a held lock must time out");
        drop(first);
        drop(VmLock::acquire_at(&path, Duration::from_secs(1)));

        // another process holds it (python3's flock, as scripts/vm-lock.sh takes it) and is
        // killed with SIGKILL: the lock is free at once
        let mut child = Command::new("python3")
            .args(["-B", "-c", "import fcntl, sys, time\nf = open(sys.argv[1], 'a')\nfcntl.flock(f, fcntl.LOCK_EX)\nprint('locked', flush=True)\ntime.sleep(60)"])
            .arg(&path)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap()).read_line(&mut line).unwrap();
        assert_eq!(line.trim(), "locked");
        let p = path.clone();
        let r = std::thread::spawn(move || VmLock::acquire_at(&p, Duration::from_millis(500))).join();
        assert!(r.is_err(), "another process's lock must exclude");
        child.kill().unwrap();
        child.wait().unwrap();
        let start = Instant::now();
        drop(VmLock::acquire_at(&path, Duration::from_secs(5)));
        assert!(start.elapsed() < Duration::from_secs(2));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
