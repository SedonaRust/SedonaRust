//! Port of `sedonac.test.KitDbTest`.

use super::{Test, TestMethod};
use sedona::kit::{KitDb, KitFile};
use sedona::util::Version;
use sedona::Depend;
use std::path::Path;

pub fn methods() -> Vec<TestMethod> {
    vec![("testKitDb", test_kit_db), ("testDependParse", test_depend_parse), ("testDependMatch", test_depend_match)]
}

fn ok<T>(r: Result<T, sedona::util::Exception>) -> T {
    r.unwrap_or_else(|e| std::panic::panic_any(e.to_java_string()))
}

fn dep(s: &str) -> Depend {
    ok(Depend::parse(s))
}

fn ver(s: &str) -> Version {
    ok(Version::parse(s))
}

////////////////////////////////////////////////////////////////
// Depend Parse
////////////////////////////////////////////////////////////////

pub fn test_depend_parse(t: &mut Test) {
    let mut d;

    d = dep("foo 1.2.3");
    t.verify_eq(d.size(), 1);
    verify_depend(t, &d, 0, Some(ver("1.2.3")), false, false, None, -1);

    d = dep("foo 1.2.3+");
    t.verify_eq(d.size(), 1);
    verify_depend(t, &d, 0, Some(ver("1.2.3")), true, false, None, -1);

    d = dep("foo 1.2.3=");
    t.verify_eq(d.size(), 1);
    verify_depend(t, &d, 0, Some(ver("1.2.3")), false, true, None, -1);

    d = dep("foo 1.2.3-1.2.4");
    t.verify_eq(d.size(), 1);
    verify_depend(t, &d, 0, Some(ver("1.2.3")), false, false, Some(ver("1.2.4")), -1);

    d = Depend::make_checksum("foo", 0xffeeddcc_u32 as i32);
    t.verify_eq(d.size(), 1);
    verify_depend(t, &d, 0, None, false, false, None, 0xffeeddcc_u32 as i32);

    d = dep("foo 10.20, 10.30");
    t.verify_eq(d.size(), 2);
    verify_depend(t, &d, 0, Some(ver("10.20")), false, false, None, -1);
    verify_depend(t, &d, 1, Some(ver("10.30")), false, false, None, -1);

    d = dep("foo 10+, 0x12345678, 20-30");
    t.verify_eq(d.size(), 3);
    verify_depend(t, &d, 0, Some(ver("10")), true, false, None, -1);
    verify_depend(t, &d, 1, None, false, false, None, 0x12345678);
    verify_depend(t, &d, 2, Some(ver("20")), false, false, Some(ver("30")), -1);
}

#[allow(clippy::too_many_arguments)]
fn verify_depend(t: &mut Test, d: &Depend, index: usize, v: Option<Version>, plus: bool, exact: bool, end: Option<Version>, checksum: i32) {
    t.verify_eq(d.name(), "foo");
    t.verify_eq(d.version(index), v.as_ref());
    t.verify_eq(d.is_plus(index), plus);
    t.verify_eq(d.is_exact(index), exact);
    t.verify_eq(d.end_version(index), end.as_ref());
    t.verify_eq(d.checksum(index), checksum);

    let s = d.to_string();
    let x = dep(&s);
    t.verify_eq(x.name(), "foo");
    t.verify_eq(x.version(index), v.as_ref());
    t.verify_eq(x.is_plus(index), plus);
    t.verify_eq(x.is_exact(index), exact);
    t.verify_eq(x.end_version(index), end.as_ref());
    t.verify_eq(x.checksum(index), checksum);
}

////////////////////////////////////////////////////////////////
// Depend Match
////////////////////////////////////////////////////////////////

pub fn test_depend_match(t: &mut Test) {
    let mut d;


    // simple
    d = dep("foo 1.2");
    t.verify_eq(d.match_version(&ver("1")), false);
    t.verify_eq(d.match_version(&ver("1.2")), true);
    t.verify_eq(d.match_version(&ver("1.2.0")), true);
    t.verify_eq(d.match_version(&ver("1.2.20")), true);
    t.verify_eq(d.match_version(&ver("1.3")), false);
    t.verify_eq(d.match_version(&ver("2")), false);
    t.verify_eq(d.match_version(&ver("10.3")), false);
    t.verify_eq(d.match_checksum(0xaabbccdd_u32 as i32), false);
    t.verify_eq(d.match_(Some(&ver("1.2")), 0xaabbccdd_u32 as i32), true);
    t.verify_eq(d.match_(Some(&ver("1.3")), 0xaabbccdd_u32 as i32), false);

    // plus
    d = dep("foo 1.2+");
    t.verify_eq(d.match_version(&ver("1")), false);
    t.verify_eq(d.match_version(&ver("1.1")), false);
    t.verify_eq(d.match_version(&ver("1.1.3")), false);
    t.verify_eq(d.match_version(&ver("1.2")), true);
    t.verify_eq(d.match_version(&ver("1.2.0")), true);
    t.verify_eq(d.match_version(&ver("1.2.20.3")), true);
    t.verify_eq(d.match_version(&ver("1.3")), true);
    t.verify_eq(d.match_version(&ver("2")), true);
    t.verify_eq(d.match_version(&ver("10.3")), true);
    t.verify_eq(d.match_checksum(0xaabbccdd_u32 as i32), false);
    t.verify_eq(d.match_(Some(&ver("1.2.3")), 0xaabbccdd_u32 as i32), true);
    t.verify_eq(d.match_(Some(&ver("1.0")), 0xaabbccdd_u32 as i32), false);

    // exact
    d = dep("foo 1.2=");
    t.verify_eq(d.match_version(&ver("1")), false);
    t.verify_eq(d.match_version(&ver("1.2")), true);
    t.verify_eq(d.match_version(&ver("1.2.1")), false);
    t.verify_eq(d.match_(Some(&ver("1.2")), 0xaabbccdd_u32 as i32), true);
    t.verify_eq(d.match_checksum(0xaabbccdd_u32 as i32), false);
    t.verify_eq(d.match_(Some(&ver("1")), 0xaabbccdd_u32 as i32), false);
    d = dep("foo 1.2=,0xaabbccdd");
    t.verify_eq(d.match_(Some(&ver("1.2")), 0xaabbccdd_u32 as i32), true);
    t.verify_eq(d.match_(Some(&ver("1.2")), 0xffbbccdd_u32 as i32), false);
    t.verify_eq(d.match_(Some(&ver("1")), 0xaabbccdd_u32 as i32), false);

    // range
    d = dep("foo 3.2-3.4");
    t.verify_eq(d.match_version(&ver("1.1")), false);
    t.verify_eq(d.match_version(&ver("3.1")), false);
    t.verify_eq(d.match_version(&ver("3.2")), true);
    t.verify_eq(d.match_version(&ver("3.2.10")), true);
    t.verify_eq(d.match_version(&ver("3.3.99")), true);
    t.verify_eq(d.match_version(&ver("3.4")), true);
    t.verify_eq(d.match_version(&ver("3.4.456")), true);
    t.verify_eq(d.match_version(&ver("3.5")), false);
    t.verify_eq(d.match_checksum(0xaabbccdd_u32 as i32), false);
    t.verify_eq(d.match_(Some(&ver("3.2.11")), 0xaabbccdd_u32 as i32), true);
    t.verify_eq(d.match_(Some(&ver("1.0")), 0xaabbccdd_u32 as i32), false);

    // checksum
    d = dep("foo 0xaabbccdd");
    t.verify_eq(d.match_version(&ver("1.1")), false);
    t.verify_eq(d.match_version(&ver("3.1")), false);
    t.verify_eq(d.match_checksum(0xaabbccdd_u32 as i32), true);
    t.verify_eq(d.match_checksum(0xaabbccdf_u32 as i32), false);
    t.verify_eq(d.match_(Some(&ver("1.1")), 0xaabbccdd_u32 as i32), true);
    t.verify_eq(d.match_(Some(&ver("1.1")), 0xaabbccdf_u32 as i32), false);

    // version checksum
    d = dep("foo 1.2, 0xaabbccdd");
    t.verify_eq(d.match_version(&ver("1.1")), false);
    t.verify_eq(d.match_version(&ver("1.2")), true);
    t.verify_eq(d.match_checksum(0xaabbccdd_u32 as i32), true);
    t.verify_eq(d.match_(Some(&ver("1.1")), 0xaabbccdd_u32 as i32), false);
    t.verify_eq(d.match_(Some(&ver("1.2")), 0xaabbccdf_u32 as i32), false);
    t.verify_eq(d.match_(Some(&ver("1.2")), 0xaabbccdd_u32 as i32), true);

    // compound
    d = dep("foo 3.2, 3.4+, 0xaabbccdd");
    t.verify_eq(d.match_version(&ver("1.1")), false);
    t.verify_eq(d.match_version(&ver("3.1")), false);
    t.verify_eq(d.match_version(&ver("3.2")), true);
    t.verify_eq(d.match_version(&ver("3.2.10")), true);
    t.verify_eq(d.match_version(&ver("3.3.99")), false);
    t.verify_eq(d.match_version(&ver("3.4")), true);
    t.verify_eq(d.match_version(&ver("3.4.456")), true);
    t.verify_eq(d.match_version(&ver("3.5")), true);
    t.verify_eq(d.match_checksum(0xaabbccdd_u32 as i32), true);
    t.verify_eq(d.match_checksum(0xaabbccdf_u32 as i32), false);
    t.verify_eq(d.match_(Some(&ver("1.0")), 0xaabbccdf_u32 as i32), false);
    t.verify_eq(d.match_(Some(&ver("1.0")), 0xaabbccdd_u32 as i32), false);
    t.verify_eq(d.match_(Some(&ver("3.2.1")), 0xaabbccdf_u32 as i32), false);
    t.verify_eq(d.match_(Some(&ver("3.2.1")), 0xaabbccdd_u32 as i32), true);
    t.verify_eq(d.match_(Some(&ver("3.4")), 0xaabbccdd_u32 as i32), true);
}

////////////////////////////////////////////////////////////////
// KitDb
////////////////////////////////////////////////////////////////

pub fn test_kit_db(t: &mut Test) {
    let db = KitDb::global();
    let dir = db.to_dir("testKitDb");
    let _ = std::fs::create_dir_all(&dir);
    // try { ... } finally { FileUtil.delete(dir, null); }
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| kit_db_body(t, db, &dir)));
    let _ = sedona::util::file_util::delete(&dir, None);
    if let Err(e) = r {
        std::panic::resume_unwind(e);
    }
}

fn kit_db_body(t: &mut Test, db: &KitDb, dir: &Path) {
    // build some dummy kit files
    make_kit_file(dir, 0x12345678, "1.0.3400");
    make_kit_file(dir, 0x12345678, "1.0.3400.1");
    make_kit_file(dir, 0x12345678, "1.0.3401");
    make_kit_file(dir, 0x12345678, "1.0.3402");
    make_kit_file(dir, 0xaaaaaaaa_u32 as i32, "1.0.3403");
    make_kit_file(dir, 0xaaaaaaaa_u32 as i32, "1.1.3500");
    make_kit_file(dir, 0xbbbbbbbb_u32 as i32, "1.1.3501");
    make_kit_file(dir, 0xcccccccc_u32 as i32, "1.2.3600");

    // list
    let kits = ok(db.list("testKitDb"));
    t.verify_eq(kits.len(), 8);
    verify_kit_file(t, Some(&kits[0]), 0x12345678, "1.0.3400.1");
    verify_kit_file(t, Some(&kits[1]), 0x12345678, "1.0.3400");
    verify_kit_file(t, Some(&kits[2]), 0x12345678, "1.0.3401");
    verify_kit_file(t, Some(&kits[3]), 0x12345678, "1.0.3402");
    verify_kit_file(t, Some(&kits[4]), 0xaaaaaaaa_u32 as i32, "1.0.3403");
    verify_kit_file(t, Some(&kits[5]), 0xaaaaaaaa_u32 as i32, "1.1.3500");
    verify_kit_file(t, Some(&kits[6]), 0xbbbbbbbb_u32 as i32, "1.1.3501");
    verify_kit_file(t, Some(&kits[7]), 0xcccccccc_u32 as i32, "1.2.3600");

    // matchAll: 1.0
    let kits = ok(db.match_all(&dep("testKitDb 1.0")));
    t.verify_eq(kits.len(), 5);
    verify_kit_file(t, Some(&kits[0]), 0x012345678, "1.0.3400.1");
    verify_kit_file(t, Some(&kits[1]), 0x012345678, "1.0.3400");
    verify_kit_file(t, Some(&kits[2]), 0x012345678, "1.0.3401");
    verify_kit_file(t, Some(&kits[3]), 0x012345678, "1.0.3402");
    verify_kit_file(t, Some(&kits[4]), 0x0aaaaaaaa_u32 as i32, "1.0.3403");

    // matchAll: 1.1+
    let kits = ok(db.match_all(&dep("testKitDb 1.1+")));
    t.verify_eq(kits.len(), 3);
    verify_kit_file(t, Some(&kits[0]), 0xaaaaaaaa_u32 as i32, "1.1.3500");
    verify_kit_file(t, Some(&kits[1]), 0xbbbbbbbb_u32 as i32, "1.1.3501");
    verify_kit_file(t, Some(&kits[2]), 0xcccccccc_u32 as i32, "1.2.3600");

    // matchAll: 0xaaaaaaaa
    let kits = ok(db.match_all(&dep("testKitDb 0xaaaaaaaa")));
    t.verify_eq(kits.len(), 2);
    verify_kit_file(t, Some(&kits[0]), 0xaaaaaaaa_u32 as i32, "1.0.3403");
    verify_kit_file(t, Some(&kits[1]), 0xaaaaaaaa_u32 as i32, "1.1.3500");

    // matchBest
    let kit = ok(db.match_best_named("testKitDb"));
    verify_kit_file(t, kit.as_ref(), 0xcccccccc_u32 as i32, "1.2.3600");

    // matchBest: 1.0
    let kit = ok(db.match_best(&dep("testKitDb 1.0")));
    verify_kit_file(t, kit.as_ref(), 0x0aaaaaaaa_u32 as i32, "1.0.3403");

    // matchBest: 1.1
    let kit = ok(db.match_best(&dep("testKitDb 1.1+")));
    verify_kit_file(t, kit.as_ref(), 0xcccccccc_u32 as i32, "1.2.3600");

    // matchBest: 0x12345678
    let kit = ok(db.match_best(&dep("testKitDb 0x12345678")));
    verify_kit_file(t, kit.as_ref(), 0x12345678, "1.0.3402");

    // matchBest: 1.3
    let kit = ok(db.match_best(&dep("testKitDb 1.3")));
    t.verify(kit.is_none());

    // matchBest: 1.0.3400=
    let kit = ok(db.match_best(&dep("testKitDb 1.0.3400=")));
    verify_kit_file(t, kit.as_ref(), 0x12345678, "1.0.3400");

    // matchBest: 1.0.3400.1=
    let kit = ok(db.match_best(&dep("testKitDb 1.0.3400.1=")));
    verify_kit_file(t, kit.as_ref(), 0x12345678, "1.0.3400.1");

    // matchBest: 1.0=
    let kit = ok(db.match_best(&dep("testKitDb 1.0=")));
    t.verify(kit.is_none());
}

fn verify_kit_file(t: &mut Test, kit_file: Option<&KitFile>, checksum: i32, version: &str) {
    let Some(kit_file) = kit_file else { std::panic::panic_any("java.lang.NullPointerException".to_string()) };
    t.verify_eq(kit_file.name.as_str(), "testKitDb");
    t.verify_eq(kit_file.checksum, checksum);
    t.verify_eq(kit_file.version.to_string(), version.to_string());
    t.verify_eq(kit_file.exists(), true);
}

fn make_kit_file(dir: &Path, checksum: i32, version: &str) {
    let dir_name = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let f = dir.join(format!("{}-{}-{}.kit", dir_name, sedona::util::java::int_to_hex_string(checksum), version));
    if let Err(e) = std::fs::write(&f, "dummy test file") {
        super::fail_msg(&format!("   Failed to open file {} after 10 attempts ({})", f.display(), e));
    }
}
