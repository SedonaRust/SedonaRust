//
// Copyright (c) 2009 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   22 Jun 09  Brian Frank  Creation
//

//! Port of `sedonacert.sox.SoxAdd`: test that we can add a component to a running app.

use super::sox::{at, cert_values, get_bool, get_buf, get_double, get_float, get_int, get_long, len, schema_type, SoxFields, CONFIG, LINKS, RUNTIME, TREE};
use crate::bundle::TestBody;
use crate::runner::Runner;
use crate::test::Test;
use crate::throwable::{non_null, Result};

pub struct SoxAdd;

impl TestBody<SoxFields> for SoxAdd {
    fn name(&self) -> &'static str {
        "add"
    }

    fn run(&mut self, t: &mut Test, runner: &mut Runner, bundle: &mut SoxFields) -> Result<()> {
        let c = runner.sox()?;
        let schema = c.read_schema()?;

        // verify SoxCert is installed on device
        let sox_cert_type = match schema_type(&schema, "sox::SoxCert")? {
            Some(t) => t,
            None => return Err(Test::fail_msg("sox::SoxCert type not installed")),
        };

        // load app
        let app = non_null(c.load_app()?)?;
        t.verify_eq(&app.id(), &0)?;
        let old_kids = app.children_ids();

        // create SoxCert component
        let x = c.add(&app, &sox_cert_type, "soxcert", &cert_values(0xcc)?)?;
        bundle.sox_cert_id = x.id();

        // verify new children in app
        let app = c.update(&app, TREE)?;
        let new_kids = app.children_ids();
        t.verify_eq(&len(&old_kids), &(len(&new_kids) - 1))?;
        t.verify_eq(&at(&new_kids, len(&new_kids) - 1)?, &x.id())?;

        // update and verify initial values
        c.update(&x, TREE | CONFIG | RUNTIME | LINKS)?;
        t.verify_eq(&x.parent_id(), &0)?;
        t.verify_eq(&len(&x.children_ids()), &0)?;
        t.verify_eq(&get_bool(&x, "z")?, &false)?;
        t.verify_eq(&get_int(&x, "b")?, &0xcc)?;
        t.verify_eq(&get_int(&x, "s")?, &0xcdef)?;
        t.verify_eq(&get_int(&x, "i")?, &(0xcafebabe_u32 as i32))?;
        t.verify_eq(&get_long(&x, "l")?, &(0xcafebabedeadbeef_u64 as i64))?;
        t.verify_eq(&get_float(&x, "f")?, &2.04f32)?;
        t.verify_eq(&get_double(&x, "d")?, &256f64)?;
        t.verify_eq(get_buf(&x, "buf")?.to_string().as_str(), "0x[]")?;
        Ok(())
    }
}
