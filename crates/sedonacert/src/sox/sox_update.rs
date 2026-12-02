//
// Copyright (c) 2009 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   22 Jun 09  Brian Frank  Creation
//

//! Port of `sedonacert.sox.SoxUpdate`: test that we can update the 4 major component
//! topics: tree, config, runtime, links.

use super::sox::{at, byte, cert_values, get_int, len, link, schema_type_nn, slot, SoxFields, CONFIG, LINKS, RUNTIME, TREE};
use crate::bundle::TestBody;
use crate::runner::Runner;
use crate::test::Test;
use crate::throwable::Result;
use sedona::Value;

pub struct SoxUpdate;

impl TestBody<SoxFields> for SoxUpdate {
    fn name(&self) -> &'static str {
        "update"
    }

    fn run(&mut self, t: &mut Test, runner: &mut Runner, bundle: &mut SoxFields) -> Result<()> {
        let c = runner.sox()?;
        let x = bundle.sox_cert_comp(runner)?;
        let schema = c.read_schema()?;
        let sox_cert_type = schema_type_nn(&schema, "sox::SoxCert")?;

        // start with fresh component
        let u = c.add(&x, &sox_cert_type, "update", &cert_values(0)?)?;
        c.write(&u, &slot(&x, "b")?, &byte(0)?)?;
        c.write(&u, &slot(&x, "i")?, &Value::int(0))?;
        c.update(&u, TREE | CONFIG | RUNTIME | LINKS)?;

        // verify fresh state
        t.verify_eq(&u.parent_id(), &x.id())?;
        t.verify_eq(&len(&u.children_ids()), &0)?;
        t.verify_eq(&get_int(&u, "b")?, &0)?;
        t.verify_eq(&get_int(&u, "i")?, &0)?;
        t.verify_eq(&len(&u.links()), &0)?;

        // make tree, config, runtime, and link changes
        let foo = c.add(&u, &sox_cert_type, "foo", &cert_values(0)?)?;
        let link = link(&u, "i", &u, "i")?;
        c.link(&link)?;
        c.write(&u, &slot(&u, "b")?, &byte(79)?)?;
        c.write(&u, &slot(&u, "i")?, &Value::int(1876))?;

        // update tree
        c.update(&u, TREE)?;
        t.verify_eq(&len(&u.children_ids()), &1)?;
        t.verify_eq(&at(&u.children_ids(), 0)?, &foo.id())?;
        t.verify_eq(&get_int(&u, "b")?, &0)?;
        t.verify_eq(&get_int(&u, "i")?, &0)?;
        t.verify_eq(&len(&u.links()), &0)?;

        // update config
        c.update(&u, CONFIG)?;
        t.verify_eq(&at(&u.children_ids(), 0)?, &foo.id())?;
        t.verify_eq(&get_int(&u, "b")?, &79)?;
        t.verify_eq(&get_int(&u, "i")?, &0)?;
        t.verify_eq(&len(&u.links()), &0)?;

        // update runtime
        c.update(&u, RUNTIME)?;
        t.verify_eq(&at(&u.children_ids(), 0)?, &foo.id())?;
        t.verify_eq(&get_int(&u, "b")?, &79)?;
        t.verify_eq(&get_int(&u, "i")?, &1876)?;
        t.verify_eq(&len(&u.links()), &0)?;

        // update links
        c.update(&u, LINKS)?;
        t.verify_eq(&at(&u.children_ids(), 0)?, &foo.id())?;
        t.verify_eq(&get_int(&u, "b")?, &79)?;
        t.verify_eq(&get_int(&u, "i")?, &1876)?;
        t.verify_eq(&len(&u.links()), &1)?;
        t.verify_eq(&at(&u.links(), 0)?, &link)?;

        // cleanup
        c.delete(&u)?;
        Ok(())
    }
}
