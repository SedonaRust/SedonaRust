//
// Copyright (c) 2008 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   12 Jun 08  Brian Frank  Creation
//

//! Port of `sedonac.test.PstoreTest` (over Sox).

use super::abstract_sox_test::{self as base, add_admin, new_comp, ok, sleep, some, AbstractSoxTest, OComp, SoxEnv};
use super::{Test, TestMethod};
use sedona::offline::{CompRef, OfflineApp};
use sedona::util::file_util;
use sedona::{Component, KitPart, Schema};
use sedona_sox::java::inet;
use sedona_sox::sox::SoxClient;

pub fn methods() -> Vec<TestMethod> {
    vec![("test", test)]
}

pub fn test(t: &mut Test) {
    ok(file_util::delete(&t.test_dir(), None));
    let mut x = PstoreTest::default();
    base::test(&mut x, t);
}

#[derive(Default)]
struct PstoreTest {
    env: SoxEnv,
    a: Option<OComp>,
    b: Option<OComp>,
    c: Option<OComp>,
    bad_off1: Option<OComp>,
    bad_off2: Option<OComp>,
    bad_size1: Option<OComp>,
    bad_size2: Option<OComp>,
    bad_dup1: Option<OComp>,
    bad_dup2: Option<OComp>,
    bad_dup3: Option<OComp>,
    bad_dup4: Option<OComp>,
    bad_parent: Option<OComp>,
}

fn c(o: &Option<OComp>) -> OComp {
    some(o.clone())
}

impl AbstractSoxTest for PstoreTest {
    fn sox(&mut self) -> &mut SoxEnv {
        &mut self.env
    }

    fn do_test(&mut self, t: &mut Test) {
        let sock = self.env.sock();
        let client = SoxClient::new(sock, inet::get_loopback_address(), 1876, "admin", "pw");
        self.env.client = Some(client.clone());
        ok(client.connect_with(None));
        out_println!("Connected to pstore VM");
        self.verify_status(t);
        self.verify_read_write(t);
        self.verify_resv_change(t);
        client.close();
    }

    ////////////////////////////////////////////////////////////////
    // Setup
    ////////////////////////////////////////////////////////////////

    fn build_app(&mut self, _t: &mut Test) -> OfflineApp {
        let mut parts = Vec::new();
        for k in ["sys", "sox", "inet", "pstore"] {
            parts.push(some(ok(KitPart::for_local_kit(k))));
        }
        let schema = ok(Schema::load(&mut parts));
        self.env.schema = Some(schema.clone());

        let mut app = ok(OfflineApp::new(schema.clone()));
        let root = app.root();
        ok(app.comp_mut(root).set_int_named("meta", 0xf));
        let _plat = ok(app.add(root, new_comp(&schema, "sys::PlatformService", "plat")));
        let _sox = ok(app.add(root, new_comp(&schema, "sox::SoxService", "sox")));
        let users = ok(app.add(root, new_comp(&schema, "sys::UserService", "users")));
        let _admin = add_admin(&mut app, users, "admin", "pw");
        let pstore = ok(app.add(root, new_comp(&schema, "pstore::PstoreService", "pstore")));

        let a = add_file(&schema, &mut app, pstore, "a", 0, 100);
        let b = add_file(&schema, &mut app, pstore, "b", 100, 100);
        let c = add_file(&schema, &mut app, pstore, "c", 200, 100);

        let bad_off1 = add_file(&schema, &mut app, pstore, "badOff1", -100, 10);
        let bad_off2 = add_file(&schema, &mut app, pstore, "badOff2", 800000, 10);
        let bad_size1 = add_file(&schema, &mut app, pstore, "badSz1", 300, 0);
        let bad_size2 = add_file(&schema, &mut app, pstore, "badSz2", 300, 800000);
        let bad_dup1 = add_file(&schema, &mut app, pstore, "badDup1", 1000, 21);
        let bad_dup2 = add_file(&schema, &mut app, pstore, "badDup2", 1020, 50);
        let bad_dup3 = add_file(&schema, &mut app, pstore, "badDup3", 1020, 100);
        let bad_dup4 = add_file(&schema, &mut app, pstore, "badDup4", 1040, 10);
        let bad_parent = add_file(&schema, &mut app, root, "badPar", 300, 1);

        app.assign_ids();

        let o = |r: CompRef| Some(OComp::of(&app, r));
        self.a = o(a);
        self.b = o(b);
        self.c = o(c);
        self.bad_off1 = o(bad_off1);
        self.bad_off2 = o(bad_off2);
        self.bad_size1 = o(bad_size1);
        self.bad_size2 = o(bad_size2);
        self.bad_dup1 = o(bad_dup1);
        self.bad_dup2 = o(bad_dup2);
        self.bad_dup3 = o(bad_dup3);
        self.bad_dup4 = o(bad_dup4);
        self.bad_parent = o(bad_parent);
        app
    }
}

fn add_file(schema: &Schema, app: &mut OfflineApp, parent: CompRef, name: &str, offset: i32, size: i32) -> CompRef {
    let mut c = new_comp(schema, "pstore::TestPstoreFile", name);
    ok(c.set_int_named("resvOffset", offset));
    ok(c.set_int_named("resvSize", size));
    ok(app.add(parent, c))
}

impl PstoreTest {
    ////////////////////////////////////////////////////////////////
    // Status
    ////////////////////////////////////////////////////////////////

    fn verify_status(&mut self, t: &mut Test) {
        let e = &self.env;
        t.verify_eq(ok(e.read_byte(&c(&self.a), "status")), 0);
        t.verify_eq(ok(e.read_byte(&c(&self.b), "status")), 0);
        t.verify_eq(ok(e.read_byte(&c(&self.c), "status")), 0);

        t.verify_eq(ok(e.read_byte(&c(&self.bad_parent), "status")), 2);
        t.verify_eq(ok(e.read_byte(&c(&self.bad_off1), "status")), 4);
        t.verify_eq(ok(e.read_byte(&c(&self.bad_off2), "status")), 4);
        t.verify_eq(ok(e.read_byte(&c(&self.bad_size1), "status")), 5);
        t.verify_eq(ok(e.read_byte(&c(&self.bad_size2), "status")), 5);
        t.verify_eq(ok(e.read_byte(&c(&self.bad_dup1), "status")), 6);
        t.verify_eq(ok(e.read_byte(&c(&self.bad_dup2), "status")), 6);
        t.verify_eq(ok(e.read_byte(&c(&self.bad_dup3), "status")), 6);
        t.verify_eq(ok(e.read_byte(&c(&self.bad_dup4), "status")), 6);
    }

    ////////////////////////////////////////////////////////////////
    // Read/Write
    ////////////////////////////////////////////////////////////////

    fn verify_read_write(&mut self, t: &mut Test) {
        self.verify_read_write_of(t, &c(&self.a));
        self.verify_read_write_of(t, &c(&self.b));
        self.verify_read_write_of(t, &c(&self.c));
    }

    fn verify_read_write_of(&mut self, t: &mut Test, c: &OComp) {
        // c.name().charAt(0)
        let n = some(c.name.encode_utf16().next()) as i32;

        self.remote0(t, c, "verifyOwner", 0);
        self.remote0(t, c, "verifyClaim", 1);
        self.remote0(t, c, "verifyOwner", 1);
        self.remote0(t, c, "verifyTell", 0);
        self.remote(t, c, "verifyWrite", 'a' as i32, 1);
        self.remote0(t, c, "verifyTell", 1);
        self.remote(t, c, "verifyWrite", 'b' as i32, 1);
        self.remote0(t, c, "verifyTell", 2);
        self.remote(t, c, "verifyWrite", 'c' as i32, 1);
        self.remote0(t, c, "verifyTell", 3);
        self.remote(t, c, "verifyWriteI4", 0xab03cc0f_u32 as i32, 1);
        self.remote0(t, c, "verifyTell", 7);

        self.remote(t, c, "verifySeek", 99, 1);
        self.remote0(t, c, "verifyTell", 99);
        self.remote(t, c, "verifyWrite", n, 1);
        self.remote0(t, c, "verifyTell", 100);

        self.remote(t, c, "verifySeek", 0, 1);
        self.remote0(t, c, "verifyTell", 0);
        self.remote0(t, c, "verifyRead", 'a' as i32);
        self.remote0(t, c, "verifyRead", 'b' as i32);
        self.remote0(t, c, "verifyRead", 'c' as i32);
        self.remote0(t, c, "verifyReadS4", 0xab03cc0f_u32 as i32);
        self.remote(t, c, "verifySeek", 99, 1);
        self.remote0(t, c, "verifyTell", 99);
        self.remote0(t, c, "verifyRead", n);
    }

    /// `verifyRemote(c, name, arg, expected)`
    fn remote(&mut self, t: &mut Test, c: &OComp, name: &str, arg: i32, expected: i32) {
        ok(self.env.invoke_int(c, name, arg));
        t.verify_eq(ok(self.env.read_int(c, "result")), expected);
    }

    /// `verifyRemote(c, name, expected)`
    fn remote0(&mut self, t: &mut Test, c: &OComp, name: &str, expected: i32) {
        ok(self.env.invoke(c, name, None));
        t.verify_eq(ok(self.env.read_int(c, "result")), expected);
    }

    ////////////////////////////////////////////////////////////////
    // ResvChange
    ////////////////////////////////////////////////////////////////

    fn verify_resv_change(&mut self, t: &mut Test) {
        let e = &self.env;
        let b = c(&self.b);
        let cc = c(&self.c);
        t.verify_eq(ok(e.read_byte(&b, "status")), 0);
        ok(e.write(&b, "resvSize", 0));
        sleep(100);
        t.verify_eq(ok(e.read_byte(&b, "status")), 5);
        ok(e.write(&b, "resvSize", 150));
        sleep(100);
        t.verify_eq(ok(e.read_byte(&b, "status")), 6);
        ok(e.write(&b, "resvSize", 100));
        sleep(100);
        t.verify_eq(ok(e.read_byte(&b, "status")), 0);
        ok(e.write(&cc, "resvOffset", 150));
        sleep(100);
        t.verify_eq(ok(e.read_byte(&b, "status")), 0);
        t.verify_eq(ok(e.read_byte(&cc, "status")), 6);
        ok(e.write(&cc, "resvOffset", 200));
        sleep(100);
        t.verify_eq(ok(e.read_byte(&b, "status")), 0);
        t.verify_eq(ok(e.read_byte(&cc, "status")), 0);
    }
}
