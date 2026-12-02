//! Gate of the `sox` port: the Rust `SoxClient` and the original Java one
//! (`reference/sedona/lib/sedona.jar`) run the same scripted session against the Rust VM
//! (`target/release/svm` running `testdata/golden/scode/platUnix.scode` +
//! `testdata/golden/apps/platUnix.sab`: user `admin`, empty password, sox on UDP 1876).
//!
//! * The script is `tests/java/SoxScript.java` for Java and [`rust_script`] here; every call's
//!   result is printed as one line and the two transcripts must be equal.  It covers
//!   connect (bad password, twice), readVersion, readSchema, the tree (load, children,
//!   parent, child, cache), update/dump, readProp, write, subscribe with events, add,
//!   rename, reorder, link/unlink/links, delete, queryService, invoke (App.save),
//!   all-tree-events, unsubscribe, file put/get (memory and local files, chunkSize, offset,
//!   empty files, missing files), renameFile, the saved `app.sab`, close, and the errors of
//!   most of these.
//! * Each run goes through a recording UDP proxy, against a fresh VM (the script changes
//!   the app).  The SOX payloads of the DASP datagrams (retransmissions dropped) must be
//!   byte-identical in both directions: the requests the clients send, and the responses
//!   and events the VM sends back.
//!
//! Holds the machine-wide VM lock (port 1876).  A missing VM binary or JDK fails the test
//! unless `SEDONA_SOX_ALLOW_SKIP=1` is set.

mod common;

use common::{repo_root, svm_binary, VmLock};
use sedona::util::crc32::crc32;
use sedona::{Buf, Component, Link, Value};
use sedona_sox::dasp::dasp_const::DATAGRAM;
use sedona_sox::dasp::{DaspMsg, DaspSocket};
use sedona_sox::java::JavaProperties;
use sedona_sox::sox::sox_file;
use sedona_sox::sox::{SharedBuf, SoxClient, SoxComponent, TransferListener};
use std::collections::HashSet;
use std::io::{BufRead, BufReader};
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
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
    fn start(svm: &Path, name: &str) -> Vm {
        let root = repo_root();
        let dir = tmp_dir(name);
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

/// A recording UDP proxy in front of 127.0.0.1:1876.
struct Proxy {
    port: i32,
    records: Arc<Mutex<Vec<(char, Vec<u8>)>>>,
    stop: Arc<AtomicBool>,
}

impl Proxy {
    fn start() -> Proxy {
        let front = UdpSocket::bind("127.0.0.1:0").unwrap();
        let back = UdpSocket::bind("127.0.0.1:0").unwrap();
        back.connect("127.0.0.1:1876").unwrap();
        front.set_read_timeout(Some(Duration::from_millis(50))).unwrap();
        back.set_read_timeout(Some(Duration::from_millis(50))).unwrap();
        let port = front.local_addr().unwrap().port() as i32;
        let records: Arc<Mutex<Vec<(char, Vec<u8>)>>> = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let client: Arc<Mutex<Option<SocketAddr>>> = Arc::new(Mutex::new(None));

        let (f, b, r, s, c) = (front.try_clone().unwrap(), back.try_clone().unwrap(), records.clone(), stop.clone(), client.clone());
        std::thread::spawn(move || {
            let mut buf = [0u8; 2048];
            while !s.load(Ordering::SeqCst) {
                if let Ok((n, from)) = f.recv_from(&mut buf) {
                    *c.lock().unwrap() = Some(from);
                    r.lock().unwrap().push(('C', buf[..n].to_vec()));
                    let _ = b.send(&buf[..n]);
                }
            }
        });
        let (f, b, r, s, c) = (front, back, records.clone(), stop.clone(), client);
        std::thread::spawn(move || {
            let mut buf = [0u8; 2048];
            while !s.load(Ordering::SeqCst) {
                if let Ok(n) = b.recv(&mut buf) {
                    r.lock().unwrap().push(('S', buf[..n].to_vec()));
                    if let Some(to) = *c.lock().unwrap() {
                        let _ = f.send_to(&buf[..n], to);
                    }
                }
            }
        });
        Proxy { port, records, stop }
    }

    fn finish(self) -> Vec<(char, Vec<u8>)> {
        std::thread::sleep(Duration::from_millis(300));
        self.stop.store(true, Ordering::SeqCst);
        let v = self.records.lock().unwrap().clone();
        v
    }
}

/// The SOX payloads of the datagrams of one direction, in order, retransmissions dropped
/// (one per session and sequence number), as hex lines.
fn sox_payloads(records: &[(char, Vec<u8>)], dir: char) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for (d, b) in records {
        if *d != dir {
            continue;
        }
        let m = match DaspMsg::decode(b, b.len()) {
            Ok(m) => m,
            Err(e) => panic!("undecodable datagram {:?}: {}", b, e),
        };
        if m.msg_type() != DATAGRAM || !seen.insert((m.session_id(), m.seq_num())) {
            continue;
        }
        let p = m.payload();
        let hex: String = p.iter().map(|b| format!("{:02x}", b)).collect();
        out.push(format!("{} {}", p.first().map(|&c| c as char).unwrap_or('?'), hex));
    }
    out
}

/// A Sedona home with the reference's `lib/sedona.properties` and `manifests/` (read by
/// `Schema.load` on both sides).
fn make_home() -> PathBuf {
    let root = repo_root();
    let home = tmp_dir("sox-home");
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

/// The Java version, `tests/java/SoxScript.java` on the original jar.  `None` when javac is
/// missing and skipping is allowed.
fn java_script(home: &Path, port: i32, scratch: &Path) -> Option<Vec<String>> {
    let root = repo_root();
    let classes = tmp_dir("sox-classes");
    let jar = root.join("reference/sedona/lib/sedona.jar");
    if let Err(e) = common::javac(&classes, &jar, &root.join("crates/sedona-sox/tests/java/SoxScript.java")) {
        e.fail_or_skip();
        return None;
    }
    let out = Command::new("java")
        .arg(format!("-Dsedona.home={}", home.display()))
        .arg("-cp")
        .arg(format!("{}:{}", classes.display(), jar.display()))
        .args(["SoxScript", &port.to_string(), &scratch.display().to_string()])
        .output()
        .unwrap_or_else(|e| panic!("cannot run java: {}", e));
    let _ = std::fs::remove_dir_all(&classes);
    let s = String::from_utf8_lossy(&out.stdout).to_string();
    for l in s.lines() {
        println!("[java] {}", l);
    }
    for l in String::from_utf8_lossy(&out.stderr).lines() {
        println!("[java err] {}", l);
    }
    assert!(out.status.success(), "java SoxScript failed ({})", out.status);
    Some(s.lines().map(|l| l.to_string()).collect())
}

////////////////////////////////////////////////////////////////
// The Rust script (keep in step with SoxScript.java)
////////////////////////////////////////////////////////////////

struct Out(Vec<String>);

impl Out {
    fn p(&mut self, s: impl Into<String>) {
        let s = s.into();
        println!("[rust] {}", s);
        self.0.push(s);
    }

    /// Lines written by a `dump_to`.
    fn dump(&mut self, f: impl FnOnce(&mut Vec<u8>) -> std::io::Result<()>) {
        let mut b = Vec::new();
        f(&mut b).unwrap();
        for l in String::from_utf8(b).unwrap().lines() {
            self.p(l);
        }
    }
}

fn err(e: &sedona_sox::Error) -> String {
    format!("ERR {}", e.to_java_string())
}

fn ids(a: &[i32]) -> String {
    format!("[{}]", a.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(","))
}

fn links(a: &[Link]) -> String {
    let v: Vec<String> =
        a.iter().map(|l| format!("{}.{}->{}.{}", l.from_comp_id, l.from_slot_id, l.to_comp_id, l.to_slot_id)).collect();
    format!("[{}]", v.join(","))
}

fn props(p: &JavaProperties) -> String {
    p.to_string()
}

fn hex(b: &Buf) -> String {
    b.as_slice().iter().map(|x| format!("{:02x}", x)).collect()
}

fn crc(b: &Buf) -> String {
    format!("{:x}", crc32(b.as_slice()) as u32)
}

fn opt(c: &Option<Arc<SoxComponent>>) -> String {
    match c {
        Some(c) => c.to_string(),
        None => "null".to_string(),
    }
}

fn comp(c: &SoxComponent) -> String {
    format!(
        "{} {} {} parent={} perm={} kids={} sub={}",
        c.id(),
        c.name().unwrap_or_else(|| "null".into()),
        c.type_().qname,
        c.parent_id(),
        c.permissions(),
        ids(&c.children_ids()),
        c.subscription()
    )
}

fn tree(o: &mut Out, c: &Arc<SoxComponent>, indent: &str) {
    o.p(format!("{}{}", indent, comp(c)));
    for k in c.children().unwrap() {
        tree(o, &k, &format!("{}  ", indent));
    }
}

fn bytes(n: usize) -> Buf {
    let mut b = Buf::new();
    for i in 0..n {
        b.u1('a' as i32 + (i % 26) as i32);
    }
    b
}

fn shared(b: Buf) -> SharedBuf {
    Arc::new(Mutex::new(b))
}

fn get(c: &SoxComponent, name: &str) -> String {
    c.lock().get_named(name).unwrap().map(|v| v.to_string()).unwrap_or_else(|| "null".into())
}

fn slot(c: &SoxComponent, name: &str) -> sedona::Slot {
    c.lock().slot(name).unwrap()
}

struct Progress(Arc<Mutex<Vec<String>>>);

impl TransferListener for Progress {
    fn progress(&self, transfered: i32, total: i32) {
        self.0.lock().unwrap().push(format!("  progress {} of {}", transfered, total));
    }
}

fn rust_script(port: i32, scratch: &Path) -> Vec<String> {
    let mut o = Out(Vec::new());
    let local: IpAddr = "127.0.0.1".parse().unwrap();
    let sock = DaspSocket::open(-1, None, DaspSocket::SESSION_QUEUING).unwrap();
    let c = SoxClient::new(sock.clone(), local, port, "admin", "");
    o.p(format!("closed before connect {} localId={} remoteId={}", c.is_closed(), c.local_id(), c.remote_id()));
    if let Err(e) = c.read_schema() {
        o.p(format!("readSchema before connect {}", err(&e)));
    }

    // bad password on a second client
    let bad = SoxClient::new(sock.clone(), local, port, "admin", "wrong");
    match bad.connect() {
        Ok(()) => o.p("bad connected!"),
        Err(e) => o.p(format!("bad connect {}", err(&e))),
    }
    std::thread::sleep(Duration::from_millis(200));

    c.connect().unwrap();
    o.p(format!("connected closed={} remoteId={}", c.is_closed(), c.remote_id()));
    if let Err(e) = c.connect() {
        o.p(format!("connect again {}", err(&e)));
    }

    // version and schema
    let v = c.read_version().unwrap();
    o.dump(|b| v.dump_to(b));
    o.p(format!("same version {}", Arc::ptr_eq(&v, &c.read_version().unwrap())));
    let schema = c.read_schema().unwrap();
    for k in schema.kits() {
        o.p(format!("kit {} {} 0x{:x}", k.id, k.name, k.checksum));
    }

    // tree
    let app = c.load_app().unwrap().unwrap();
    tree(&mut o, &app, "");
    let play = c.load(10).unwrap().unwrap();
    let ramp_a = c.load(7).unwrap().unwrap();
    let adder = c.load(2).unwrap().unwrap();
    let admin = c.load(4).unwrap().unwrap();
    let rp = ramp_a.parent().unwrap().unwrap();
    o.p(format!(
        "rampA.parent {} same={} app.parent={}",
        comp(&rp),
        Arc::ptr_eq(&rp, &play),
        opt(&app.parent().unwrap())
    ));
    o.p(format!("child {} none={}", opt(&play.child("rampB").unwrap()), opt(&play.child("nope").unwrap())));
    o.p(format!(
        "cache 7 same={} cache 999={} load -1={}",
        c.cache(7).is_some_and(|x| Arc::ptr_eq(&x, &ramp_a)),
        opt(&c.cache(999)),
        opt(&c.load(-1).unwrap())
    ));
    if let Err(e) = c.load_many(&[7, 999]) {
        o.p(format!("load checked {}", err(&e)));
    }
    let some = c.load_checked(&[7, 999, 2], false).unwrap();
    o.p(format!("load unchecked {} {} {}", opt(&some[0]), opt(&some[1]), opt(&some[2])));

    // update and dump
    let l = |id| c.load(id).unwrap().unwrap();
    c.update_many(
        &[app.clone(), l(1), l(3), admin.clone(), l(5), l(6), play.clone(), ramp_a.clone(), l(8)],
        SoxComponent::CONFIG,
    )
    .unwrap();
    c.update(&adder, SoxComponent::CONFIG | SoxComponent::LINKS | SoxComponent::TREE).unwrap();
    for d in [app.clone(), l(3), admin.clone(), play.clone(), ramp_a.clone(), adder.clone()] {
        o.dump(|b| d.dump_to(b));
    }
    o.p(format!("adder links {}", links(&adder.links())));

    // readProp
    let reads = [
        (0, "appName"),
        (0, "scanPeriod"),
        (0, "hibernationResetsSteadyState"),
        (7, "min"),
        (7, "max"),
        (7, "rampType"),
        (4, "cred"),
        (4, "prov"),
        (4, "perm"),
    ];
    for (id, name) in reads {
        let x = l(id);
        let val = c.read_prop(&x, &slot(&x, name)).unwrap();
        o.p(format!("read {}.{} = {} ({})", id, name, val, val.type_id()));
    }
    if let Err(e) = c.read_prop_id(999, &slot(&ramp_a, "min")) {
        o.p(format!("read 999 {}", err(&e)));
    }
    if let Err(e) = c.read_prop_id(7, &slot(&app, "appName")) {
        o.p(format!("read 7.appName {}", err(&e)));
    }

    // write
    c.write(&ramp_a, &slot(&ramp_a, "max"), &Value::float(90.0)).unwrap();
    c.write(&ramp_a, &slot(&ramp_a, "rampType"), &Value::bool(true)).unwrap();
    c.write(&play, &slot(&play, "meta"), &Value::int(12345)).unwrap();
    c.write(&app, &slot(&app, "appName"), &Value::str("script")).unwrap();
    o.p(format!(
        "after write max={} rampType={} meta={} appName={}",
        c.read_prop(&ramp_a, &slot(&ramp_a, "max")).unwrap(),
        c.read_prop(&ramp_a, &slot(&ramp_a, "rampType")).unwrap(),
        c.read_prop(&play, &slot(&play, "meta")).unwrap(),
        c.read_prop(&app, &slot(&app, "appName")).unwrap()
    ));
    if let Err(e) = c.write(&ramp_a, &slot(&ramp_a, "min"), &Value::int(3)) {
        o.p(format!("write wrong type {}", err(&e)));
    }
    if let Err(e) = c.write_id(999, &slot(&ramp_a, "min"), &Value::float(1.0)) {
        o.p(format!("write 999 {}", err(&e)));
    }

    // subscribe: config events of rampA
    o.p(format!("version soxVer {}", v.props.get_property("soxVer").unwrap_or("null")));
    c.subscribe(&ramp_a, SoxComponent::CONFIG).unwrap();
    o.p(format!("rampA sub={}", ramp_a.subscription()));
    c.write_id(7, &slot(&ramp_a, "min"), &Value::float(25.0)).unwrap();
    std::thread::sleep(Duration::from_millis(1000));
    o.p(format!("rampA cached min={} max={}", get(&ramp_a, "min"), get(&ramp_a, "max")));
    c.subscribe_many(&[play.clone(), adder.clone()], SoxComponent::TREE | SoxComponent::CONFIG | SoxComponent::LINKS)
        .unwrap();
    o.p(format!("play sub={} adder sub={}", play.subscription(), adder.subscription()));

    // add, rename, reorder, links, delete
    let folder = schema.type_named("sys::Folder").unwrap().unwrap();
    let add2 = schema.type_named("math::Add2").unwrap().unwrap();
    let f1 = c.add(&play, &folder, "f1", &[Value::int(1)]).unwrap();
    let a3 = c.add(&play, &add2, "add3", &[Value::int(1)]).unwrap();
    std::thread::sleep(Duration::from_millis(500));
    o.p(format!("added {} {} play kids={}", comp(&f1), comp(&a3), ids(&play.children_ids())));
    if let Err(e) = c.add(&play, &folder, "bad name", &[Value::int(0)]) {
        o.p(format!("add bad name {}", err(&e)));
    }
    if let Err(e) = c.add(&play, &folder, "f9", &[]) {
        o.p(format!("add no config {}", err(&e)));
    }
    if let Err(e) = c.add(&play, &folder, "f9", &[Value::float(0.0)]) {
        o.p(format!("add wrong config {}", err(&e)));
    }
    if let Err(e) = c.add(&play, &folder, "f1", &[Value::int(0)]) {
        o.p(format!("add duplicate {}", err(&e)));
    }
    if let Err(e) = c.rename(&f1, "f2") {
        o.p(format!("rename f1 {}", err(&e)));
    }
    let time = app.child("service").unwrap().unwrap().child("time").unwrap().unwrap();
    match c.rename(&time, "time2") {
        Ok(()) => o.p("renamed time"),
        Err(e) => o.p(format!("rename time {}", err(&e))),
    }
    o.p(format!("renamed {} read={}", comp(&f1), c.read_prop(&f1, &slot(&f1, "meta")).unwrap()));
    if let Err(e) = c.rename(&f1, "toolongname") {
        o.p(format!("rename too long {}", err(&e)));
    }
    let kids = play.children_ids();
    let mut rev: Vec<i32> = kids.iter().rev().copied().collect();
    c.reorder(&play, &rev).unwrap();
    o.p(format!("reordered {}", ids(&play.children_ids())));
    if let Err(e) = c.reorder(&play, &[1, 2]) {
        o.p(format!("reorder length {}", err(&e)));
    }
    rev[0] = 999;
    if let Err(e) = c.reorder(&play, &rev) {
        o.p(format!("reorder ids {}", err(&e)));
    }
    let link = Link::new(ramp_a.id(), slot(&ramp_a, "out").id, a3.id(), slot(&a3, "in1").id);
    c.link(&link).unwrap();
    o.p(format!("links a3 {} rampA {}", links(&c.links(&a3).unwrap()), links(&c.links_id(ramp_a.id()).unwrap())));
    c.unlink(&link).unwrap();
    o.p(format!("unlinked a3 {}", links(&c.links(&a3).unwrap())));
    if let Err(e) = c.link(&Link::new(999, 1, a3.id(), 1)) {
        o.p(format!("link bad {}", err(&e)));
    }
    c.delete(&f1).unwrap();
    o.p(format!("deleted play kids={} cache={}", ids(&play.children_ids()), opt(&c.cache(f1.id()))));
    if let Err(e) = c.delete(&f1) {
        o.p(format!("delete again {}", err(&e)));
    }
    std::thread::sleep(Duration::from_millis(1000));
    o.p(format!("play after events {} meta={}", comp(&play), get(&play, "meta")));
    o.p(format!("adder after events {} links={}", comp(&adder), links(&adder.links())));

    // services
    for s in ["sox::SoxService", "sys::UserService", "web::WebService", "sys::Folder", "pstore::PstoreService"] {
        let t = schema.type_named(s).unwrap().unwrap();
        o.p(format!("query {} {}", s, ids(&c.query_service(&t).unwrap())));
    }

    // invoke
    if let Err(e) = c.invoke(&app, &slot(&app, "save"), Some(&Value::int(3))) {
        o.p(format!("invoke bad arg {}", err(&e)));
    }
    c.invoke(&app, &slot(&app, "save"), None).unwrap();
    o.p("invoked save");

    // all tree events
    c.subscribe_to_all_tree_events().unwrap();
    o.p(format!("all tree: rampA sub={} admin sub={}", ramp_a.subscription(), admin.subscription()));
    c.unsubscribe_to_all_tree_events().unwrap();
    o.p(format!("all tree off: rampA sub={} admin sub={}", ramp_a.subscription(), admin.subscription()));
    c.unsubscribe_many(&[play.clone(), adder.clone()], SoxComponent::TREE | SoxComponent::CONFIG).unwrap();
    c.unsubscribe(&ramp_a, SoxComponent::CONFIG).unwrap();
    o.p(format!(
        "unsubscribed play={} adder={} rampA={}",
        play.subscription(),
        adder.subscription(),
        ramp_a.subscription()
    ));

    // files
    let mut h = JavaProperties::new();
    h.put("chunkSize", "10");
    let progress = Arc::new(Mutex::new(Vec::new()));
    let r = c
        .put_file("t1.txt", sox_file::make_buf(shared(bytes(95))), Some(h), Some(Arc::new(Progress(progress.clone()))))
        .unwrap();
    for l in progress.lock().unwrap().drain(..) {
        o.p(l);
    }
    o.p(format!("put t1 {}", props(&r)));
    let got = shared(Buf::new());
    let r = c.get_file("t1.txt", sox_file::make_buf(got.clone()), None, None).unwrap();
    let g = got.lock().unwrap().clone();
    o.p(format!("get t1 {} {} {}", props(&r), g.size, hex(&g)));
    let mut h = JavaProperties::new();
    h.put("offset", "5");
    h.put("fileSize", "20");
    let got = shared(Buf::new());
    let r = c.get_file("t1.txt", sox_file::make_buf(got.clone()), Some(h), None).unwrap();
    let g = got.lock().unwrap().clone();
    o.p(format!("get t1 slice {} {} {}", props(&r), g.size, hex(&g)));
    c.rename_file("t1.txt", "t2.txt").unwrap();
    if let Err(e) = c.get_file("t1.txt", sox_file::make_buf(shared(Buf::new())), None, None) {
        o.p(format!("get renamed {}", err(&e)));
    }
    let got = shared(Buf::new());
    let r = c.get_file("t2.txt", sox_file::make_buf(got.clone()), None, None).unwrap();
    let g = got.lock().unwrap().clone();
    o.p(format!("get t2 {} {} {}", props(&r), g.size, crc(&g)));
    let r = c.put_file("e.txt", sox_file::make_buf(shared(Buf::new())), None, None).unwrap();
    o.p(format!("put empty {}", props(&r)));
    let got = shared(Buf::new());
    let r = c.get_file("e.txt", sox_file::make_buf(got.clone()), None, None).unwrap();
    o.p(format!("get empty {} {}", props(&r), got.lock().unwrap().size));
    let local = scratch.join("local.bin");
    bytes(3000).write_file(&local).unwrap();
    let r = c.put_file("big.bin", sox_file::make(&local), None, None).unwrap();
    o.p(format!("put local {}", props(&r)));
    let back = scratch.join("back.bin");
    let r = c.get_file("big.bin", sox_file::make(&back), None, None).unwrap();
    let bb = Buf::read_file(&back).unwrap();
    o.p(format!("get local {} {} {}", props(&r), bb.size, crc(&bb)));
    if let Err(e) = c.put_file("x.txt", sox_file::make(&scratch.join("missing.bin")), None, None) {
        o.p(format!("put missing {}", err(&e).replace(&scratch.display().to_string(), "<scratch>")));
    }
    let got = shared(Buf::new());
    let r = c.get_file("app.sab", sox_file::make_buf(got.clone()), None, None).unwrap();
    let g = got.lock().unwrap().clone();
    o.p(format!("get app.sab {} {} {}", props(&r), g.size, crc(&g)));
    if let Err(e) = c.rename_file("nope.txt", "nope2.txt") {
        o.p(format!("rename missing {}", err(&e)));
    }

    // close
    c.close();
    o.p(format!(
        "closed {} localId={} remoteId={} cache 7={}",
        c.is_closed(),
        c.local_id(),
        c.remote_id(),
        opt(&c.cache(7))
    ));
    if let Err(e) = c.read_schema() {
        o.p(format!("readSchema after close {}", e.class_name()));
    }
    if let Err(e) = c.read_prop_id(7, &slot(&ramp_a, "min")) {
        o.p(format!("readProp after close {}", err(&e)));
    }
    sock.close();
    o.p("done");
    o.0
}

#[test]
fn sox_client_matches_java_against_rust_vm() {
    let svm = match svm_binary() {
        Some(s) => s,
        None => {
            common::skip("target/release/svm not built (cargo build --release -p sedona-vm)");
            return;
        }
    };
    // both clients resolve manifests through this home (set before anything reads Env)
    let home = make_home();
    std::env::set_var("SEDONA_HOME", &home);
    let _lock = VmLock::acquire();

    // Java first, against a fresh VM
    let java_scratch = tmp_dir("sox-java-scratch");
    let (java_lines, java_wire) = {
        let _vm = Vm::start(&svm, "sox-vm-java");
        let proxy = Proxy::start();
        let lines = match java_script(&home, proxy.port, &java_scratch) {
            Some(l) => l,
            None => return,
        };
        (lines, proxy.finish())
    };

    // then Rust, against another fresh VM
    let rust_scratch = tmp_dir("sox-rust-scratch");
    let (rust_lines, rust_wire) = {
        let _vm = Vm::start(&svm, "sox-vm-rust");
        let proxy = Proxy::start();
        let lines = rust_script(proxy.port, &rust_scratch);
        (lines, proxy.finish())
    };
    let _ = std::fs::remove_dir_all(&java_scratch);
    let _ = std::fs::remove_dir_all(&rust_scratch);
    let _ = std::fs::remove_dir_all(&home);

    assert_eq!(rust_lines.last().map(|s| s.as_str()), Some("done"));
    for (i, (r, j)) in rust_lines.iter().zip(java_lines.iter()).enumerate() {
        assert_eq!(r, j, "transcript line {} differs", i + 1);
    }
    assert_eq!(rust_lines.len(), java_lines.len());

    for dir in ['C', 'S'] {
        let j = sox_payloads(&java_wire, dir);
        let r = sox_payloads(&rust_wire, dir);
        for l in &j {
            println!("[java wire {}] {}", dir, l);
        }
        for l in &r {
            println!("[rust wire {}] {}", dir, l);
        }
        for (i, (a, b)) in r.iter().zip(j.iter()).enumerate() {
            assert_eq!(a, b, "{} sox message {} differs", dir, i + 1);
        }
        assert_eq!(r.len(), j.len(), "number of {} sox messages", dir);
    }
}
