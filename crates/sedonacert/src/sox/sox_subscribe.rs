//
// Copyright (c) 2009 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   22 Jun 09  Brian Frank  Creation
//

//! Port of `sedonacert.sox.SoxSubscribe`: test that we can subscribe to the 4 major
//! component topics: tree, config, runtime, links.

use super::sox::{at, byte, cert_values, get, get_int, len, link, schema_type_nn, slot, SoxFields, CONFIG, LINKS, RUNTIME, TREE};
use super::sox_links::sleep;
use crate::bundle::TestBody;
use crate::runner::Runner;
use crate::test::Test;
use crate::throwable::Result;
use sedona::Value;

pub struct SoxSubscribe;

impl TestBody<SoxFields> for SoxSubscribe {
    fn name(&self) -> &'static str {
        "subscribe"
    }

    fn run(&mut self, t: &mut Test, runner: &mut Runner, bundle: &mut SoxFields) -> Result<()> {
        let c = runner.sox()?;
        let x = bundle.sox_cert_comp(runner)?;
        let schema = c.read_schema()?;
        let sox_cert_type = schema_type_nn(&schema, "sox::SoxCert")?;
        let pause = 500; // ms

        // start with fresh component, with link and one child
        let u = c.add(&x, &sox_cert_type, "update", &cert_values(99)?)?;
        c.write(&u, &slot(&x, "b")?, &byte(0)?)?;
        c.write(&u, &slot(&x, "i")?, &Value::int(0))?;
        let link = link(&u, "i", &u, "i")?;
        c.link(&link)?;
        let kid_a = c.add(&u, &sox_cert_type, "kidA", &cert_values(0)?)?;

        // verify initial subscribe of tree/links
        c.subscribe(&u, TREE | LINKS)?;
        t.verify_eq(&u.parent_id(), &x.id())?;
        t.verify_eq(&len(&u.children_ids()), &1)?;
        t.verify_eq(&at(&u.children_ids(), 0)?, &kid_a.id())?;
        t.verify_eq(&get_int(&u, "b")?, &99)?;
        t.verify_eq(&get_int(&u, "i")?, &(0xcafebabe_u32 as i32))?;
        t.verify_eq(&len(&u.links()), &1)?;
        t.verify_eq(&at(&u.links(), 0)?, &link)?;

        // verify initial subscribe of runtime/config
        c.subscribe(&u, RUNTIME | CONFIG)?;
        t.verify_eq(&at(&u.children_ids(), 0)?, &kid_a.id())?;
        t.verify_eq(&get_int(&u, "b")?, &0)?;
        t.verify_eq(&get_int(&u, "i")?, &0)?;
        t.verify_eq(&at(&u.links(), 0)?, &link)?;

        // make change to runtime and config prop, verify event
        c.write(&u, &slot(&u, "b")?, &byte(21)?)?;
        c.write(&u, &slot(&u, "f")?, &Value::float(1066.0))?;
        sleep(pause)?;
        t.verify_eq(&get(&u, "f")?, &Some(Value::float(1066.0)))?;
        t.verify_eq(&get(&u, "b")?, &Some(byte(21)?))?;

        // remove link, verify event
        c.unlink(&link)?;
        sleep(pause)?;
        t.verify_eq(&len(&u.links()), &0)?;

        // remove child & add link, verify event
        c.delete(&kid_a)?;
        c.link(&link)?;
        sleep(pause)?;
        t.verify_eq(&len(&u.children_ids()), &0)?;
        t.verify_eq(&len(&u.links()), &1)?;
        t.verify_eq(&at(&u.links(), 0)?, &link)?;

        // add child
        let kid_b = c.add(&u, &sox_cert_type, "kidB", &cert_values(0)?)?;
        sleep(pause)?;
        t.verify_eq(&len(&u.children_ids()), &1)?;
        t.verify_eq(&at(&u.children_ids(), 0)?, &kid_b.id())?;

        // cleanup
        c.delete(&u)?;
        Ok(())
    }
}
