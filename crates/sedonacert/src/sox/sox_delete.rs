//
// Copyright (c) 2009 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   22 Jun 09  Brian Frank  Creation
//

//! Port of `sedonacert.sox.SoxDelete`: test that we can delete a component with children
//! and links.

use super::sox::{at, cert_values, len, link, schema_type_nn, SoxFields, LINKS, TREE};
use crate::bundle::TestBody;
use crate::runner::Runner;
use crate::test::Test;
use crate::throwable::Result;

pub struct SoxDelete;

impl TestBody<SoxFields> for SoxDelete {
    fn name(&self) -> &'static str {
        "delete"
    }

    fn run(&mut self, t: &mut Test, runner: &mut Runner, bundle: &mut SoxFields) -> Result<()> {
        let c = runner.sox()?;
        let x = bundle.sox_cert_comp(runner)?;
        let schema = c.read_schema()?;
        let sox_cert_type = schema_type_nn(&schema, "sox::SoxCert")?;
        let old_kids = x.children_ids();

        // build component tree with children and links:
        //   +-x
        //     +- p
        //     +- a
        //     |   +- k
        //     +- b
        //   a.i -> b.i
        //   b.i -> k.i
        let p = c.add(&x, &sox_cert_type, "p", &cert_values(0)?)?;
        let a = c.add(&x, &sox_cert_type, "a", &cert_values(0)?)?;
        let b = c.add(&x, &sox_cert_type, "b", &cert_values(0)?)?;
        let k = c.add(&a, &sox_cert_type, "k", &cert_values(0)?)?;
        let a2b = link(&a, "i", &b, "i")?;
        let b2k = link(&b, "i", &k, "i")?;
        c.link(&a2b)?;
        c.link(&b2k)?;

        // verify before delete
        c.update(&a, TREE | LINKS)?;
        c.update(&b, TREE | LINKS)?;
        c.update(&k, TREE | LINKS)?;
        t.verify_eq(&a.parent_id(), &x.id())?;
        t.verify_eq(&b.parent_id(), &x.id())?;
        t.verify_eq(&k.parent_id(), &a.id())?;
        let new_kids = x.children_ids();
        t.verify_eq(&len(&new_kids), &(len(&old_kids) + 3))?;
        t.verify_eq(&at(&new_kids, len(&new_kids) - 3)?, &p.id())?;
        t.verify_eq(&at(&new_kids, len(&new_kids) - 2)?, &a.id())?;
        t.verify_eq(&at(&new_kids, len(&new_kids) - 1)?, &b.id())?;
        t.verify_eq(&len(&b.links()), &2)?;
        t.verify_eq(&at(&b.links(), 0)?, &a2b)?;
        t.verify_eq(&at(&b.links(), 1)?, &b2k)?;

        // delete a, verify k deleted and links removed
        c.delete(&a)?;
        c.update(&b, TREE | LINKS)?;
        t.verify_eq(&b.parent_id(), &x.id())?;
        let new_kids = x.children_ids();
        t.verify_eq(&len(&new_kids), &(len(&old_kids) + 2))?;
        t.verify_eq(&at(&new_kids, len(&new_kids) - 2)?, &p.id())?;
        t.verify_eq(&at(&new_kids, len(&new_kids) - 1)?, &b.id())?;
        t.verify_eq(&len(&b.links()), &0)?;
        for gone in [&a, &k] {
            // try { c.update(..); fail(); } catch (SoxException e) { verify(true); }
            match c.update(gone, TREE | LINKS) {
                Ok(_) => return Err(Test::fail()),
                Err(sedona_sox::Error::Sox(_)) => t.verify(true)?,
                Err(e) => return Err(e.into()),
            }
        }

        // cleanup
        c.delete(&b)?;
        Ok(())
    }
}
