//
// Copyright (c) 2008 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   12 Jun 08  Brian Frank  Creation
//

//! Port of `sedonac.test.SecurityTest` (over Sox).

use super::abstract_sox_test::{self as base, catch_exception, new_comp, ok, some, svm_name, threw, trace, type_named, AbstractSoxTest, OComp, SoxEnv, CONFIG, LINKS, RUNTIME, TREE};
use super::{Test, TestMethod};
use sedona::constants::{AI, AR, AW, OI, OR, OW, PROV_APP, PROV_KITS, PROV_SVM, UA};
use sedona::offline::{CompRef, OfflineApp, OfflineComponent, OfflineLink};
use sedona::util::{array_util, user_util};
use sedona::{Buf, Component, KitPart, Link, Schema, Value};
use sedona_sox::java::inet;
use sedona_sox::sox::{sox_file, SoxClient, SoxComponent};
use std::sync::Arc;

const ALL: i32 = TREE | CONFIG | RUNTIME | LINKS;

pub fn methods() -> Vec<TestMethod> {
    vec![("test", test)]
}

pub fn test(t: &mut Test) {
    let mut x = SecurityTest::default();
    base::test(&mut x, t);
}

/// The test's fields; the components are those of the app `buildApp` made.
#[derive(Default)]
struct SecurityTest {
    env: SoxEnv,
    app: Option<OfflineApp>,
    comps: Option<Comps>,
    update_or_sub: bool,
}

struct Comps {
    app: OComp,
    service: OComp,
    u0: OComp,
    u3: OComp,
    g0: OComp,
    g1: OComp,
    g2: OComp,
    g3: OComp,
    g01: OComp,
    g12: OComp,
    g23: OComp,
}

impl AbstractSoxTest for SecurityTest {
    fn sox(&mut self) -> &mut SoxEnv {
        &mut self.env
    }

    fn do_test(&mut self, t: &mut Test) {
        let Comps { app, service, u0, u3, g0, g1, g2, g3, g01, g12, g23 } = some(self.comps.take());

        // verify root has full access
        self.connect(t, "root");
        self.verify_perm(t, &g0, OR | OW | OI | AR | AW | AI | UA);
        self.verify_perm(t, &g1, OR | OW | OI | AR | AW | AI | UA);
        self.verify_perm(t, &g2, OR | OW | OI | AR | AW | AI | UA);
        self.verify_perm(t, &g3, OR | OW | OI | AR | AW | AI | UA);
        self.verify_perm(t, &g01, OR | OW | OI | AR | AW | AI | UA);
        self.verify_perm(t, &g23, OR | OW | OI | AR | AW | AI | UA);
        self.verify_user(t, &u0, true);
        self.verify_user(t, &u3, true);
        self.verify_tree(t, &g2, true);
        self.verify_link(t, &g0, &g23, true);
        self.verify_prov(t, svm_name(), true);
        self.verify_prov(t, "kits.scode", false);
        self.verify_prov(t, "app.sab", false);
        self.client().close();

        // verify ann has full access op access only to group 0
        self.connect(t, "ann");
        self.verify_perm(t, &g0, OR | OW | OI);
        self.verify_perm(t, &g1, 0);
        self.verify_perm(t, &g2, 0);
        self.verify_perm(t, &g3, 0);
        self.verify_perm(t, &g01, OR | OW | OI);
        self.verify_perm(t, &g23, 0);
        self.verify_user(t, &u0, false);
        self.verify_user(t, &u3, false);
        self.verify_kids(t, &app, &[&service, &g0]);
        self.verify_tree(t, &g01, false);
        self.verify_link(t, &g0, &g01, false);
        self.verify_prov(t, "svm.exe", false);
        self.verify_prov(t, "kits.scode", false);
        self.verify_prov(t, "app.sab", true);
        self.client().close();

        // verify bob has ro group 0 and or/ow in group 2
        self.connect(t, "bob");
        self.verify_perm(t, &g0, OR);
        self.verify_perm(t, &g1, 0);
        self.verify_perm(t, &g2, OR | OW);
        self.verify_perm(t, &g3, 0);
        self.verify_perm(t, &g01, OR);
        self.verify_perm(t, &g23, OR | OW);
        self.verify_kids(t, &app, &[&service, &g0, &g2]);
        self.verify_tree(t, &g2, false);
        self.verify_prov(t, "svm.exe", false);
        self.verify_prov(t, "kits.scode", true);
        self.verify_prov(t, "app.sab", false);
        self.client().close();

        // dan
        //   group 3  ar|aw|or|ow|oi|ua
        //   group 2  ar|ai|or|ow
        //   group 1  or|oi
        //   group 0  nil
        self.connect(t, "dan");
        self.verify_perm(t, &g0, 0);
        self.verify_perm(t, &g1, OR | OI);
        self.verify_perm(t, &g2, OR | OW | AR | AI);
        self.verify_perm(t, &g3, OR | OW | OI | AR | AW | UA);
        self.verify_perm(t, &g01, OR | OI);
        self.verify_perm(t, &g12, AR | AI | OR | OW | OI);
        self.verify_perm(t, &g23, OR | OW | OI | AR | AW | AI | UA);
        self.verify_user(t, &u0, false);
        self.verify_user(t, &u3, true);
        self.verify_kids(t, &app, &[&g1, &g2, &g3]);
        self.verify_tree(t, &g2, false);
        self.verify_tree(t, &g3, true);
        self.client().close();
    }

    ////////////////////////////////////////////////////////////////
    // Setup
    ////////////////////////////////////////////////////////////////

    fn build_app(&mut self, _t: &mut Test) -> OfflineApp {
        let mut parts = Vec::new();
        for k in ["sys", "sox", "inet", "web"] {
            parts.push(some(ok(KitPart::for_local_kit(k))));
        }
        let schema = ok(Schema::load(&mut parts));
        self.env.schema = Some(schema.clone());

        let mut app = ok(OfflineApp::new(schema.clone()));
        let root = app.root();
        ok(app.comp_mut(root).set_int_named("meta", 0xf));
        let service = ok(app.add(root, new_comp(&schema, "sys::Component", "service")));
        let _plat = ok(app.add(service, new_comp(&schema, "sys::PlatformService", "plat")));
        let _sox = ok(app.add(service, new_comp(&schema, "sox::SoxService", "sox")));
        let users = ok(app.add(service, new_comp(&schema, "sys::UserService", "users")));

        let _root = new_user(&schema, &mut app, users, "root", 0x01, 0x7f7f7f7f, PROV_SVM);
        let _ann = new_user(&schema, &mut app, users, "ann", 0x01, OR | OW | OI, PROV_APP);
        let _bob = new_user(&schema, &mut app, users, "bob", 0x01, ((OR | OW) << 16) | OR, PROV_KITS);
        let _dan = new_user(&schema, &mut app, users, "dan", 0x01, ((AR | AW | OR | OW | OI | UA) << 24) | ((AR | AI | OR | OW) << 16) | ((OR | OI) << 8), 0);
        let u0 = new_user(&schema, &mut app, users, "u0", 0x01, 0, 0);
        let u3 = new_user(&schema, &mut app, users, "u2", 0x08, 0, 0);

        let g0 = new_test_comp(&schema, &mut app, root, "g0", 0x01);
        let g1 = new_test_comp(&schema, &mut app, root, "g1", 0x02);
        let g2 = new_test_comp(&schema, &mut app, root, "g2", 0x04);
        let g3 = new_test_comp(&schema, &mut app, root, "g3", 0x08);
        let g01 = new_test_comp(&schema, &mut app, g3, "g01", 0x03);
        let g12 = new_test_comp(&schema, &mut app, g3, "g12", 0x06);
        let g23 = new_test_comp(&schema, &mut app, g3, "g23", 0x0C);

        app.assign_ids();

        let o = |r: CompRef| OComp::of(&app, r);
        self.comps = Some(Comps {
            app: o(root),
            service: o(service),
            u0: o(u0),
            u3: o(u3),
            g0: o(g0),
            g1: o(g1),
            g2: o(g2),
            g3: o(g3),
            g01: o(g01),
            g12: o(g12),
            g23: o(g23),
        });
        self.app = Some(app.clone());
        app
    }
}

fn new_user(schema: &Schema, app: &mut OfflineApp, users: CompRef, name: &str, groups: i32, perm: i32, prov: i32) -> CompRef {
    let c = ok(app.add(users, new_comp(schema, "sys::User", name)));
    let comp = app.comp_mut(c);
    ok(comp.set_int_named("meta", groups));
    ok(comp.set_buf_named("cred", Buf::from_bytes(user_util::credentials(name, "pw").to_vec())));
    ok(comp.set_int_named("perm", perm));
    ok(comp.set_int_named("prov", prov));
    c
}

/// `newComp(parent, name, groups)`
fn new_test_comp(schema: &Schema, app: &mut OfflineApp, parent: CompRef, name: &str, groups: i32) -> CompRef {
    let type_ = type_named(schema, "sys::TestComp");

    let mut c = ok(OfflineComponent::with_name(type_.clone(), name));
    ok(c.set_int_named("meta", groups));
    ok(c.set_int_named("i1", 'a' as i32));
    ok(c.set_long_named("j1", 'o' as i64));
    ok(c.set_double_named("d1", 123456789f64));
    ok(c.set_str_named("str", "hi"));
    let c = ok(app.add(parent, c));

    // add some dummy children
    let mut d1 = ok(OfflineComponent::with_name(type_.clone(), "dummy1"));
    ok(d1.set_int_named("meta", groups));
    let d1 = ok(app.add(c, d1));
    let mut d2 = ok(OfflineComponent::with_name(type_.clone(), "dummy2"));
    ok(d2.set_int_named("meta", groups));
    let d2 = ok(app.add(c, d2));

    // link d1.f1 -> c.f1
    // link c.f2  -> d2.f2
    let f1 = ok(type_.slot_checked("f1"));
    let f2 = ok(type_.slot_checked("f2"));
    app.add_link(OfflineLink::new(d1, f1.clone(), c, f1.clone()));
    app.add_link(OfflineLink::new(c, f1, d2, f2));

    c
}

impl SecurityTest {
    fn client(&self) -> SoxClient {
        self.env.client().clone()
    }

    fn offline(&self, s: &OComp) -> &OfflineComponent {
        some(self.app.as_ref()).comp(s.r)
    }

    fn connect(&mut self, t: &mut Test, user: &str) {
        trace(&format!("Connect [{}]...", user));
        let addr = inet::get_loopback_address();
        let client = SoxClient::new(self.env.sock(), addr, 1876, user, "pw");
        self.env.client = Some(client.clone());
        ok(client.connect_with(None));
        t.verify(!client.is_closed());
        t.verify(client.session().is_some());
    }

    fn verify_perm(&mut self, t: &mut Test, s: &OComp, perm: i32) {
        let client = self.client();
        out_println!("-- {} {} 0x{:x}...", client.username, s.name, perm as u32);
        let Some(c) = self.verify_comp_read(t, s, perm) else { return };

        t.verify_eq(c.id(), s.id);
        self.update_or_sub = !self.update_or_sub;
        if self.update_or_sub {
            ok(client.subscribe(&c, ALL));
        } else {
            ok(client.update(&c, ALL));
        }

        // verify different permissions
        self.verify_op_read(t, s, &c, perm);
        self.verify_admin_read(t, s, &c, perm);
        self.verify_op_write(t, s, &c, perm);
        self.verify_admin_write(t, s, &c, perm);
        self.verify_op_invoke(t, s, &c, perm);
        self.verify_admin_invoke(t, s, &c, perm);

        // unsubscribe
        ok(client.unsubscribe(&c, ALL));
    }

    fn verify_comp_read(&mut self, t: &mut Test, s: &OComp, perm: i32) -> Option<Arc<SoxComponent>> {
        let client = self.client();
        let (c, ex) = match catch_exception(|| client.load(s.id)) {
            Ok(c) => (c, false),
            Err(_) => (None, true),
        };

        // no operator read means we can't even see component
        if (perm & OR) == 0 {
            t.verify(c.is_none());
            t.verify(ex);

            // verify no update (using direct id)
            t.verify(threw(|| client.update(&SoxComponent::new(&client, s.id, s.type_.clone()), TREE)));

            // verify no subscribe (using direct id)
            // Sox Protocol 1.1 silently ignore subscription in this case.
        }

        c
    }

    fn verify_op_read(&mut self, t: &mut Test, s: &OComp, c: &Arc<SoxComponent>, perm: i32) {
        // read prop
        t.verify_eq(ok(self.env.read_int(s, "i2")), -123456789);
        t.verify_eq(ok(self.env.read_long(s, "j1")), 'o' as i64);

        // update (readComp)
        t.verify_eq(c.permissions(), perm);
        t.verify_eq(ok(c.lock().get_int_named("i2")), -123456789);
        t.verify_eq(ok(c.lock().get_long_named("j1")), 'o' as i64);
    }

    fn verify_admin_read(&mut self, t: &mut Test, s: &OComp, c: &Arc<SoxComponent>, perm: i32) {
        if (perm & AR) != 0 {
            // read prop
            t.verify_eq(ok(self.env.read_int(s, "i1")), 'a' as i32);
            t.verify_eq(ok(self.env.read_str(s, "str")), "hi".to_string());

            // update (readComp)
            t.verify_eq(ok(c.lock().get_int_named("i1")), 'a' as i32);
            t.verify_eq_f64(ok(c.lock().get_double_named("d1")), 123456789f64);
            t.verify_eq_f64(ok(c.lock().get_double_named("d2")), 256f64);
            t.verify_eq(ok(c.lock().get_str_named("str").map(|s| s.to_string())), "hi".to_string());

            // verify can see links
            t.verify_eq(c.links().len(), 2);
        } else {
            // read prop
            t.verify(threw(|| self.env.read_int(s, "i1")));
            t.verify(threw(|| self.env.read_str(s, "str")));

            // update (readComp)
            t.verify_eq(ok(c.lock().get_int_named("i1")), 0);
            t.verify_eq_f64(ok(c.lock().get_double_named("d1")), 0f64);
            t.verify_eq_f64(ok(c.lock().get_double_named("d2")), 256f64);
            t.verify_eq(ok(c.lock().get_str_named("str").map(|s| s.to_string())), "foo".to_string());

            // verify can't see links
            t.verify_eq(c.links().len(), 0);
        }
    }

    fn verify_op_write(&mut self, t: &mut Test, s: &OComp, c: &Arc<SoxComponent>, perm: i32) {
        let client = self.client();
        let j1 = some(c.type_().slot_named("j1"));
        let ex = threw(|| client.write(c, &j1, &Value::long(0xabcdffff0123)));
        if (perm & OW) != 0 {
            t.verify_eq(ok(self.env.read_long(s, "j1")), 0xabcdffff0123);
            ok(client.write(c, &j1, &Value::long('o' as i64)));
        } else {
            t.verify(ex);
            t.verify_eq(ok(self.env.read_long(s, "j1")), 'o' as i64);
        }
    }

    fn verify_admin_write(&mut self, t: &mut Test, s: &OComp, c: &Arc<SoxComponent>, perm: i32) {
        let client = self.client();
        let str_slot = some(c.type_().slot_named("str"));
        let ex = threw(|| client.write(c, &str_slot, &Value::str("foo")));
        if (perm & AW) != 0 {
            t.verify_eq(ok(self.env.read_str(s, "str")), "foo".to_string());
            ok(client.write(c, &str_slot, &Value::str("hi")));
        } else {
            t.verify(ex);
            if (perm & AR) != 0 {
                t.verify_eq(ok(self.env.read_str(s, "str")), "hi".to_string());
            }
        }
    }

    fn verify_op_invoke(&mut self, t: &mut Test, s: &OComp, c: &Arc<SoxComponent>, perm: i32) {
        let client = self.client();
        let add_j1 = some(c.type_().slot_named("addJ1"));
        let ex = threw(|| client.invoke(c, &add_j1, Some(&Value::long(2))));
        if (perm & OI) != 0 {
            t.verify_eq(ok(self.env.read_long(s, "j1")), 'q' as i64);
            ok(client.invoke(c, &add_j1, Some(&Value::long(-2))));
            t.verify_eq(ok(self.env.read_long(s, "j1")), 'o' as i64);
        } else {
            t.verify(ex);
            t.verify_eq(ok(self.env.read_long(s, "j1")), 'o' as i64);
        }
    }

    fn verify_admin_invoke(&mut self, t: &mut Test, s: &OComp, c: &Arc<SoxComponent>, perm: i32) {
        let client = self.client();
        let inc_i1 = some(c.type_().slot_named("incI1"));
        let ex = threw(|| client.invoke(c, &inc_i1, None));
        if (perm & AI) != 0 {
            t.verify_eq(ok(self.env.read_int(s, "i1")), 'b' as i32);
            let add_i1 = some(c.type_().slot_named("addI1"));
            ok(client.invoke(c, &add_i1, Some(&Value::int(-1))));
            t.verify_eq(ok(self.env.read_int(s, "i1")), 'a' as i32);
        } else {
            t.verify(ex);
            if (perm & AR) != 0 {
                t.verify_eq(ok(self.env.read_int(s, "i1")), 'a' as i32);
            }
        }
    }

    fn verify_tree(&mut self, t: &mut Test, s: &OComp, admin_write: bool) {
        let client = self.client();
        let c = some(ok(client.load(s.id)));
        let update_tree = |c: &Arc<SoxComponent>| ok(client.update(c, TREE));
        let orig_num_kids = ok(update_tree(&c).children()).len();
        t.verify(orig_num_kids != 0);

        let add_type = type_named(self.env.schema(), "sys::Folder");
        let add_values = vec![Value::int(ok(self.offline(s).get_int_named("meta")))];

        if admin_write {
            // add
            let folder = ok(client.add(&c, &add_type, "folder", &add_values));
            t.verify_eq(update_tree(&folder).name(), Some("folder".to_string()));
            t.verify_eq(ok(update_tree(&c).children()).len(), orig_num_kids + 1);

            // rename
            t.verify_eq(update_tree(&c).name(), Some(s.name.clone()));
            ok(client.rename(&c, "foobar"));
            t.verify_eq(update_tree(&c).name(), Some("foobar".to_string()));
            ok(client.rename(&c, &s.name));

            // delete
            ok(client.delete(&folder));
            t.verify_eq(ok(update_tree(&c).children()).len(), orig_num_kids);

            // reorder
            let mut kid_ids = c.children_ids();
            let n = kid_ids.len();
            if n == 0 {
                std::panic::panic_any("java.lang.ArrayIndexOutOfBoundsException: Index -1 out of bounds for length 0".to_string());
            }
            array_util::swap(&mut kid_ids, 0, n - 1);
            ok(client.reorder(&c, &kid_ids));
            t.verify_eq(update_tree(&c).children_ids(), kid_ids);
        } else {
            // add
            let ex = threw(|| client.add(&c, &add_type, "folder", &add_values));
            t.verify(ex);
            t.verify_eq(ok(update_tree(&c).children()).len(), orig_num_kids);

            // rename
            t.verify_eq(update_tree(&c).name(), Some(s.name.clone()));
            let ex = threw(|| client.rename(&c, "foobar"));
            t.verify(ex);
            t.verify_eq(update_tree(&c).name(), Some(s.name.clone()));

            // delete
            let ex = threw(|| client.delete(&c));
            t.verify(ex);
            t.verify_eq(update_tree(&c).name(), Some(s.name.clone()));

            // reorder
            let old_ids = c.children_ids();
            let mut new_ids = c.children_ids();
            let n = new_ids.len();
            if n == 0 {
                std::panic::panic_any("java.lang.ArrayIndexOutOfBoundsException: Index -1 out of bounds for length 0".to_string());
            }
            array_util::swap(&mut new_ids, 0, n - 1);
            let ex = threw(|| client.reorder(&c, &new_ids));
            t.verify_eq(update_tree(&c).children_ids(), old_ids);
            t.verify(ex);
        }
    }

    fn verify_link(&mut self, t: &mut Test, from: &OComp, to: &OComp, can: bool) {
        let client = self.client();
        let slot_id = some(to.type_.slot_named("s2")).id;
        let link = Link::new(from.id, slot_id, to.id, slot_id);
        let cto = some(ok(client.load(to.id)));
        let ar_on_to = (cto.permissions() & AR) != 0;
        let expected = if ar_on_to { 2 } else { 0 };
        if can {
            // link
            ok(client.link(&link));

            // verify link
            let links = ok(client.update(&cto, LINKS)).links();
            t.verify_eq(links.len(), 3);
            verify_has_link(t, &links, &link);

            // unlink
            ok(client.unlink(&link));
            t.verify_eq(ok(client.update(&cto, LINKS)).links().len(), 2);
        } else {
            // verify can't link
            let ex = threw(|| client.link(&link));
            let links = ok(client.update(&cto, LINKS)).links();
            t.verify_eq(links.len(), expected);
            t.verify(ex);

            // verify can't unlink (links[1] of an empty array throws as well)
            let ex = match links.get(1) {
                Some(l) => threw(|| client.unlink(l)),
                None => true,
            };
            t.verify_eq(links.len(), expected);
            let links = ok(client.update(&cto, LINKS)).links();
            t.verify_eq(links.len(), expected);
            t.verify(ex);
        }
    }

    fn verify_kids(&mut self, t: &mut Test, s: &OComp, skids: &[&OComp]) {
        let client = self.client();
        let c = some(ok(client.load(s.id)));
        let kids = ok(c.children());
        t.verify_eq(kids.len(), skids.len());
        for (i, skid) in skids.iter().enumerate() {
            t.verify_eq(some(kids.get(i)).id(), skid.id);
        }
    }

    ////////////////////////////////////////////////////////////////
    // User Admin
    ////////////////////////////////////////////////////////////////

    fn verify_user(&mut self, t: &mut Test, s: &OComp, can: bool) {
        let perm = if can { OR | OW | OI | AR | AW | AI } else { 0 };
        let Some(c) = self.verify_comp_read(t, s, perm) else { return };
        ok(self.client().update(&c, ALL));
        let so = self.offline(s);
        let (s_meta, s_cred, s_perm) =
            (ok(so.get_int_named("meta")), ok(so.get_buf_named("cred")).cloned(), ok(so.get_int_named("perm")));
        t.verify_eq(ok(c.lock().get_int_named("meta")), s_meta);
        t.verify_eq(ok(c.lock().get_buf_named("cred")).cloned(), s_cred);
        t.verify_eq(ok(c.lock().get_int_named("perm")), s_perm);
    }

    ////////////////////////////////////////////////////////////////
    // Provisioning
    ////////////////////////////////////////////////////////////////

    fn verify_prov(&mut self, t: &mut Test, filename: &str, can: bool) {
        let out_file = t.test_dir().join("tempprov");
        let _ = std::fs::remove_file(&out_file);
        t.verify(file_length(&out_file) == 0);

        let ex = threw(|| self.client().get_file(filename, sox_file::make(&out_file), None, None));

        if can {
            t.verify(file_length(&out_file) > 0);
            t.verify(!ex);
        } else {
            t.verify(file_length(&out_file) == 0);
            t.verify(ex);
        }
    }
}

fn verify_has_link(t: &mut Test, links: &[Link], link: &Link) {
    if links.iter().any(|l| l == link) {
        return;
    }
    t.verify_msg(false, &format!("Missing link {}", link));
}

/// `File.length()`: 0 when the file does not exist.
fn file_length(f: &std::path::Path) -> u64 {
    std::fs::metadata(f).map(|m| m.len()).unwrap_or(0)
}
