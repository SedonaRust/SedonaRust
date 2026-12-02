//
// Copyright (c) 2009 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   22 Jun 09  Brian Frank  Creation
//

//! Port of `sedonacert.sox.SoxReorder`: test that we can reorder components.

use super::sox::{at, cert_values, len, schema_type_nn, SoxFields, TREE};
use crate::bundle::TestBody;
use crate::runner::Runner;
use crate::test::Test;
use crate::throwable::Result;

pub struct SoxReorder;

impl TestBody<SoxFields> for SoxReorder {
    fn name(&self) -> &'static str {
        "reorder"
    }

    fn run(&mut self, t: &mut Test, runner: &mut Runner, bundle: &mut SoxFields) -> Result<()> {
        let c = runner.sox()?;
        let x = bundle.sox_cert_comp(runner)?;
        let schema = c.read_schema()?;
        let sox_cert_type = schema_type_nn(&schema, "sox::SoxCert")?;

        // create r with 4 children components to x
        let r = c.add(&x, &sox_cert_type, "r", &cert_values(0)?)?;
        let i = c.add(&r, &sox_cert_type, "i", &cert_values(0)?)?;
        let j = c.add(&r, &sox_cert_type, "j", &cert_values(0)?)?;
        let k = c.add(&r, &sox_cert_type, "k", &cert_values(0)?)?;
        let m = c.add(&r, &sox_cert_type, "m", &cert_values(0)?)?;

        // verify original order
        c.update(&r, TREE)?;
        t.verify_eq(&len(&r.children_ids()), &4)?;
        t.verify_eq(&at(&r.children_ids(), 0)?, &i.id())?;
        t.verify_eq(&at(&r.children_ids(), 1)?, &j.id())?;
        t.verify_eq(&at(&r.children_ids(), 2)?, &k.id())?;
        t.verify_eq(&at(&r.children_ids(), 3)?, &m.id())?;

        // reorder and verify new order
        c.reorder(&r, &[m.id(), i.id(), k.id(), j.id()])?;
        c.update(&r, TREE)?;
        t.verify_eq(&len(&r.children_ids()), &4)?;
        t.verify_eq(&at(&r.children_ids(), 0)?, &m.id())?;
        t.verify_eq(&at(&r.children_ids(), 1)?, &i.id())?;
        t.verify_eq(&at(&r.children_ids(), 2)?, &k.id())?;
        t.verify_eq(&at(&r.children_ids(), 3)?, &j.id())?;

        // cleanup
        c.delete(&r)?;
        Ok(())
    }
}
