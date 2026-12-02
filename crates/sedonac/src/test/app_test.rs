//! Port of `sedonac.test.AppTest`.

use super::{Test, TestMethod};
use sedona::offline::{CompRef, OfflineApp, OfflineComponent, OfflineLink};
use sedona::xml::XParser;
use sedona::{Buf, Component, KitPart, Schema, Value};

pub fn methods() -> Vec<TestMethod> {
    vec![("testIO", test_io), ("testErrChecking", test_err_checking)]
}

fn ok<T, E: std::fmt::Display>(r: Result<T, E>) -> T {
    r.unwrap_or_else(|e| std::panic::panic_any(e.to_string()))
}

fn some<T>(o: Option<T>) -> T {
    o.unwrap_or_else(|| std::panic::panic_any("java.lang.NullPointerException".to_string()))
}

/// The fields `schema`, `app`, `a`, `b`, `c` set by `buildApp`.
struct Built {
    app: OfflineApp,
    a: CompRef,
    b: CompRef,
    c: CompRef,
}

pub fn test_io(t: &mut Test) {
    // build app
    let Built { app, a, b, c } = build_app();
    t.verify(app.equivalent(&app));

    // verify lookup
    t.verify(app.lookup(0) == Some(app.root()));
    t.verify(app.lookup(app.comp(a).id()) == Some(a));
    t.verify(app.lookup(app.comp(c).id()) == Some(c));
    t.verify(app.lookup_path("/") == Some(app.root()));
    t.verify(app.lookup_path("/a") == Some(a));
    t.verify(app.lookup_path("/a/b") == Some(b));
    t.verify(app.lookup_path("/a/c") == Some(c));
    t.verify(app.lookup_path("/foo").is_none());

    // serialize to XML
    let bytes = ok(app.encode_app_xml_bytes(false));

    // serialize from XML
    let xml = ok(ok(XParser::make("buf", &bytes[..])).parse());
    let app2 = ok(OfflineApp::decode_app_xml(&xml));
    t.verify(app.equivalent(&app2));

    // serialize to binary
    let mut buf = ok(app.encode_app_binary());

    // serialize from binary
    buf.flip();
    let app3 = ok(OfflineApp::decode_app_binary(&mut buf));
    t.verify(app.equivalent(&app3));
}

pub fn test_err_checking(t: &mut Test) {
    let Built { mut app, a, .. } = build_app();
    let a = app.comp_mut(a);

    // wrongType: bufB = Str
    t.verify(a.set_named("bufB", Some(Value::str("foo"))).is_err());

    // wrongType: str = Buf
    t.verify(a.set_named("str", Some(Value::Buf(Buf::new()))).is_err());

    // wrongType: i1 = float
    t.verify(a.set_named("i1", Some(Value::float(2.0))).is_err());

    // bufTooLong
    t.verify(a.set_named("bufB", Some(Value::Buf(Buf::from_bytes(vec![0, 0, 0])))).is_err());

    // strTooLong
    t.verify(a.set_named("str", Some(Value::str("abcde"))).is_err());

    // strNotAscii
    t.verify(a.set_named("str", Some(Value::str("\u{00ab}"))).is_err());
}

fn build_app() -> Built {
    // build app
    let mut parts = vec![some(ok(KitPart::for_local_kit("sys")))];
    let schema = ok(Schema::load(&mut parts));
    let mut app = ok(OfflineApp::new(schema.clone()));
    let mut a = ok(OfflineComponent::with_name(some(ok(schema.type_named("sys::TestComp"))), "a"));
    ok(a.set_int_named("b1", 0xf0));
    ok(a.set_int_named("s1", 32000));
    ok(a.set_int_named("i1", 0xfedcba08_u32 as i32));
    ok(a.set_float_named("f1", 4.08f32));
    let b = ok(OfflineComponent::with_name(some(ok(schema.type_named("sys::TestComp"))), "b"));
    let mut c = ok(OfflineComponent::with_name(some(ok(schema.type_named("sys::SubTestComp"))), "c"));
    ok(c.set_int_named("sb", 7));
    ok(c.set_int_named("si", 1972));
    let root = app.root();
    let a = ok(app.add(root, a));
    let b = ok(app.add(a, b));
    let c = ok(app.add(a, c));
    app.assign_ids();
    let from_slot = some(app.comp(a).slot("b1"));
    let to_slot = some(app.comp(b).slot("b2"));
    app.add_link(OfflineLink::new(a, from_slot, b, to_slot));
    Built { app, a, b, c }
}
