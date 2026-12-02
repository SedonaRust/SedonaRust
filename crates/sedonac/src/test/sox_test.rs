//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   19 Jun 07  Brian Frank  Creation
//

//! Port of `sedonac.test.SoxTest`.

use super::abstract_sox_test::{
    self as base, catch_exception, new_comp, ok, pause, sleep, some, threw, trace, type_named, AbstractSoxTest, OComp, SoxEnv, CONFIG, LINKS, RUNTIME, TREE,
};
use super::dasp_test::{hooks_of, TestHooks};
use super::{fail_msg, Test, TestMethod};
use sedona::offline::{CompRef, OfflineApp, OfflineLink};
use sedona::util::{text_util, user_util};
use sedona::{Bool, Buf, Component, KitPart, Link, Schema, Value};
use sedona_sox::dasp::{dasp_const, DaspOptions};
use sedona_sox::java::{inet, JavaProperties};
use sedona_sox::sox::{sox_file, SharedBuf, SoxClient, SoxComponent, SoxComponentListener, SoxFile};
use std::path::Path;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, Mutex};

pub fn methods() -> Vec<TestMethod> {
    vec![("test", test)]
}

pub fn test(t: &mut Test) {
    let mut x = SoxTest::default();
    base::test(&mut x, t);
}

/// The components of the app `buildApp` made:
///
/// ```text
/// app
///   service
///     plat:      PlatformService
///     sox:       SoxService
///       soxtest: SoxTest
///     web:       WebService
///     users:     UserService
///       admin:   User
///   a:           TestComp
///     aa:        TestComp
///       aa1:     TestComp
///       aa2:     TestComp
///     ab:        SubTestComp
///   b:           TestComp
///     r:         TestComp
///     s:         TestComp
///     t:         TestComp
///   baz:         BazAction
///
/// a.b1   -> aa.b2
/// aa.i1  -> b.i2
/// aa1.i1 -> aa2.i2
/// aa2.b1 -> b.b2
/// r.i1   -> s.i2
/// s.f1   -> t.f2
/// ```
#[derive(Clone)]
struct Comps {
    plat: OComp,
    sox: OComp,
    web: OComp,
    sox_test: OComp,
    users: OComp,
    a: OComp,
    aa: OComp,
    aa1: OComp,
    aa2: OComp,
    ab: OComp,
    b: OComp,
    r: OComp,
    s: OComp,
    t: OComp,
    baz: OComp,
}

#[derive(Default)]
struct SoxTest {
    env: SoxEnv,
    app: Option<OfflineApp>,
    c: Option<Comps>,
    sox_test_id: i32,
    x_id: i32,
}

/// `static int binDropCount`
static BIN_DROP_COUNT: AtomicI32 = AtomicI32::new(0);

const GETFILE: i32 = 0;
const PUTFILE: i32 = 1;

impl AbstractSoxTest for SoxTest {
    fn sox(&mut self) -> &mut SoxEnv {
        &mut self.env
    }

    fn do_test(&mut self, t: &mut Test) {
        self.verify_connect(t);
        self.verify_server(t, "verifyTrue", None);
        self.verify_schema(t);
        self.verify_version(t);
        self.verify_load(t);
        self.verify_write(t);
        self.verify_invoke(t);
        self.verify_update(t);
        self.verify_subscribe(t);
        self.verify_add(t);
        self.verify_rename(t);
        self.verify_reorder(t);
        self.verify_delete(t);
        self.verify_links(t);
        self.verify_query(t);
        self.verify_file_transfer_all(t);
        self.verify_binary_transfer(t);
        self.verify_file_rename(t);
        self.verify_close(t);
    }

    //////////////////////////////////////////////////////////////////////////
    // Server App
    //////////////////////////////////////////////////////////////////////////

    fn build_app(&mut self, t: &mut Test) -> OfflineApp {
        let mut parts = Vec::new();
        for k in ["sys", "sox", "inet", "web"] {
            parts.push(some(ok(KitPart::for_local_kit(k))));
        }
        let schema = ok(Schema::load(&mut parts));
        self.env.schema = Some(schema.clone());
        // start web service on non-root port
        let mut web = new_comp(&schema, "web::WebService", "web");
        ok(web.set_int_named("port", 8080));

        let mut app = ok(OfflineApp::new(schema.clone()));
        let root = app.root();
        let service = ok(app.add(root, new_comp(&schema, "sys::Component", "service")));
        let plat = ok(app.add(service, new_comp(&schema, "sys::PlatformService", "plat")));
        let sox = ok(app.add(service, new_comp(&schema, "sox::SoxService", "sox")));
        let web = ok(app.add(service, web));
        let sox_test = ok(app.add(sox, new_comp(&schema, "sox::SoxTest", "soxtest")));
        let users = ok(app.add(service, new_comp(&schema, "sys::UserService", "users")));
        let admin = ok(app.add(users, new_comp(&schema, "sys::User", "admin")));

        {
            let admin = app.comp_mut(admin);
            ok(admin.set_buf_named("cred", Buf::from_bytes(user_util::credentials("admin", "pw").to_vec())));
            ok(admin.set_int_named("perm", 0xffffffff_u32 as i32));
            ok(admin.set_int_named("prov", 0xff));
        }

        let mut a = new_comp(&schema, "sys::TestComp", "a");
        ok(a.set_int_named("b1", 0xf0));
        ok(a.set_int_named("b2", 0x32));
        ok(a.set_int_named("s1", 32000));
        ok(a.set_int_named("i1", 0xfedcba08_u32 as i32));
        ok(a.set_float_named("f1", 4.08f32));
        let aa = new_comp(&schema, "sys::TestComp", "aa");
        let mut ab = new_comp(&schema, "sys::SubTestComp", "ab");
        ok(ab.set_int_named("sb", 7));
        ok(ab.set_int_named("si", 1972));
        let aa1 = new_comp(&schema, "sys::TestComp", "aa1");
        let aa2 = new_comp(&schema, "sys::TestComp", "aa2");
        let b = new_comp(&schema, "sys::TestComp", "b");
        let r = new_comp(&schema, "sys::TestComp", "r");
        let s = new_comp(&schema, "sys::TestComp", "s");
        let tt = new_comp(&schema, "sys::TestComp", "t");
        let baz = new_comp(&schema, "sys::BazAction", "baz");
        let tc = a.type_().clone();
        let a = ok(app.add(root, a));
        let aa = ok(app.add(a, aa));
        let aa1 = ok(app.add(aa, aa1));
        let aa2 = ok(app.add(aa, aa2));
        let ab = ok(app.add(a, ab));
        let b = ok(app.add(root, b));
        let r = ok(app.add(b, r));
        let s = ok(app.add(b, s));
        let tt = ok(app.add(b, tt));
        let baz = ok(app.add(root, baz));
        app.assign_ids();

        // a.b1   -> aa.b2
        // aa.i1  -> b.i2
        // aa1.i1 -> aa2.i2
        // aa2.b1 -> b.b2
        // r.i1   -> s.i2
        // s.f1   -> t.f2
        let sl = |n: &str| some(tc.slot_named(n));
        app.add_link(OfflineLink::new(a, sl("b1"), aa, sl("b2")));
        app.add_link(OfflineLink::new(aa, sl("i1"), b, sl("i2")));
        app.add_link(OfflineLink::new(aa1, sl("i1"), aa2, sl("i2")));
        app.add_link(OfflineLink::new(aa2, sl("b1"), b, sl("b2")));
        app.add_link(OfflineLink::new(r, sl("i1"), s, sl("i2")));
        app.add_link(OfflineLink::new(s, sl("f1"), tt, sl("f2")));
        // app.dump();

        let o = |c: CompRef| OComp::of(&app, c);
        let comps = Comps {
            plat: o(plat),
            sox: o(sox),
            web: o(web),
            sox_test: o(sox_test),
            users: o(users),
            a: o(a),
            aa: o(aa),
            aa1: o(aa1),
            aa2: o(aa2),
            ab: o(ab),
            b: o(b),
            r: o(r),
            s: o(s),
            t: o(tt),
            baz: o(baz),
        };
        self.sox_test_id = comps.sox_test.id;
        t.verify(app.lookup(self.sox_test_id) == Some(sox_test));
        t.verify(app.equivalent(&app));
        self.c = Some(comps);
        self.app = Some(app.clone());
        app
    }
}

////////////////////////////////////////////////////////////////
// Component accessors (`ca.getInt("b1")` ...)
////////////////////////////////////////////////////////////////

fn gnull(c: &SoxComponent, name: &str) -> bool {
    some(ok(c.lock().get_named(name)).map(|v| v.is_null()))
}

fn gbool(c: &SoxComponent, name: &str) -> bool {
    ok(c.lock().get_bool_named(name))
}

fn gint(c: &SoxComponent, name: &str) -> i32 {
    ok(c.lock().get_int_named(name))
}

fn glong(c: &SoxComponent, name: &str) -> i64 {
    ok(c.lock().get_long_named(name))
}

fn gfloat(c: &SoxComponent, name: &str) -> f32 {
    ok(c.lock().get_float_named(name))
}

fn gdouble(c: &SoxComponent, name: &str) -> f64 {
    ok(c.lock().get_double_named(name))
}

fn gbuf(c: &SoxComponent, name: &str) -> Buf {
    some(ok(c.lock().get_buf_named(name)).cloned())
}

fn gstr(c: &SoxComponent, name: &str) -> String {
    ok(c.lock().get_str_named(name)).to_string()
}

fn buf(bytes: &[u8]) -> Buf {
    Buf::from_bytes(bytes.to_vec())
}

/// `Component.path()`
fn path(c: &Arc<SoxComponent>) -> String {
    let mut names = Vec::new();
    let mut p = Some(c.clone());
    while let Some(x) = p {
        names.push(Component::name(&*x.lock()));
        p = ok(x.parent());
    }
    sedona::component::path(&names)
}

fn same(a: &Arc<SoxComponent>, b: &Arc<SoxComponent>) -> bool {
    Arc::ptr_eq(a, b)
}

/// `catch (SoxException e) { ex = e; }`: whether the call threw a `SoxException` (any
/// other exception propagates).
fn threw_sox<T>(r: sedona_sox::Result<T>) -> bool {
    match r {
        Ok(_) => false,
        Err(e) if e.class_name() == "sedona.sox.SoxException" => true,
        Err(e) => std::panic::panic_any(e.to_java_string()),
    }
}

impl SoxTest {
    fn client(&self) -> SoxClient {
        self.env.client().clone()
    }

    fn comps(&self) -> Comps {
        some(self.c.clone())
    }

    //////////////////////////////////////////////////////////////////////////
    // Connect
    //////////////////////////////////////////////////////////////////////////

    fn verify_connect(&mut self, t: &mut Test) {
        let addr = inet::get_loopback_address();
        let sock = self.env.sock();

        let mut options = DaspOptions::new();
        options.set_test(Arc::new(TestHooks::new()));

        // connect bad username
        trace("Connect with bad username...");
        let client = SoxClient::new(sock.clone(), addr, 1876, "baduser", "");
        self.env.client = Some(client.clone());
        let error_code = dasp_error_code(client.connect_with(Some(&options)));
        t.verify_eq(error_code, dasp_const::NOT_AUTHENTICATED);

        // connect bad password
        trace("Connect with bad password...");
        let client = SoxClient::new(sock.clone(), addr, 1876, "admin", "");
        self.env.client = Some(client.clone());
        let error_code = dasp_error_code(client.connect_with(Some(&options)));
        t.verify_eq(error_code, dasp_const::NOT_AUTHENTICATED);

        // connect
        trace("Connect with good username and password...");
        let client = SoxClient::new(sock, addr, 1876, "admin", "pw");
        self.env.client = Some(client.clone());
        ok(client.connect_with(Some(&options)));
        t.verify(!client.is_closed());
        t.verify(client.session().is_some());
    }

    //////////////////////////////////////////////////////////////////////////
    // Schema
    //////////////////////////////////////////////////////////////////////////

    fn verify_schema(&mut self, t: &mut Test) {
        let a = self.env.schema().clone();
        let b = ok(self.client().read_schema());
        t.verify(a.equivalent(&b));
    }

    //////////////////////////////////////////////////////////////////////////
    // Version
    //////////////////////////////////////////////////////////////////////////

    fn verify_version(&mut self, t: &mut Test) {
        let v = ok(self.client().read_version());
        let kits = self.env.schema().kits();
        t.verify_eq(v.kits.len(), kits.len());
        for (i, kv) in v.kits.iter().enumerate() {
            let kit = some(kits.get(i));
            t.verify_eq(kv.name.as_str(), kit.name.as_str());
            t.verify_eq(kv.checksum, kit.checksum);
            t.verify_eq(Some(&kv.version), kit.manifest.version.as_ref());
        }
        t.verify(true); // verify(v.props != null)
    }

    //////////////////////////////////////////////////////////////////////////
    // Load (lazy)
    //////////////////////////////////////////////////////////////////////////

    fn verify_load(&mut self, t: &mut Test) {
        let c = self.comps();
        let client = self.client();
        let app = some(self.app.as_ref());
        let app_kids: Vec<i32> = app.children(app.root()).into_iter().map(|k| app.comp(k).id()).collect();

        let capp = some(ok(client.load_app()));
        t.verify_eq(capp.id(), 0);
        t.verify_eq(capp.name(), Some("app".to_string()));
        t.verify_eq(path(&capp), "/".to_string());
        t.verify_eq(capp.parent_id(), sedona::component::NULL_ID);
        t.verify(capp.type_().same(&type_named(self.env.schema(), "sys::App")));
        t.verify_eq(capp.children_ids().len(), 4);
        t.verify_eq(capp.children_ids()[0], some(app_kids.first().copied()));
        t.verify_eq(capp.children_ids()[1], some(app_kids.get(1).copied()));
        t.verify_eq(capp.children_ids()[2], some(app_kids.get(2).copied()));
        t.verify_eq(capp.children_ids()[3], some(app_kids.get(3).copied()));

        // verify read skipping parents
        let csox_test = some(ok(client.load(self.sox_test_id)));
        t.verify_eq(path(&csox_test), "/service/sox/soxtest".to_string());
        t.verify_eq(csox_test.id(), self.sox_test_id);
        t.verify_eq(csox_test.name(), Some("soxtest".to_string()));
        t.verify_eq(csox_test.parent_id(), c.sox.id);
        t.verify_eq(ok(csox_test.children()).len(), 0);

        // lookup children
        let kids = ok(capp.children());
        let cservice = some(ok(capp.child("service")));
        let ca = some(ok(capp.child("a")));
        let cb = some(ok(capp.child("b")));
        let cbaz = some(ok(capp.child("baz")));
        t.verify_eq(kids.len(), 4);
        t.verify(same(&kids[0], &cservice));
        t.verify(same(&kids[1], &ca));
        t.verify(same(&kids[2], &cb));
        t.verify(same(&kids[3], &cbaz));

        // verify a
        t.verify_eq(ca.id(), c.a.id);
        t.verify_eq(ca.name(), Some("a".to_string()));
        t.verify_eq(path(&ca), "/a".to_string());
        t.verify_eq(ca.parent_id(), 0);
        t.verify(ok(ca.parent()).is_some_and(|p| same(&p, &capp)));
        t.verify_eq(ca.children_ids().len(), 2);
    }

    //////////////////////////////////////////////////////////////////////////
    // Write
    //////////////////////////////////////////////////////////////////////////

    fn verify_write(&mut self, t: &mut Test) {
        let c = self.comps();
        let aa = &c.aa;
        let e = &self.env;
        let client = self.client();
        let w = |name: &str, v: Value| client.write_id(aa.id, &aa.slot(name), &v);

        // verify original values
        t.verify_eq(ok(e.read_bool(aa, "z2")), true);
        t.verify_eq(ok(e.read_byte(aa, "b1")), 0);
        t.verify_eq(ok(e.read_short(aa, "s2")), 0xbeef);
        t.verify_eq(ok(e.read_int(aa, "i2")), -123456789);
        t.verify_eq(ok(e.read_long(aa, "j2")), -3000000000i64);
        t.verify_eq_f32(ok(e.read_float(aa, "f2")), 2.04f32);
        t.verify_eq_f64(ok(e.read_double(aa, "d2")), 256.0);

        // write
        ok(w("z2", Value::bool(false)));
        ok(w("b1", ok(Value::byte(0xe3))));
        ok(w("s2", ok(Value::short(1234))));
        ok(w("i2", Value::int(69)));
        ok(w("j2", Value::long(0xaabbccddeeff)));
        ok(w("f2", Value::float(-908f32)));
        ok(w("d2", Value::double(204.0)));
        ok(w("bufB", Value::Buf(buf(&[0x19, 0x72]))));
        ok(w("str", Value::str("G\n!>")));

        // verify new written values
        t.verify_eq(ok(e.read_bool(aa, "z2")), false);
        t.verify_eq(ok(e.read_byte(aa, "b1")), 0xe3);
        t.verify_eq(ok(e.read_short(aa, "s2")), 1234);
        t.verify_eq(ok(e.read_int(aa, "i2")), 69);
        t.verify_eq(ok(e.read_long(aa, "j2")), 0xaabbccddeeff);
        t.verify_eq_f32(ok(e.read_float(aa, "f2")), -908f32);
        t.verify_eq_f64(ok(e.read_double(aa, "d2")), 204f64);
        t.verify_eq(ok(e.read_buf(aa, "bufB")), buf(&[0x19, 0x72]));
        t.verify_eq(ok(e.read_str(aa, "str")), "G\n!>".to_string());

        // nulls
        ok(w("z2", Value::NULL_BOOL));
        ok(w("f2", Value::float(f32::NAN)));
        t.verify(matches!(ok(e.read(aa, "z2")), Value::Bool(Bool::Null)));
        t.verify_eq(ok(e.read(aa, "z2")).is_null(), true);
        t.verify(matches!(ok(e.read(aa, "f2")), Value::Float(f) if f.is_nan()));
        t.verify_eq(ok(e.read(aa, "f2")).is_null(), true);

        // test buffer overrun
        sedona::component::set_test_mode(true);
        ok(w("bufA", Value::Buf(buf(&[0xa, 0xb, 0xc, 0xd, 0xe]))));
        ok(w("bufB", Value::Buf(buf(&[0xa, 0xb, 0xc, 0xd, 0xe]))));
        ok(w("str", Value::str("01234")));
        t.verify_eq(ok(e.read_buf(aa, "bufA")), buf(&[0xa, 0xb, 0xc, 0xd]));
        t.verify_eq(ok(e.read_buf(aa, "bufB")), buf(&[0xa, 0xb]));
        t.verify_eq(ok(e.read_str(aa, "str")), "0123".to_string());
        sedona::component::set_test_mode(false);

        // test buffer overrun with error checking
        t.verify(threw(|| w("bufA", Value::Buf(buf(&[0xa, 0xb, 0xc, 0xd, 0xe])))));
        t.verify(threw(|| w("str", Value::str("01234"))));
        t.verify(threw(|| w("str", Value::str("\u{0080}"))));

        // test write to component with virtual actions
        let baz = &c.baz;
        let r = catch_exception(|| client.write_id(baz.id, &baz.slot("bazFloat"), &Value::float(2.0f32)));
        if let Err(ex) = &r {
            ex.print_stack_trace();
        }
        t.verify(r.is_ok());
    }

    //////////////////////////////////////////////////////////////////////////
    // Invoke
    //////////////////////////////////////////////////////////////////////////

    fn verify_invoke(&mut self, t: &mut Test) {
        let c = self.comps();
        let aa = &c.aa;
        let e = &self.env;
        let client = self.client();
        let w = |name: &str, v: Value| client.write_id(aa.id, &aa.slot(name), &v);
        let inv = |name: &str, v: Option<Value>| client.invoke_id(aa.id, &aa.slot(name), v.as_ref());

        // reset to clean slate
        ok(w("i1", Value::int(9)));
        ok(w("z1", Value::FALSE));
        ok(w("d1", Value::double(77.0)));
        ok(w("bufA", Value::Buf(buf(&[]))));
        ok(w("str", Value::str("")));

        // verify clean slate
        t.verify_eq(ok(e.read_int(aa, "i1")), 9);
        t.verify_eq(ok(e.read_bool(aa, "z1")), false);
        t.verify_eq_f64(ok(e.read_double(aa, "d1")), 77.0);
        t.verify_eq(ok(e.read_buf(aa, "bufA")), buf(&[]));
        t.verify_eq(ok(e.read_str(aa, "str")), String::new());

        // invokes
        ok(inv("incI1", None));
        ok(inv("setZ1", Some(Value::TRUE)));
        ok(inv("addD1", Some(Value::double(303.0))));
        ok(inv("actionBuf", Some(Value::Buf(buf(&[0x1a, 0x2b, 0x3c, 0x4d])))));
        ok(inv("actionStr", Some(Value::str("#$%^"))));

        // verify invoke results
        t.verify_eq(ok(e.read_int(aa, "i1")), 10);
        t.verify_eq(ok(e.read_bool(aa, "z1")), true);
        t.verify_eq_f64(ok(e.read_double(aa, "d1")), 380.0);
        t.verify_eq(ok(e.read_buf(aa, "bufA")), buf(&[0x1a, 0x2b, 0x3c, 0x4d]));
        t.verify_eq(ok(e.read_str(aa, "str")), "#$%^".to_string());

        // buffer overruns
        ok(inv("actionBuf", Some(Value::Buf(buf(&[0xca, 0xfe, 0xba, 0xbe, 0xff])))));
        t.verify_eq(ok(e.read_buf(aa, "bufA")), buf(&[0xca, 0xfe, 0xba, 0xbe]));
    }

    //////////////////////////////////////////////////////////////////////////
    // Update
    //////////////////////////////////////////////////////////////////////////

    fn verify_update(&mut self, t: &mut Test) {
        let c = self.comps();
        let client = self.client();

        // load a and verify current tree and hollow props/links
        let ca = some(ok(client.load(c.a.id)));
        let listener = Listener::new(&ca);
        t.verify_eq(ca.name(), Some("a".to_string()));
        let kids = ok(ca.children());
        t.verify_eq(kids.len(), 2);
        t.verify_eq(kids[0].id(), c.aa.id);
        t.verify_eq(ok(ca.children())[1].id(), c.ab.id);
        t.verify_eq(gnull(&ca, "z1"), true);
        t.verify_eq(gbool(&ca, "z2"), true);
        t.verify_eq(gint(&ca, "b1"), 0);
        t.verify_eq(gint(&ca, "b2"), 0xab);
        t.verify_eq(gint(&ca, "s1"), 0);
        t.verify_eq(gint(&ca, "s2"), 0xbeef);
        t.verify_eq(gint(&ca, "i1"), 0);
        t.verify_eq(gint(&ca, "i2"), -123456789);
        t.verify_eq(glong(&ca, "j1"), 0);
        t.verify_eq(glong(&ca, "j2"), -3000000000i64);
        t.verify_eq(gnull(&ca, "f1"), true);
        t.verify_eq_f32(gfloat(&ca, "f1"), f32::NAN);
        t.verify_eq_f32(gfloat(&ca, "f2"), 2.04f32);
        t.verify_eq_f64(gdouble(&ca, "d1"), 0.0);
        t.verify_eq_f64(gdouble(&ca, "d2"), 256f64);
        t.verify_eq(gbuf(&ca, "bufA").size, 0);
        t.verify_eq(gbuf(&ca, "bufB").size, 0);
        t.verify_eq(ca.links().len(), 0);

        // update everything
        ok(client.update(&ca, CONFIG | RUNTIME | LINKS));
        t.verify_eq(gbool(&ca, "z2"), true);
        t.verify_eq(gint(&ca, "b1"), 0xf0);
        t.verify_eq(gint(&ca, "b2"), 0xab);
        t.verify_eq(gint(&ca, "s1"), 32000);
        t.verify_eq(gint(&ca, "s2"), 0xbeef);
        t.verify_eq(gint(&ca, "i1"), 0xfedcba08_u32 as i32);
        t.verify_eq(gint(&ca, "i2"), -123456789);
        t.verify_eq(glong(&ca, "j1"), 0);
        t.verify_eq(glong(&ca, "j2"), -3000000000i64);
        t.verify_eq_f32(gfloat(&ca, "f1"), 4.08f32);
        t.verify_eq_f32(gfloat(&ca, "f2"), 2.04f32);
        t.verify_eq_f64(gdouble(&ca, "d1"), 0.0);
        t.verify_eq_f64(gdouble(&ca, "d2"), 256.0);
        t.verify_eq(gbuf(&ca, "bufA"), Buf::new());
        t.verify_eq(gbuf(&ca, "bufB"), Buf::new());
        t.verify_eq(ca.links().len(), 1);
        verify_link(t, &ca.links()[0], &c.a, "b1", &c.aa, "b2");
        listener.verify(t, CONFIG | RUNTIME | LINKS);

        // make a change to all the properties and verify
        ok(self.env.invoke(&c.sox_test, "changeProps", Some(&Value::int(c.a.id))));
        ok(client.update(&ca, CONFIG | RUNTIME | LINKS));
        t.verify_eq(gbool(&ca, "z2"), false);
        t.verify_eq(gint(&ca, "b1"), 0xf1);
        t.verify_eq(gint(&ca, "b2"), 0xac);
        t.verify_eq(gint(&ca, "s1"), 32001);
        t.verify_eq(gint(&ca, "s2"), 0xbef0);
        t.verify_eq(gint(&ca, "i1"), 0xfedcba09_u32 as i32);
        t.verify_eq(gint(&ca, "i2"), -123456788);
        t.verify_eq(glong(&ca, "j1"), 1);
        t.verify_eq(glong(&ca, "j2"), -2999999999i64);
        t.verify_eq_f32(gfloat(&ca, "f1"), 5.08f32);
        t.verify_eq_f32(gfloat(&ca, "f2"), 3.04f32);
        t.verify_eq_f64(gdouble(&ca, "d1"), 1.0);
        t.verify_eq_f64(gdouble(&ca, "d2"), 257.0);
        t.verify_eq(gbuf(&ca, "bufA"), buf(&[1]));
        t.verify_eq(gbuf(&ca, "bufB"), buf(&[1]));
        t.verify_eq(ca.links().len(), 1);
        listener.verify(t, CONFIG | RUNTIME | LINKS);
    }

    //////////////////////////////////////////////////////////////////////////
    // Subscribe
    //////////////////////////////////////////////////////////////////////////

    fn verify_subscribe(&mut self, t: &mut Test) {
        let c = self.comps();
        let client = self.client();
        let change_props = |e: &SoxEnv| ok(e.invoke(&c.sox_test, "changeProps", Some(&Value::int(c.a.id))));

        // subscribe to tree events
        ok(client.subscribe_to_all_tree_events());

        // load a
        let ca = some(ok(client.load(c.a.id)));
        let listener = Listener::new(&ca);
        listener.clear();
        t.verify_eq(ca.subscription(), TREE);
        self.verify_sub(t, &c.a, 0);

        // change all the props
        change_props(&self.env);

        // verify old props (from last update)
        t.verify_eq(gbool(&ca, "z2"), false);
        t.verify_eq(gint(&ca, "b1"), 0xf1);
        t.verify_eq(gint(&ca, "b2"), 0xac);
        t.verify_eq(gint(&ca, "s1"), 32001);
        t.verify_eq(gint(&ca, "s2"), 0xbef0);
        t.verify_eq(gint(&ca, "i1"), 0xfedcba09_u32 as i32);
        t.verify_eq(gint(&ca, "i2"), -123456788);
        t.verify_eq(glong(&ca, "j1"), 1);
        t.verify_eq(glong(&ca, "j2"), -2999999999i64);
        t.verify_eq_f32(gfloat(&ca, "f1"), 5.08f32);
        t.verify_eq_f32(gfloat(&ca, "f2"), 3.04f32);
        t.verify_eq_f64(gdouble(&ca, "d1"), 1.0);
        t.verify_eq_f64(gdouble(&ca, "d2"), 257.0);
        t.verify_eq(gbuf(&ca, "bufA"), buf(&[1]));
        t.verify_eq(gbuf(&ca, "bufB"), buf(&[1]));

        // subscribe to just runtime
        ok(client.subscribe(&ca, RUNTIME));
        t.verify_eq(ca.subscription(), TREE | RUNTIME);
        self.verify_sub(t, &c.a, RUNTIME);
        listener.verify(t, RUNTIME);

        // verify new rt props (but old config)
        t.verify_eq(gbool(&ca, "z2"), true);
        t.verify_eq(gint(&ca, "b1"), 0xf1);
        t.verify_eq(gint(&ca, "b2"), 0xad);
        t.verify_eq(gint(&ca, "s1"), 32001);
        t.verify_eq(gint(&ca, "s2"), 0xbef1);
        t.verify_eq(gint(&ca, "i1"), 0xfedcba09_u32 as i32);
        t.verify_eq(gint(&ca, "i2"), -123456787);
        t.verify_eq(glong(&ca, "j1"), 1);
        t.verify_eq(glong(&ca, "j2"), -2999999998i64);
        t.verify_eq_f32(gfloat(&ca, "f1"), 5.08f32);
        t.verify_eq_f32(gfloat(&ca, "f2"), 4.04f32);
        t.verify_eq_f64(gdouble(&ca, "d1"), 1.0);
        t.verify_eq_f64(gdouble(&ca, "d2"), 258.0);
        t.verify_eq(gbuf(&ca, "bufA"), buf(&[1]));
        t.verify_eq(gbuf(&ca, "bufB"), buf(&[2]));

        // change all the props
        change_props(&self.env);
        pause();

        // verify new rt props (but old config)
        t.verify_eq(gbool(&ca, "z2"), false);
        t.verify_eq(gint(&ca, "b1"), 0xf1);
        t.verify_eq(gint(&ca, "b2"), 0xae);
        t.verify_eq(gint(&ca, "s1"), 32001);
        t.verify_eq(gint(&ca, "s2"), 0xbef2);
        t.verify_eq(gint(&ca, "i1"), 0xfedcba09_u32 as i32);
        t.verify_eq(gint(&ca, "i2"), -123456786);
        t.verify_eq(glong(&ca, "j1"), 1);
        t.verify_eq(glong(&ca, "j2"), -2999999997i64);
        t.verify_eq_f32(gfloat(&ca, "f1"), 5.08f32);
        t.verify_eq_f32(gfloat(&ca, "f2"), 5.04f32);
        t.verify_eq_f64(gdouble(&ca, "d1"), 1.0);
        t.verify_eq_f64(gdouble(&ca, "d2"), 259.0);
        t.verify_eq(gbuf(&ca, "bufA"), buf(&[1]));
        t.verify_eq(gbuf(&ca, "bufB"), buf(&[3]));
        listener.verify(t, RUNTIME);

        // subscribe to config
        ok(client.subscribe(&ca, CONFIG));
        t.verify_eq(ca.subscription(), TREE | CONFIG | RUNTIME);
        self.verify_sub(t, &c.a, CONFIG | RUNTIME);
        listener.verify(t, CONFIG);

        // verify new rt anc config props
        t.verify_eq(gbool(&ca, "z2"), false);
        t.verify_eq(gint(&ca, "b1"), 0xf3);
        t.verify_eq(gint(&ca, "b2"), 0xae);
        t.verify_eq(gint(&ca, "s1"), 32003);
        t.verify_eq(gint(&ca, "s2"), 0xbef2);
        t.verify_eq(gint(&ca, "i1"), 0xfedcba0b_u32 as i32);
        t.verify_eq(gint(&ca, "i2"), -123456786);
        t.verify_eq(glong(&ca, "j1"), 3);
        t.verify_eq(glong(&ca, "j2"), -2999999997i64);
        t.verify_eq_f32(gfloat(&ca, "f1"), 7.08f32);
        t.verify_eq_f32(gfloat(&ca, "f2"), 5.04f32);
        t.verify_eq_f64(gdouble(&ca, "d1"), 3.0);
        t.verify_eq_f64(gdouble(&ca, "d2"), 259.0);
        t.verify_eq(gbuf(&ca, "bufA"), buf(&[3]));
        t.verify_eq(gbuf(&ca, "bufB"), buf(&[3]));

        // change all the props
        change_props(&self.env);
        pause();

        // verify new rt anc config props
        t.verify_eq(gbool(&ca, "z2"), true);
        t.verify_eq(gint(&ca, "b1"), 0xf4);
        t.verify_eq(gint(&ca, "b2"), 0xaf);
        t.verify_eq(gint(&ca, "s1"), 32004);
        t.verify_eq(gint(&ca, "s2"), 0xbef3);
        t.verify_eq(gint(&ca, "i1"), 0xfedcba0c_u32 as i32);
        t.verify_eq(gint(&ca, "i2"), -123456785);
        t.verify_eq(glong(&ca, "j1"), 4);
        t.verify_eq(glong(&ca, "j2"), -2999999996i64);
        t.verify_eq_f32(gfloat(&ca, "f1"), 8.08f32);
        t.verify_eq_f32(gfloat(&ca, "f2"), 6.04f32);
        t.verify_eq_f64(gdouble(&ca, "d1"), 4.0);
        t.verify_eq_f64(gdouble(&ca, "d2"), 260.0);
        t.verify_eq(gbuf(&ca, "bufA"), buf(&[4]));
        t.verify_eq(gbuf(&ca, "bufB"), buf(&[4]));
        listener.verify(t, RUNTIME | CONFIG);

        // unsubscribe to runtime
        ok(client.unsubscribe(&ca, RUNTIME));
        t.verify_eq(ca.subscription(), TREE | CONFIG);
        self.verify_sub(t, &c.a, CONFIG);

        // change all the props
        change_props(&self.env);
        pause();

        // verify new config props, old rt
        t.verify_eq(gbool(&ca, "z2"), true);
        t.verify_eq(gint(&ca, "b1"), 0xf5);
        t.verify_eq(gint(&ca, "b2"), 0xaf);
        t.verify_eq(gint(&ca, "s1"), 32005);
        t.verify_eq(gint(&ca, "s2"), 0xbef3);
        t.verify_eq(gint(&ca, "i1"), 0xfedcba0d_u32 as i32);
        t.verify_eq(gint(&ca, "i2"), -123456785);
        t.verify_eq(glong(&ca, "j1"), 5);
        t.verify_eq(glong(&ca, "j2"), -2999999996i64);
        t.verify_eq_f32(gfloat(&ca, "f1"), 9.08f32);
        t.verify_eq_f32(gfloat(&ca, "f2"), 6.04f32);
        t.verify_eq_f64(gdouble(&ca, "d1"), 5.0);
        t.verify_eq_f64(gdouble(&ca, "d2"), 260.0);
        t.verify_eq(gbuf(&ca, "bufA"), buf(&[5]));
        t.verify_eq(gbuf(&ca, "bufB"), buf(&[4]));
        listener.verify(t, CONFIG);

        // change just buf
        let buf_a = some(ca.type_().slot_named("bufA"));
        ok(client.write_id(ca.id(), &buf_a, &Value::Buf(buf(&[19, 72]))));
        pause();
        t.verify_eq(gbuf(&ca, "bufA"), buf(&[19, 72]));
        listener.verify(t, CONFIG);
    }

    fn verify_sub(&mut self, t: &mut Test, x: &OComp, mask: i32) {
        let arg = (x.id << 24) | (self.client().remote_id() << 8) | mask;
        self.verify_server(t, "verifySub", Some(Value::int(arg)));
    }

    //////////////////////////////////////////////////////////////////////////
    // Add
    //////////////////////////////////////////////////////////////////////////

    fn verify_add(&mut self, t: &mut Test) {
        let c = self.comps();
        let client = self.client();

        // load a
        let ca = some(ok(client.load(c.a.id)));
        let kids = ok(ca.children());
        t.verify_eq(kids.len(), 2);
        t.verify_eq(ok(ca.children())[0].id(), c.aa.id);
        t.verify_eq(ok(ca.children())[1].id(), c.ab.id);

        // add another TestComp
        let vals = vec![
            Value::int(0x0203),                             // meta
            Value::TRUE,                                    // z1
            ok(Value::byte(35)),                            // b2
            ok(Value::short(1896)),                         // s2
            Value::int(123454321),                          // i2
            Value::long(0xeeeeddddccccbbbb_u64 as i64),     // j2
            Value::float(601f32),                           // f2
            Value::double(4.8),                             // d2
            Value::Buf(buf(&[0xaa, 0xbb, 0xcc, 0xdd, 0xee])), // bufA (overrun)
            Value::str("hello"),                            // str (overrun)
        ];
        sedona::component::set_test_mode(true);
        let x = ok(client.add(&ca, &ca.type_(), "x", &vals));
        self.x_id = x.id();
        sedona::component::set_test_mode(false);

        // verify local client changes
        let kids = ok(ca.children());
        t.verify_eq(kids.len(), 3);
        t.verify_eq(ok(ca.children())[0].id(), c.aa.id);
        t.verify_eq(ok(ca.children())[1].id(), c.ab.id);
        t.verify_eq(ok(ca.children())[2].id(), x.id());
        t.verify_eq(x.parent_id(), c.a.id);
        t.verify(x.client().is_some_and(|xc| xc.ptr_eq(&client)));
        t.verify(ok(x.parent()).is_some_and(|p| same(&p, &ca)));
        t.verify_eq(x.name(), Some("x".to_string()));
        t.verify_eq(path(&x), "/a/x".to_string());
        t.verify_eq(gint(&x, "meta"), 0x0203);
        t.verify_eq(gbool(&x, "z1"), true);
        t.verify_eq(gint(&x, "b1"), 35);
        t.verify_eq(gint(&x, "s1"), 1896);
        t.verify_eq(gint(&x, "i1"), 123454321);
        t.verify_eq(glong(&x, "j1"), 0xeeeeddddccccbbbb_u64 as i64);
        t.verify_eq_f32(gfloat(&x, "f1"), 601f32);
        t.verify_eq_f64(gdouble(&x, "d1"), 4.8);
        t.verify_eq(gbuf(&x, "bufA").size, 5); // client doesn't see truncation yet
        t.verify_eq(gbuf(&x, "bufA").get(0), 0xaa);
        t.verify_eq(gbuf(&x, "bufA").get(1), 0xbb);
        t.verify_eq(gbuf(&x, "bufA").get(2), 0xcc);
        t.verify_eq(gbuf(&x, "bufA").get(3), 0xdd);
        t.verify_eq(gstr(&x, "str"), "hello".to_string()); // client doesn't see truncation yet

        // verify server side changes
        self.verify_server(t, "verifyAdd", Some(Value::int(x.id())));
    }

    //////////////////////////////////////////////////////////////////////////
    // Rename
    //////////////////////////////////////////////////////////////////////////

    fn verify_rename(&mut self, t: &mut Test) {
        let client = self.client();
        let cx = some(ok(client.load(self.x_id)));
        t.verify_eq(cx.name(), Some("x".to_string()));

        // do the rename
        ok(client.rename(&cx, "foobar"));

        // verify client side
        t.verify_eq(cx.name(), Some("foobar".to_string()));

        // verify server side
        self.verify_server(t, "verifyRename", Some(Value::int(self.x_id)));
    }

    //////////////////////////////////////////////////////////////////////////
    // Reorder
    //////////////////////////////////////////////////////////////////////////

    fn verify_reorder(&mut self, t: &mut Test) {
        let c = self.comps();
        let client = self.client();
        let (b, r, s, tt) = (&c.b, &c.r, &c.s, &c.t);

        // load proxies
        let cb = some(ok(client.load(b.id)));
        let cr = some(ok(client.load(r.id)));
        let cs = some(ok(client.load(s.id)));
        let ct = some(ok(client.load(tt.id)));

        // old order
        t.verify_eq(cb.children_ids().len(), 3);
        t.verify_eq(cb.children_ids()[0], r.id);
        t.verify_eq(cb.children_ids()[1], s.id);
        t.verify_eq(cb.children_ids()[2], tt.id);
        t.verify(same(&ok(cb.children())[0], &cr));
        t.verify(same(&ok(cb.children())[1], &cs));
        t.verify(same(&ok(cb.children())[2], &ct));

        // verify errors
        t.verify(threw(|| client.reorder(&cb, &[tt.id, s.id])));
        t.verify(threw(|| client.reorder(&cb, &[tt.id, s.id, r.id, r.id])));
        t.verify(threw(|| client.reorder(&cb, &[tt.id, s.id, s.id])));
        t.verify(threw(|| client.reorder(&cb, &[tt.id, 9999, r.id])));

        // order
        ok(client.reorder(&cb, &[tt.id, s.id, r.id]));
        ok(client.update(&cb, TREE | CONFIG | RUNTIME | LINKS));

        // verify server side
        self.verify_server(t, "verifyReorderCallback", Some(Value::int(b.id)));

        // new order
        t.verify_eq(cb.children_ids().len(), 3);
        t.verify_eq(cb.children_ids()[0], tt.id);
        t.verify_eq(cb.children_ids()[1], s.id);
        t.verify_eq(cb.children_ids()[2], r.id);
        t.verify(same(&ok(cb.children())[0], &ct));
        t.verify(same(&ok(cb.children())[1], &cs));
        t.verify(same(&ok(cb.children())[2], &cr));

        // order again
        ok(client.reorder(&cb, &[tt.id, r.id, s.id]));
        ok(client.update(&cb, TREE | CONFIG | RUNTIME | LINKS));

        // verify server side again
        self.verify_server(t, "verifyReorderCallback", Some(Value::int(b.id)));

        // new order
        t.verify_eq(cb.children_ids().len(), 3);
        t.verify_eq(cb.children_ids()[0], tt.id);
        t.verify_eq(cb.children_ids()[1], r.id);
        t.verify_eq(cb.children_ids()[2], s.id);
        t.verify(same(&ok(cb.children())[0], &ct));
        t.verify(same(&ok(cb.children())[1], &cr));
        t.verify(same(&ok(cb.children())[2], &cs));
    }

    //////////////////////////////////////////////////////////////////////////
    // Delete
    //////////////////////////////////////////////////////////////////////////

    fn verify_delete(&mut self, t: &mut Test) {
        let c = self.comps();
        let client = self.client();

        // load proxies
        let ca = some(ok(client.load(c.a.id)));
        let cb = some(ok(client.load(c.b.id)));
        let caa = some(ok(client.load(c.aa.id)));
        let _caa1 = some(ok(client.load(c.aa1.id)));
        let _caa2 = some(ok(client.load(c.aa2.id)));

        // check start case
        t.verify_eq(ok(ca.children()).len(), 3);
        t.verify_eq(ok(ca.children())[0].id(), c.aa.id);
        t.verify_eq(ok(ca.children())[1].id(), c.ab.id);
        t.verify_eq(ok(ca.children())[2].id(), self.x_id);

        t.verify_eq(ok(caa.children()).len(), 2);
        t.verify_eq(ok(caa.children())[0].id(), c.aa1.id);
        t.verify_eq(ok(caa.children())[1].id(), c.aa2.id);

        // check links before delete:
        //   a.b1   -> aa.b2
        //   aa.i1  -> b.i2
        //   aa1.i1 -> aa2.i2
        //   aa2.b1 -> b.b2
        ok(client.update(&ca, LINKS));
        ok(client.update(&cb, LINKS));
        t.verify_eq(ca.links().len(), 1);
        t.verify_eq(cb.links().len(), 2);
        verify_link(t, &ca.links()[0], &c.a, "b1", &c.aa, "b2");
        verify_link(t, &cb.links()[0], &c.aa2, "b1", &c.b, "b2");
        verify_link(t, &cb.links()[1], &c.aa, "i1", &c.b, "i2");

        // nuke aa
        ok(client.delete(&caa));

        // verify client side
        t.verify_eq(ok(ca.children()).len(), 2);
        t.verify_eq(ok(ca.children())[0].id(), c.ab.id);
        t.verify_eq(ok(ca.children())[1].id(), self.x_id);

        // error responses
        t.verify(threw_sox(client.load(c.aa.id)));
        t.verify(threw_sox(client.load(c.aa1.id)));
        t.verify(threw_sox(client.load(c.aa2.id)));

        // check links after delete
        ok(client.update(&ca, LINKS));
        ok(client.update(&cb, LINKS));
        t.verify_eq(ca.links().len(), 0);
        t.verify_eq(cb.links().len(), 0);

        // verify server side
        self.verify_server(t, "verifyDelete", Some(Value::int(c.aa.id)));
        self.verify_server(t, "verifyDelete", Some(Value::int(c.aa1.id)));
        self.verify_server(t, "verifyDelete", Some(Value::int(c.aa2.id)));
    }

    //////////////////////////////////////////////////////////////////////////
    // Links
    //////////////////////////////////////////////////////////////////////////

    //   b:           TestComp
    //     r:         TestComp
    //     s:         TestComp
    //     t:         TestComp
    //

    fn verify_links(&mut self, t: &mut Test) {
        let c = self.comps();
        let client = self.client();
        let (r, s, tt) = (&c.r, &c.s, &c.t);

        let cr = some(ok(client.load(r.id)));
        let cs = some(ok(client.load(s.id)));
        let ct = some(ok(client.load(tt.id)));

        let r_listener = Listener::new(&cr);
        let s_listener = Listener::new(&cs);
        let t_listener = Listener::new(&ct);

        ok(client.subscribe_many(&[cr.clone(), cs.clone(), ct.clone()], LINKS));
        r_listener.verify(t, LINKS);
        s_listener.verify(t, LINKS);
        t_listener.verify(t, LINKS);

        // start off:
        //   r.i1 -> s.i2
        //   s.f1 -> t.f2
        t.verify_eq(cr.links().len(), 1);
        verify_link(t, &cr.links()[0], r, "i1", s, "i2");
        t.verify_eq(cs.links().len(), 2);
        verify_link(t, &cs.links()[0], r, "i1", s, "i2");
        verify_link(t, &cs.links()[1], s, "f1", tt, "f2");
        t.verify_eq(ct.links().len(), 1);
        verify_link(t, &ct.links()[0], s, "f1", tt, "f2");

        let link = |from: &Arc<SoxComponent>, fs: &str, to: &Arc<SoxComponent>, ts: &str| {
            Link::new(from.id(), some(from.type_().slot_named(fs)).id, to.id(), some(to.type_().slot_named(ts)).id)
        };

        // add r.s1 -> t.s2
        ok(client.link(&link(&cr, "s1", &ct, "s2")));
        pause();
        r_listener.verify(t, LINKS);
        s_listener.verify(t, 0);
        t_listener.verify(t, LINKS);

        // should now be:
        //   r.i1 -> s.i2
        //   r.s1 -> t.s2
        //   s.f1 -> t.f2
        t.verify_eq(cr.links().len(), 2);
        verify_link(t, &cr.links()[0], r, "s1", tt, "s2");
        verify_link(t, &cr.links()[1], r, "i1", s, "i2");
        t.verify_eq(cs.links().len(), 2);
        verify_link(t, &cs.links()[0], r, "i1", s, "i2");
        verify_link(t, &cs.links()[1], s, "f1", tt, "f2");
        t.verify_eq(ct.links().len(), 2);
        verify_link(t, &ct.links()[0], r, "s1", tt, "s2");
        verify_link(t, &ct.links()[1], s, "f1", tt, "f2");

        // remove r.i1 -> s.i2
        ok(client.unlink(&link(&cr, "i1", &cs, "i2")));
        pause();
        r_listener.verify(t, LINKS);
        s_listener.verify(t, LINKS);
        t_listener.verify(t, 0);

        // should now be:
        //   r.s1 -> t.s2
        //   s.f1 -> t.f2
        t.verify_eq(cr.links().len(), 1);
        verify_link(t, &cr.links()[0], r, "s1", tt, "s2");
        t.verify_eq(cs.links().len(), 1);
        verify_link(t, &cs.links()[0], s, "f1", tt, "f2");
        t.verify_eq(ct.links().len(), 2);
        verify_link(t, &ct.links()[0], r, "s1", tt, "s2");
        verify_link(t, &ct.links()[1], s, "f1", tt, "f2");

        // remove r.s1 -> t.s2
        ok(client.unlink(&link(&cr, "s1", &ct, "s2")));
        pause();
        r_listener.verify(t, LINKS);
        s_listener.verify(t, 0);
        t_listener.verify(t, LINKS);

        // should now be:
        //   s.f1 -> t.f2
        t.verify_eq(cr.links().len(), 0);
        t.verify_eq(cs.links().len(), 1);
        verify_link(t, &cs.links()[0], s, "f1", tt, "f2");
        t.verify_eq(ct.links().len(), 1);
        verify_link(t, &ct.links()[0], s, "f1", tt, "f2");

        ok(client.unsubscribe_many(&[cr, cs, ct], LINKS));
    }

    //////////////////////////////////////////////////////////////////////////
    // Query
    //////////////////////////////////////////////////////////////////////////

    fn verify_query(&mut self, t: &mut Test) {
        let c = self.comps();
        let client = self.client();
        let schema = self.env.schema().clone();
        let query = |qname: &str| ok(client.query_service(&type_named(&schema, qname)));

        // sox service
        let ids = query("sox::SoxService");
        t.verify_eq(ids.len(), 1);
        t.verify_eq(ids[0], c.sox.id);

        // user service
        let ids = query("sys::UserService");
        t.verify_eq(ids.len(), 1);
        t.verify_eq(ids[0], c.users.id);

        // web service
        let ids = query("web::WebService");
        t.verify_eq(ids.len(), 1);
        t.verify_eq(ids[0], c.web.id);

        // all services
        let ids = query("sys::Service");
        t.verify_eq(ids.len(), 4);

        // zero entry is platform service (which might go away)
        t.verify_eq(ids[0], c.users.id);
        t.verify_eq(ids[1], c.web.id);
        t.verify_eq(ids[2], c.sox.id);
        t.verify_eq(ids[3], c.plat.id);

        // bad services
        let ids = query("sys::User");
        t.verify_eq(ids.len(), 0);
    }

    //////////////////////////////////////////////////////////////////////////
    // FileTransfer
    //////////////////////////////////////////////////////////////////////////

    fn verify_file_transfer_all(&mut self, t: &mut Test) {
        // test file not found
        self.verify_file_not_found(t);

        // test empty file
        self.verify_file_transfer(t, "", None);

        // test 1 byte file
        self.verify_file_transfer(t, "#", None);

        // test 3 byte file
        self.verify_file_transfer(t, "abc", None);

        // now test right below and and above the 1, 2, and 3 chunk boundary
        for i in 0..3 {
            let mut req_props = JavaProperties::new();
            req_props.put("chunkSize", "10");
            for j in 8..=12 {
                let data: String = (0..i * 10 + j).map(|x| (b'0' + x as u8) as char).collect();
                let res_props = self.verify_file_transfer(t, &data, Some(&req_props));
                t.verify(some(res_props.get_property("chunkSize")) == "10");
            }
        }

        // test little file with dropped chunks
        let mut req_props = JavaProperties::new();
        req_props.put("chunkSize", "3");
        req_props.put("test.drop", "0");
        self.verify_file_transfer(t, "0123abcd[.]", Some(&req_props));
        req_props.put("test.drop", "1");
        self.verify_file_transfer(t, "0123abcd[.]", Some(&req_props));
        req_props.put("test.drop", "2");
        self.verify_file_transfer(t, "0123abcd[.]", Some(&req_props));
        req_props.put("test.drop", "3");
        self.verify_file_transfer(t, "0123abcd[.]", Some(&req_props));
        req_props.put("test.drop", "0,1,3");
        self.verify_file_transfer(t, "0123abcd[.]", Some(&req_props));

        // test a big file
        let mut sb = String::new();
        for i in 0..2000 {
            sb.push((b'a' + (i % 26) as u8) as char);
            if i > 0 && (i + 1) % 26 == 0 {
                sb.push('\n');
            }
        }
        sb.push_str("\n[end]");
        self.verify_file_transfer(t, &sb, None);

        // test big file with dropped chunks
        let mut req_props = JavaProperties::new();
        req_props.put("chunkSize", "99"); // 21 chunks (0-20)
        req_props.put("test.drop", "0,4,17,19");
        self.verify_file_transfer(t, &sb, Some(&req_props));
    }

    fn verify_binary_transfer(&mut self, t: &mut Test) {
        const INIT: &str = "0123456789";
        const URI: &str = "blob.txt";
        let client = self.client();
        let mut put_props = JavaProperties::new();

        // create initial state
        put_props.put("mode", "w");
        ok(client.put_file(URI, mem_file(INIT), Some(put_props.clone()), None));
        sleep(100);

        put_props.put("mode", "m");
        put_props.put("chunkSize", "1");
        // try a bad offset (bigger than file) for get
        self.verify_bin_get(t, "", 0, 10);
        self.verify_bin_get(t, "", 1, 10);

        // quickly test 1 byte read boundaries
        self.verify_bin_get(t, "9", 1, 9);
        self.verify_bin_get(t, "9", 0, 9); // equivalent to previous
        self.verify_bin_get(t, "0", 1, 0);

        let mut expected = INIT.to_string();
        for i in 0..=(INIT.len() / 2 + 1) {
            let c = (b'a' + i as u8) as char;
            let s = format!("{}{}", c, c);
            put_props.put("offset", &(i * 2).to_string());
            out_println!();
            out_println!("]]]]]]]]]]]]]]]]]>>> TEST BINARY PUT {}", put_props);
            self.setup_binary_drops();
            ok(client.put_file(URI, mem_file(&s), Some(put_props.clone()), None));
            sleep(100);

            let rest = if (i + 1) * 2 < INIT.len() { substring(&expected, (i + 1) * 2) } else { String::new() };
            expected = format!("{}{}{}{}", substring_to(&expected, i * 2), c, c, rest);

            self.verify_bin_get(t, &expected, 0, 0);
            self.verify_bin_get(t, &s, 2, (i * 2) as i32);
            // next two make sure sox adjusts for file size that is too big for offset
            self.verify_bin_get(t, &substring(&expected, i), 0, i as i32);
            self.verify_bin_get(t, &substring(&expected, i), expected.len() as i32, i as i32);
        }
    }

    fn verify_bin_get(&mut self, t: &mut Test, expected: &str, file_size: i32, offset: i32) -> JavaProperties {
        let b: SharedBuf = Arc::new(Mutex::new(Buf::new()));
        let mut get_props = JavaProperties::new();
        get_props.put("fileSize", &file_size.to_string());
        get_props.put("offset", &offset.to_string());
        get_props.put("chunkSize", "1");

        out_println!();
        out_println!("]]]]]]]]]]]]]]]]]>>> TEST BINARY GET {}", get_props);
        if BIN_DROP_COUNT.fetch_add(1, Ordering::SeqCst) % 3 == 0 {
            self.setup_binary_drops();
        }

        let bb = b.clone();
        let resp_props = self.try_transfer(GETFILE, "blob.txt", &move || sox_file::make_buf(bb.clone()), Some(&get_props));

        let (size, bytes) = {
            let b = b.lock().unwrap_or_else(|e| e.into_inner());
            (b.size, b.trim())
        };
        t.verify_eq(expected.encode_utf16().count(), size);
        let s = String::from_utf8_lossy(&bytes).into_owned();
        out_println!("Verify: {} == {}", expected, s);
        t.verify_eq(expected.to_string(), s);

        self.hooks().clear_drop();
        resp_props
    }

    fn hooks(&self) -> Arc<TestHooks> {
        let session = some(self.client().session());
        hooks_of(&session)
    }

    fn setup_binary_drops(&self) {
        let drop = [0, 1, 2, 3, 5, 7, 11, 13, 17, 19, 21, 23];
        let test_hooks = self.hooks();
        test_hooks.clear_drop();
        for d in drop {
            test_hooks.add_drop(test_hooks.send_seq_num().wrapping_add(1).wrapping_add(d));
        }
    }

    fn verify_file_not_found(&mut self, t: &mut Test) {
        let x = t.test_dir().join("x");
        let r = self.client().get_file("boo hoo.txt", sox_file::make(&x), None, None);
        let ex = match r {
            Ok(_) => None,
            Err(e) if e.class_name() == "sedona.sox.SoxException" => {
                out_println!("  {}", e.to_java_string());
                Some(e)
            }
            Err(e) => std::panic::panic_any(e.to_java_string()),
        };
        t.verify(ex.is_some());
        let ex = some(ex);
        // ex.getMessage().indexOf("not found") > 0 (in UTF-16 units)
        let msg = ex.message();
        let index = msg.find("not found").map(|i| msg[..i].encode_utf16().count() as i32).unwrap_or(-1);
        t.verify(index > 0);
    }

    fn verify_file_transfer(&mut self, t: &mut Test, data: &str, req_props: Option<&JavaProperties>) -> JavaProperties {
        // setup drop sequences
        let drop_str = req_props.map(|p| p.get_property_or("test.drop", "").to_string()).unwrap_or_default();
        let test_hooks = self.hooks();

        // drop a keep alive for good measure
        if !drop_str.is_empty() {
            test_hooks.drop_type.store(dasp_const::KEEPALIVE, Ordering::SeqCst);
        }

        // parse drop seq nums
        for tok in text_util::split(&drop_str, ',') {
            let chunk_num = parse_int(&tok);
            test_hooks.add_drop(test_hooks.send_seq_num().wrapping_add(1).wrapping_add(chunk_num));
        }

        // write test file to app's directory
        let f = t.test_dir().join("transfer.txt");
        write_file(&f, data);

        // get/read our test file
        out_println!();
        out_println!("]]]]]]]]]]]]]]]]]>>> TEST FILE GET {} {}", props_str(req_props), data.encode_utf16().count());
        let g = t.test_dir().join("get.txt");

        let gg = g.clone();
        let _res_props = self.try_transfer(GETFILE, "transfer.txt", &move || sox_file::make(&gg), req_props);

        t.verify(g.exists());
        t.verify_eq(file_length(&g), file_length(&f));
        t.verify_eq(data.to_string(), read_to_str(&g));

        out_println!();
        out_println!("]]]]]]]]]]]]]]]]]>>> TEST FILE PUT {}", props_str(req_props));
        // put/write out test file
        let p = t.test_dir().join("put.txt");

        let ff = f.clone();
        let res_props = self.try_transfer(PUTFILE, "put.txt", &move || sox_file::make(&ff), req_props);

        sleep(100); // give server a chance to close
        t.verify(p.exists());
        t.verify_eq(file_length(&p), file_length(&f));
        t.verify_eq(data.to_string(), read_to_str(&p));

        res_props
    }

    /// Do a Sox file transfer, with a few retries if necessary.  Allows for OS conditions
    /// that might cause file I/O to fail temporarily.  `file` makes the `SoxFile` (the
    /// original passes the same object to every attempt).
    fn try_transfer(&self, which: i32, fname: &str, file: &dyn Fn() -> Box<dyn SoxFile>, props: Option<&JavaProperties>) -> JavaProperties {
        let client = self.client();
        let max_attempts = 10;
        let fn_ = if which == GETFILE { "get" } else { "put" };
        let attempt = || {
            if which == GETFILE {
                client.get_file(fname, file(), props.cloned(), None)
            } else {
                client.put_file(fname, file(), props.cloned(), None)
            }
        };

        // Retry to avoid test failure due to transient OS issue (file in use, etc).
        // Give it maxAttempts chances to succeed before throwing exception.
        let mut resp_props = None;
        let mut tries = 0;
        while tries < max_attempts - 1 {
            // catch (Exception e) { }
            if let Ok(p) = catch_exception(&attempt) {
                resp_props = Some(p);
            }
            if resp_props.is_some() {
                break;
            }
            sleep(10);
            tries += 1;
        }

        // Try once more (if necessary), this time catch exception if any & fail
        match resp_props {
            None => match catch_exception(&attempt) {
                Ok(p) => p,
                Err(e) => {
                    e.print_stack_trace();
                    fail_msg(&format!("\nFailed to {} file {} after {} attempts", fn_, fname, max_attempts))
                }
            },
            Some(p) => {
                out_println!("\t{}file({}) succeeded after {} failures.", fn_, fname, tries);
                p
            }
        }
    }

    //////////////////////////////////////////////////////////////////////////
    // FileRename
    //////////////////////////////////////////////////////////////////////////

    fn verify_file_rename(&mut self, t: &mut Test) {
        let o = t.test_dir().join("oldname.txt");
        let n = t.test_dir().join("newname.txt");
        let _ = std::fs::remove_file(&o);
        let _ = std::fs::remove_file(&n);
        write_file(&o, "");
        t.verify(o.exists());
        t.verify(!n.exists());

        ok(self.client().rename_file("oldname.txt", "newname.txt"));

        t.verify(!o.exists());
        t.verify(n.exists());
    }

    //////////////////////////////////////////////////////////////////////////
    // Close
    //////////////////////////////////////////////////////////////////////////

    fn verify_close(&mut self, t: &mut Test) {
        let client = self.client();
        let remote_id = client.remote_id();

        trace("Close...");
        t.verify(!client.is_closed());
        t.verify(client.remote_id() != -1);
        client.close();
        t.verify(client.is_closed());
        t.verify(client.remote_id() == -1);

        ok(client.connect());
        self.verify_server(t, "verifyClose", Some(Value::int(remote_id)));
        client.close();
        t.verify(client.is_closed());
    }

    //////////////////////////////////////////////////////////////////////////
    // Utils
    //////////////////////////////////////////////////////////////////////////

    fn verify_server(&mut self, t: &mut Test, action: &str, arg: Option<Value>) {
        let sox_test = self.comps().sox_test;
        let e = &self.env;
        trace(&format!("verifyServer({})", action));
        let verifies_before = ok(e.read_int(&sox_test, "verifies"));
        let failures_before = ok(e.read_int(&sox_test, "failures"));

        trace("{");
        ok(e.invoke(&sox_test, action, arg.as_ref()));
        trace("}");

        let verifies_after = ok(e.read_int(&sox_test, "verifies"));
        let failures_after = ok(e.read_int(&sox_test, "failures"));
        t.verify(verifies_after > verifies_before);
        t.verify(failures_after == failures_before);
    }
}

fn verify_link(t: &mut Test, link: &Link, from: &OComp, from_slot: &str, to: &OComp, to_slot: &str) {
    let from_slot = from.slot(from_slot);
    let to_slot = to.slot(to_slot);

    t.verify_eq(link.from_comp_id, from.id);
    t.verify_eq(link.from_slot_id, from_slot.id);
    t.verify_eq(link.to_comp_id, to.id);
    t.verify_eq(link.to_slot_id, to_slot.id);
}

/// `catch (DaspException e) { errorCode = e.errorCode; }` (`-1` when nothing is thrown;
/// any other exception propagates).
fn dasp_error_code<T>(r: sedona_sox::Result<T>) -> i32 {
    match r {
        Ok(_) => -1,
        Err(e) => match e.dasp_error_code() {
            Some(code) => code,
            None => std::panic::panic_any(e.to_java_string()),
        },
    }
}

/// `"" + props` (`null` for no properties)
fn props_str(p: Option<&JavaProperties>) -> String {
    p.map(|p| p.to_string()).unwrap_or_else(|| "null".to_string())
}

/// `Integer.parseInt(s)`
fn parse_int(s: &str) -> i32 {
    s.parse::<i32>()
        .unwrap_or_else(|_| std::panic::panic_any(format!("java.lang.NumberFormatException: For input string: \"{}\"", s)))
}

/// `memFile(s)`: `SoxFile.make(new Buf(s.getBytes()))`
fn mem_file(s: &str) -> Box<dyn SoxFile> {
    sox_file::make_buf(Arc::new(Mutex::new(Buf::from_bytes(s.as_bytes().to_vec()))))
}

/// `s.substring(begin)` of an ASCII string
fn substring(s: &str, begin: usize) -> String {
    match s.get(begin..) {
        Some(x) => x.to_string(),
        None => std::panic::panic_any(format!("java.lang.StringIndexOutOfBoundsException: begin {}, end {}, length {}", begin, s.len(), s.len())),
    }
}

/// `s.substring(0, end)` of an ASCII string
fn substring_to(s: &str, end: usize) -> String {
    match s.get(..end) {
        Some(x) => x.to_string(),
        None => std::panic::panic_any(format!("java.lang.StringIndexOutOfBoundsException: begin 0, end {}, length {}", end, s.len())),
    }
}

/// `new PrintWriter(openFileWriter(f)).print(data)` (UTF-8)
fn write_file(f: &Path, data: &str) {
    if let Err(e) = std::fs::write(f, data) {
        std::panic::panic_any(sedona::util::Exception::from(e).to_java_string());
    }
}

/// `readToStr(f)`
fn read_to_str(f: &Path) -> String {
    match std::fs::read(f) {
        Ok(b) => String::from_utf8_lossy(&b).into_owned(),
        Err(e) => std::panic::panic_any(sedona::util::Exception::from(e).to_java_string()),
    }
}

/// `File.length()`: 0 when the file does not exist.
fn file_length(f: &Path) -> u64 {
    std::fs::metadata(f).map(|m| m.len()).unwrap_or(0)
}

//////////////////////////////////////////////////////////////////////////
// Listener
//////////////////////////////////////////////////////////////////////////

/// `SoxTest.Listener`: installed as the target's listener; records the last component and
/// the union of the masks it was called with.
struct Listener {
    target: Arc<SoxComponent>,
    state: Arc<ListenerState>,
}

#[derive(Default)]
struct ListenerState {
    /// (comp, mask)
    fields: Mutex<(Option<Arc<SoxComponent>>, i32)>,
}

impl SoxComponentListener for ListenerState {
    fn changed(&self, comp: &Arc<SoxComponent>, mask: i32) {
        let mut f = self.fields.lock().unwrap_or_else(|e| e.into_inner());
        f.0 = Some(comp.clone());
        f.1 |= mask;
    }
}

impl Listener {
    fn new(target: &Arc<SoxComponent>) -> Listener {
        let state = Arc::new(ListenerState::default());
        target.set_listener(Some(state.clone()));
        Listener { target: target.clone(), state }
    }

    fn clear(&self) {
        *self.state.fields.lock().unwrap_or_else(|e| e.into_inner()) = (None, 0);
    }

    fn verify(&self, t: &mut Test, mask: i32) {
        let (comp, this_mask) = self.state.fields.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if mask == 0 {
            if let Some(c) = &comp {
                out_println!("Listener.verify {} mask={:x}", c, this_mask as u32);
            }
            t.verify(comp.is_none());
        } else {
            let msg = format!("{} != {}", comp.as_ref().map(|c| c.to_string()).unwrap_or_else(|| "null".to_string()), self.target);
            t.verify_msg(comp.as_ref().is_some_and(|c| Arc::ptr_eq(c, &self.target)), &msg);
        }
        t.verify_eq(this_mask, mask);
        self.clear();
    }
}
