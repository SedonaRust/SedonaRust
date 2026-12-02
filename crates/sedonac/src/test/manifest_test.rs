//! Port of `sedonac.test.ManifestTest`.

use super::{Test, TestMethod};
use sedona::constants::BOOL_ID;
use sedona::kit_part::KitPart;
use sedona::schema::{Schema, Type};

pub fn methods() -> Vec<TestMethod> {
    vec![("test", test)]
}

fn ok<T, E: std::fmt::Display>(r: Result<T, E>) -> T {
    r.unwrap_or_else(|e| std::panic::panic_any(e.to_string()))
}

fn some<T>(o: Option<T>) -> T {
    o.unwrap_or_else(|| std::panic::panic_any("java.lang.NullPointerException".to_string()))
}

pub fn test(t: &mut Test) {
    let mut parts = vec![some(ok(KitPart::for_local_kit("sys")))];
    let schema = ok(Schema::load(&mut parts));

    let atc = some(ok(schema.type_named("sys::AbstractTestComp")));
    t.verify_eq(atc.qname.as_str(), "sys::AbstractTestComp");
    t.verify_eq(atc.manifest().flags, Type::ABSTRACT | Type::PUBLIC);

    let tc = some(ok(schema.type_named("sys::TestComp")));
    t.verify_eq(tc.qname.as_str(), "sys::TestComp");
    t.verify_eq(tc.facets.size(), 2);
    t.verify_eq(ok(tc.facets.getb("testonly")), true);
    t.verify_eq(ok(tc.facets.gets("testStr")), Some("roger\nroger"));
    t.verify_eq(tc.manifest().flags, Type::PUBLIC);

    let z1 = some(tc.slot_named("z1"));
    t.verify_eq(z1.qname.as_str(), "sys::TestComp.z1");
    t.verify_eq(z1.type_().id, BOOL_ID);
    t.verify_eq(z1.facets.size(), 6);
    t.verify_eq(ok(z1.facets.getb("config")), true);
    t.verify_eq(ok(z1.facets.getb("bTrue")), true);
    t.verify_eq(ok(z1.facets.getb("bFalse")), false);
    t.verify_eq(ok(z1.facets.geti("i")), 35);
    t.verify_eq_f32(ok(z1.facets.getf("f")), 3.8f32);
    t.verify_eq(ok(z1.facets.gets("s")), Some("hello"));

    t.verify_eq(ok(some(tc.slot_named("bufA")).facets.geti("max")), 4);
    t.verify_eq(ok(some(tc.slot_named("bufB")).facets.geti("max")), 2);
    t.verify_eq(ok(some(tc.slot_named("str")).facets.getb("asStr")), true);
    t.verify_eq(ok(some(tc.slot_named("str")).facets.geti("max")), 5);
}
