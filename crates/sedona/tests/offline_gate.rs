//! Gate of package `sedona.offline`: app conversion against the original tools.
//!
//! * `.sax` -> `.sab`: `apps/{test,platUnix}.sax` decoded and binary encoded must equal
//!   `testdata/golden/apps/*.sab` byte for byte.
//! * `.sab` -> `.sax`: the golden `.sab` files decoded and XML encoded must equal what
//!   the original `sedonac` writes for them, recorded in `tests/data/offline`:
//!   `<name>.sab.sax` (`sedonac -outDir out <name>.sab`) and `test.sab.nochk.sax`
//!   (`sedonac -noChecksum ...`).
//! * The RAM / FLASH estimates are the ones `sedonac` reported for these conversions.
//! * `apps/platWin32*.sax` and `tests/data/offline/values.sax` (a `sys::TestComp` app with
//!   long, double, Buf, Str escapes, null and -0.0 values) the same way, against the
//!   `.sab` / `.sab.sax` files the original `sedonac` wrote for them, recorded in
//!   `tests/data/offline`.
//!
//! The schema comes from a Sedona home made of the golden kits and manifests.

use sedona::manifest::ManifestDb;
use sedona::offline::{OfflineApp, OfflineComponent, OfflineError, OfflineLink};
use sedona::{Buf, Component};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn data(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/offline").join(name)
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let dest = to.join(path.file_name().unwrap());
        if path.is_dir() {
            copy_dir(&path, &dest);
        } else {
            std::fs::copy(&path, &dest).unwrap();
        }
    }
}

/// A Sedona home with the golden kits (in `kits/<name>/`) and manifests, shared by all
/// tests of this file (the database caches schemas, so components of apps decoded in
/// different tests share slot identities, as they do in one JVM).
fn db() -> &'static ManifestDb {
    static DB: OnceLock<ManifestDb> = OnceLock::new();
    DB.get_or_init(|| {
        let home = std::env::temp_dir().join(format!("sedona-offline-gate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let root = repo_root();
        for entry in std::fs::read_dir(root.join("testdata/golden/kits")).unwrap() {
            let path = entry.unwrap().path();
            let n = path.file_name().unwrap().to_string_lossy().into_owned();
            if !n.ends_with(".kit") {
                continue;
            }
            let d = home.join("kits").join(&n[..n.find('-').unwrap()]);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::copy(&path, d.join(&n)).unwrap();
        }
        copy_dir(&root.join("testdata/golden/manifests"), &home.join("manifests"));
        ManifestDb::new(&home.canonicalize().unwrap())
    })
}

fn sax(name: &str) -> OfflineApp {
    OfflineApp::decode_app_from(db(), &repo_root().join("apps").join(format!("{}.sax", name))).unwrap()
}

fn sab(name: &str) -> OfflineApp {
    OfflineApp::decode_app_from(db(), &repo_root().join("testdata/golden/apps").join(format!("{}.sab", name))).unwrap()
}

fn golden_sab(name: &str) -> Vec<u8> {
    std::fs::read(repo_root().join("testdata/golden/apps").join(format!("{}.sab", name))).unwrap()
}

fn xml_string(app: &OfflineApp, nochk: bool) -> String {
    String::from_utf8(app.encode_app_xml_bytes(nochk).unwrap()).unwrap()
}

#[test]
fn sax_to_sab_matches_golden() {
    for (name, ram, flash) in [("test", 16868, 609), ("platUnix", 16728, 566)] {
        let app = sax(name);
        let bytes = app.encode_app_binary().unwrap();
        assert!(bytes.as_slice() == golden_sab(name).as_slice(), "{}.sax -> .sab differs from golden", name);
        assert_eq!(app.ram_size(), ram, "{} RAM", name);
        assert_eq!(app.flash_size().unwrap(), flash, "{} FLASH", name);
    }
}

/// `(name, .sax file, RAM, FLASH)` of the apps whose outputs of the original are recorded
/// in `tests/data/offline`.
fn recorded_apps() -> Vec<(&'static str, PathBuf, i32, i32)> {
    let apps = repo_root().join("apps");
    vec![
        ("platWin32", apps.join("platWin32.sax"), 16736, 579),
        ("platWin32hib", apps.join("platWin32hib.sax"), 16736, 567),
        ("platWin32wdft", apps.join("platWin32wdft.sax"), 16736, 567),
        ("platWin32yield", apps.join("platWin32yield.sax"), 16736, 567),
        ("values", data("values.sax"), 536, 183),
    ]
}

#[test]
fn recorded_apps_match_original() {
    for (name, sax_file, ram, flash) in recorded_apps() {
        let sab_file = data(&format!("{}.sab", name));
        let expected_sab = std::fs::read(&sab_file).unwrap();

        // .sax -> .sab
        let app = OfflineApp::decode_app_from(db(), &sax_file).unwrap();
        assert!(app.encode_app_binary().unwrap().as_slice() == expected_sab.as_slice(), "{}.sax -> .sab", name);
        assert_eq!(app.ram_size(), ram, "{} RAM", name);
        assert_eq!(app.flash_size().unwrap(), flash, "{} FLASH", name);

        // .sab -> .sax and .sab -> .sab
        let app = OfflineApp::decode_app_from(db(), &sab_file).unwrap();
        let expected = std::fs::read_to_string(data(&format!("{}.sab.sax", name))).unwrap();
        assert_eq!(xml_string(&app, false), expected, "{}.sab -> .sax", name);
        assert!(app.encode_app_binary().unwrap().as_slice() == expected_sab.as_slice(), "{}.sab -> .sab", name);
        assert_eq!(app.ram_size(), ram, "{} RAM", name);
    }
    let expected = std::fs::read_to_string(data("platWin32.sab.nochk.sax")).unwrap();
    let app = OfflineApp::decode_app_from(db(), &data("platWin32.sab")).unwrap();
    assert_eq!(xml_string(&app, true), expected, "platWin32.sab -> .sax -noChecksum");
}

#[test]
fn sab_to_sax_matches_original() {
    for name in ["test", "platUnix"] {
        let app = sab(name);
        let expected = std::fs::read_to_string(data(&format!("{}.sab.sax", name))).unwrap();
        assert_eq!(xml_string(&app, false), expected, "{}.sab -> .sax", name);
    }
    let expected = std::fs::read_to_string(data("test.sab.nochk.sax")).unwrap();
    assert_eq!(xml_string(&sab("test"), true), expected, "test.sab -> .sax -noChecksum");

    // the file encoder writes the same
    let out = std::env::temp_dir().join(format!("sedona-offline-gate-{}-out.sax", std::process::id()));
    sab("platUnix").encode_app_xml_file(&out, false).unwrap();
    assert_eq!(std::fs::read_to_string(&out).unwrap(), std::fs::read_to_string(data("platUnix.sab.sax")).unwrap());
    let _ = std::fs::remove_file(&out);
}

#[test]
fn ram_and_flash_of_binary_apps() {
    assert_eq!(sab("test").ram_size(), 16868);
    assert_eq!(sab("test").flash_size().unwrap(), 609);
    assert_eq!(sab("platUnix").ram_size(), 16728);
    assert_eq!(sab("platUnix").flash_size().unwrap(), 566);
}

#[test]
fn round_trips() {
    for name in ["test", "platUnix"] {
        // sab -> app -> sab
        let from_sab = sab(name);
        assert!(from_sab.encode_app_binary().unwrap().as_slice() == golden_sab(name).as_slice());

        // sab -> sax -> app -> sab and -> sax
        let xml = xml_string(&from_sab, false);
        let from_xml = OfflineApp::decode_app_xml_stream_from(db(), "rt.sax", xml.as_bytes()).unwrap();
        assert!(from_xml.encode_app_binary().unwrap().as_slice() == golden_sab(name).as_slice());
        assert_eq!(xml_string(&from_xml, false), xml);

        // the apps are equivalent, whichever way they were decoded
        let from_sax = sax(name);
        assert!(from_sab.equivalent(&from_xml));
        assert!(from_sab.equivalent(&from_sax));
        assert!(from_sax.equivalent(&from_sab));

        // a decoded reader gives the same app
        let from_reader = OfflineApp::decode_app_binary_reader_from(db(), golden_sab(name).as_slice()).unwrap();
        assert!(from_reader.equivalent(&from_sab));
    }
}

#[test]
fn structure_and_lookup() {
    let app = sab("test");
    assert_eq!(app.lookup(0), Some(app.root()));
    assert_eq!(app.lookup_path("/"), Some(app.root()));
    assert_eq!(app.name(), "app");
    assert_eq!(app.get_str_named("appName").unwrap(), "demo");
    let users = app.lookup_path("/service/users").unwrap();
    assert_eq!(app.lookup_path("service/users/"), Some(users));
    assert_eq!(app.comp(users).id(), 3);
    assert_eq!(app.lookup(3), Some(users));
    assert_eq!(app.path(users).unwrap(), "/service/users");
    assert_eq!(app.parent(users), app.lookup_path("/service"));
    assert!(app.lookup_path("/service/nope").is_none());
    assert!(app.lookup(-1).is_none());
    assert!(app.lookup(100000).is_none());
    assert_eq!(app.max_id(), 13);
    assert_eq!(sax("test").max_id(), 13);

    // the plat component of test.sax has no id: it gets the first free one
    let from_sax = sax("test");
    let plat = from_sax.lookup_path("/service/plat").unwrap();
    assert_eq!(from_sax.comp(plat).id(), 11);

    // links of a component
    let links = app.get_links();
    assert!(!links.is_empty());
    let l = &links[0];
    let from = app.comp(l.from_comp);
    assert!(from.links().iter().any(|x| x.from_comp_id == from.id() && x.from_slot_id == l.from_slot.id));
}

#[test]
fn add_remove_reorder() {
    let mut app = sab("test");
    let service = app.lookup_path("/service").unwrap();
    let folder = app.schema.type_named("sys::Folder").unwrap().unwrap();
    let before = app.encode_app_binary().unwrap();

    // add, with the original's checks
    let a = app.add(service, OfflineComponent::with_name(folder.clone(), "a").unwrap()).unwrap();
    let e = app.add(service, OfflineComponent::with_name(folder.clone(), "a").unwrap()).unwrap_err();
    assert_eq!(e.to_java_string(), "java.lang.IllegalStateException: Duplicate name: a");
    let e = app.add(service, OfflineComponent::with_name_id(folder.clone(), Some("b"), 3).unwrap()).unwrap_err();
    assert_eq!(e.to_java_string(), "java.lang.IllegalStateException: Duplicate id: 3");
    let comp_type = app.schema.type_named("sys::Service").unwrap().unwrap();
    let e = app.add(service, OfflineComponent::with_name(comp_type, "c").unwrap()).unwrap_err();
    assert_eq!(
        e.to_java_string(),
        "java.lang.IllegalArgumentException: Cannot add component with abstract type to app: sys::Service[-1 c]"
    );
    assert!(app.comp(a).id() < 0);
    app.assign_ids();
    let a_id = app.comp(a).id();
    assert!(a_id > 0);
    assert_eq!(app.lookup(a_id), Some(a));
    let b = app.add(a, OfflineComponent::with_name(folder.clone(), "b").unwrap()).unwrap();
    app.assign_ids();
    assert_eq!(app.path(b).unwrap(), "/service/a/b");

    // a link to the new component goes away with it
    let users = app.lookup_path("/service/users").unwrap();
    let meta = app.comp(users).type_().slot_named("meta").unwrap();
    let bmeta = app.comp(b).type_().slot_named("meta").unwrap();
    let n = app.get_links().len();
    app.add_link(OfflineLink::new(users, meta.clone(), b, bmeta.clone()));
    app.add_link(OfflineLink::new(users, meta, b, bmeta));
    assert_eq!(app.get_links().len(), n + 1, "no duplicate links");
    assert_eq!(app.comp(b).links().len(), 1);

    // reorder
    let ids: Vec<i32> = app.children(service).iter().map(|&k| app.comp(k).id()).collect();
    let mut rev = ids.clone();
    rev.reverse();
    app.reorder(service, &rev).unwrap();
    let now: Vec<i32> = app.children(service).iter().map(|&k| app.comp(k).id()).collect();
    assert_eq!(now, rev);
    let e = app.reorder(service, &ids[1..]).unwrap_err();
    assert_eq!(e.to_java_string(), "java.lang.IllegalArgumentException: childrenIds.length wrong");
    let mut bad = ids.clone();
    bad[0] = 999;
    let e = app.reorder(service, &bad).unwrap_err();
    assert_eq!(e.to_java_string(), "java.lang.IllegalArgumentException: childrenId not found: 999");
    app.reorder(service, &ids).unwrap();

    // remove
    let e = app.remove(app.root()).unwrap_err();
    assert_eq!(e.to_java_string(), "java.lang.IllegalStateException: Can't delete app itself!");
    let removed = app.remove(a).unwrap();
    assert!(!removed.is_mounted());
    assert!(app.lookup(a_id).is_none());
    assert_eq!(app.get_links().len(), n);
    assert!(app.comp(b).links().is_empty());
    let e = app.remove(a).unwrap_err();
    assert!(e.to_java_string().starts_with("java.lang.IllegalStateException: Not in this app: sys::Folder["));
    assert!(app.encode_app_binary().unwrap().as_slice() == before.as_slice());

    // renaming re-indexes the parent's children
    app.rename(users, "people").unwrap();
    assert_eq!(app.lookup_path("/service/people"), Some(users));
    assert!(app.lookup_path("/service/users").is_none());
}

fn xml_err(text: &str) -> OfflineError {
    OfflineApp::decode_app_xml_stream_from(db(), "err.sax", text.as_bytes()).unwrap_err()
}

#[test]
fn error_paths() {
    let test_sax = std::fs::read_to_string(repo_root().join("apps/test.sax")).unwrap();

    // unknown type (sedonac: "err.sax:29: Unknown type in schema: sys::Nope")
    let e = xml_err(&test_sax.replace("type=\"sys::UserService\"", "type=\"sys::Nope\""));
    assert!(e.is_xml());
    assert_eq!(e.message(), "Unknown type in schema: sys::Nope");
    assert_eq!(e.location().unwrap().line, 29);

    // duplicate name
    let e = xml_err(&test_sax.replace("<comp name=\"users\" id=\"3\"", "<comp name=\"plat\" id=\"3\""));
    assert!(e.is_xml());
    assert_eq!(e.message(), "Cannot decode component: java.lang.IllegalStateException: Duplicate name: plat");
    assert_eq!(e.location().unwrap().line, 29);

    // an id near Integer.MAX_VALUE: c.id+32 wraps in Java int arithmetic, the table only
    // doubles and the store is out of bounds (original sedonac:
    // "big.sax:32: Cannot decode component: java.lang.ArrayIndexOutOfBoundsException: ...")
    let e = xml_err(&test_sax.replace("<comp name=\"admin\" id=\"4\"", "<comp name=\"admin\" id=\"2147483647\""));
    assert!(e.is_xml());
    assert_eq!(
        e.message(),
        "Cannot decode component: java.lang.ArrayIndexOutOfBoundsException: Index 2147483647 out of bounds for length 512"
    );
    assert_eq!(e.location().unwrap().line, 32);

    // wrong root
    let e = xml_err("<foo/>");
    assert!(e.is_xml());
    assert_eq!(e.message(), "Root element must be <sedonaApp>");

    // bad magic, version and end marker
    let golden = golden_sab("test");
    let mut bad = golden.clone();
    bad[0] = b'X';
    let e = OfflineApp::decode_app_binary_from(db(), &mut Buf::from_bytes(bad)).unwrap_err();
    assert_eq!(e.to_java_string(), "java.io.IOException: Invalid magic 0x58617070");
    let mut bad = golden.clone();
    bad[7] = 4;
    let e = OfflineApp::decode_app_binary_from(db(), &mut Buf::from_bytes(bad)).unwrap_err();
    assert_eq!(e.to_java_string(), "java.io.IOException: Invalid version 0x4");
    let mut bad = golden.clone();
    *bad.last_mut().unwrap() = b'!';
    let e = OfflineApp::decode_app_binary_from(db(), &mut Buf::from_bytes(bad)).unwrap_err();
    assert_eq!(e.to_java_string(), "java.io.IOException: Invalid app end marker");

    // truncated
    let e = OfflineApp::decode_app_binary_from(db(), &mut Buf::from_bytes(golden[..golden.len() - 1].to_vec())).unwrap_err();
    assert_eq!(e.class(), "java.io.EOFException");

    // missing file
    let e = OfflineApp::decode_app_from(db(), Path::new("/nonexistent/x.sab")).unwrap_err();
    assert_eq!(e.to_java_string(), "java.io.FileNotFoundException: /nonexistent/x.sab (No such file or directory)");
}

fn tmp(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("sedona-offline-gate-{}-{}", std::process::id(), name))
}

/// `/a(1){b(2)}, /c(3)`, link `/a.meta -> /c.meta`.
const BASE_SAX: &str = r#"<?xml version='1.0'?>
<sedonaApp>
<schema><kit name='sys'/></schema>
<app>
  <comp name="a" id="1" type="sys::Folder">
    <comp name="b" id="2" type="sys::Folder"/>
  </comp>
  <comp name="c" id="3" type="sys::Folder"/>
</app>
<links><link from="/a.meta" to="/c.meta"/></links>
</sedonaApp>
"#;

/// The binary of [`BASE_SAX`], and the byte range of each component record by id.
fn base_sab() -> (Vec<u8>, Vec<std::ops::Range<usize>>) {
    let app = OfflineApp::decode_app_xml_stream_from(db(), "base.sax", BASE_SAX.as_bytes()).unwrap();
    let bytes = app.encode_app_binary().unwrap().as_slice().to_vec();
    let mut ranges = Vec::new();
    for id in 0..4 {
        let mut rec = Buf::new();
        app.encode_binary(app.lookup(id).unwrap(), &mut rec).unwrap();
        let rec = rec.as_slice();
        let start = bytes.windows(rec.len()).position(|w| w == rec).unwrap();
        ranges.push(start..start + rec.len());
    }
    (bytes, ranges)
}

/// Offset of the u2 `field` (0 parentId, 1 childrenId, 2 nextSiblingId) of a record whose
/// component has a one letter name.
fn meta_field(range: &std::ops::Range<usize>, field: usize) -> usize {
    range.start + 4 + 2 + 2 * field
}

fn decode_bytes(bytes: Vec<u8>) -> std::result::Result<OfflineApp, OfflineError> {
    OfflineApp::decode_app_binary_from(db(), &mut Buf::from_bytes(bytes))
}

/// The JVM's helpful NullPointerException messages, as the original (whose classes have
/// no LocalVariableTable, so locals are named by slot) prints them.
#[test]
fn helpful_null_pointer_messages() {
    // a value for an action slot
    let e = xml_err(
        r#"<sedonaApp><schema><kit name='sys'/></schema><app>
<comp name="a" type="sys::TestComp"><prop name="incI1" val="1"/></comp>
</app><links/></sedonaApp>"#,
    );
    assert!(e.is_xml());
    assert_eq!(
        e.to_java_string(),
        "sedona.xml.XException: Cannot decode component: java.lang.NullPointerException: \
         Cannot invoke \"Object.getClass()\" because \"<local5>\" is null"
    );
    assert_eq!(e.location().unwrap().line, 2);

    let (base, r) = base_sab();

    // no record for the app (id 0), and a component whose first child is the app
    let mut bytes = base.clone();
    bytes[meta_field(&r[1], 1)..][..2].copy_from_slice(&[0, 0]);
    bytes.drain(r[0].clone());
    let e = decode_bytes(bytes).unwrap_err();
    assert_eq!(
        e.to_java_string(),
        "java.lang.NullPointerException: Cannot read field \"nextSiblingId\" because \"<local5>\" is null"
    );

    // no record for the app: it decodes, but its kids list is never built
    let mut bytes = base.clone();
    bytes.drain(r[0].clone());
    let app = decode_bytes(bytes).unwrap();
    let npe = "java.lang.NullPointerException: Cannot invoke \"java.util.ArrayList.indexOf(Object)\" \
               because \"this.parent.kids\" is null";
    assert_eq!(app.encode_app_binary().unwrap_err().to_java_string(), npe);
    assert_eq!(app.flash_size().unwrap_err().to_java_string(), npe);

    // encodeAppBinary(File) opens the file first: a failed encode leaves it empty
    let out = tmp("npe.sab");
    std::fs::write(&out, b"old").unwrap();
    assert_eq!(app.encode_app_binary_file(&out).unwrap_err().to_java_string(), npe);
    assert_eq!(std::fs::read(&out).unwrap(), b"");
    let _ = std::fs::remove_file(&out);
}

#[test]
fn file_errors() {
    let dir = tmp("dir.sab");
    std::fs::create_dir_all(&dir).unwrap();
    let e = OfflineApp::decode_app_from(db(), &dir).unwrap_err();
    assert_eq!(e.to_java_string(), format!("java.io.FileNotFoundException: {} (Is a directory)", dir.display()));
    let _ = std::fs::remove_dir(&dir);

    let dir = tmp("dir.sax");
    std::fs::create_dir_all(&dir).unwrap();
    let e = OfflineApp::decode_app_from(db(), &dir).unwrap_err();
    assert_eq!(e.to_java_string(), format!("java.io.FileNotFoundException: {} (Is a directory)", dir.display()));
    let _ = std::fs::remove_dir(&dir);

    let e = OfflineApp::decode_app_from(db(), Path::new("/nonexistent/nope.sax")).unwrap_err();
    assert_eq!(e.to_java_string(), "java.io.FileNotFoundException: /nonexistent/nope.sax (No such file or directory)");

    let app = sab("test");
    let e = app.encode_app_xml_file(Path::new("/nonexistent/o.out"), false).unwrap_err();
    assert_eq!(e.to_java_string(), "java.io.FileNotFoundException: /nonexistent/o.out (No such file or directory)");
    let e = app.encode_app_binary_file(Path::new("/nonexistent/o.out")).unwrap_err();
    assert_eq!(e.to_java_string(), "java.io.FileNotFoundException: /nonexistent/o.out (No such file or directory)");

    let out = tmp("ok.sab");
    app.encode_app_binary_file(&out).unwrap();
    assert!(std::fs::read(&out).unwrap() == golden_sab("test"));
    let _ = std::fs::remove_file(&out);
}

/// A chain of components 5000 deep converts (the original does too); nothing recurses on
/// the native stack.
#[test]
fn deep_tree() {
    let mut app = OfflineApp::decode_app_xml_stream_from(db(), "base.sax", BASE_SAX.as_bytes()).unwrap();
    let folder = app.schema.type_named("sys::Folder").unwrap().unwrap();
    let mut parent = app.root();
    let mut chain = Vec::new();
    for i in 0..5000 {
        parent = app.add(parent, OfflineComponent::with_name(folder.clone(), &format!("x{}", i)).unwrap()).unwrap();
        chain.push(parent);
    }
    app.assign_ids();
    let xml = xml_string(&app, false);
    assert!(xml.contains(&format!("{}<comp name=\"x4999\"", " ".repeat(2 + 2 * 4999))));
    let bytes = app.encode_app_binary().unwrap().as_slice().to_vec();
    let back = decode_bytes(bytes.clone()).unwrap();
    assert!(back.encode_app_binary().unwrap().as_slice() == bytes.as_slice());
    assert_eq!(xml_string(&back, false), xml);
    assert!(back.equivalent(&app));
    assert!(app.equivalent(&back));

    // remove the whole chain, bottom-up
    let top = chain[0];
    app.remove(top).unwrap();
    assert!(chain.iter().all(|&c| !app.comp(c).is_mounted()));
    let base = OfflineApp::decode_app_xml_stream_from(db(), "base.sax", BASE_SAX.as_bytes()).unwrap();
    assert!(app.encode_app_binary().unwrap().as_slice() == base.encode_app_binary().unwrap().as_slice());
}

/// A cyclic tree from a corrupt file (`b.nextSiblingId = 1`, so `a`'s kids are `[b, a, c]`)
/// fails where the original's recursion overflows the stack.
#[test]
fn cyclic_tree() {
    let (mut bytes, r) = base_sab();
    bytes[meta_field(&r[2], 2)..][..2].copy_from_slice(&[0, 1]);
    let app = decode_bytes(bytes).unwrap();
    let a = app.lookup(1).unwrap();
    assert_eq!(app.children(a).len(), 3);
    let e = app.encode_app_xml_bytes(false).unwrap_err();
    assert_eq!(e.to_java_string(), "java.lang.StackOverflowError");
    assert!(!app.equivalent(&app));
    let mut app = app;
    assert_eq!(app.remove(a).unwrap_err().to_java_string(), "java.lang.StackOverflowError");
}
