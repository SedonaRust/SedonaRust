//
// Copyright (c) 2009 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   22 Jun 09  Brian Frank  Creation
//

//! Port of `sedonacert.sox.SoxInvoke`: test that we can invoke actions.

use super::sox::{buf, slot, SoxFields};
use crate::bundle::TestBody;
use crate::runner::Runner;
use crate::test::Test;
use crate::throwable::Result;
use sedona::Value;

pub struct SoxInvoke;

impl TestBody<SoxFields> for SoxInvoke {
    fn name(&self) -> &'static str {
        "invoke"
    }

    fn run(&mut self, t: &mut Test, runner: &mut Runner, bundle: &mut SoxFields) -> Result<()> {
        let c = runner.sox()?;
        let x = bundle.sox_cert_comp(runner)?;

        // set properties to know value
        c.write(&x, &slot(&x, "z")?, &Value::bool(false))?;
        c.write(&x, &slot(&x, "i")?, &Value::int(100))?;
        c.write(&x, &slot(&x, "d")?, &Value::double(1000.0))?;
        c.write(&x, &slot(&x, "buf")?, &buf(&[0, 0, 0, 0]))?;

        // invokes
        c.invoke(&x, &slot(&x, "av")?, None)?;
        c.invoke(&x, &slot(&x, "ai")?, Some(&Value::int(23)))?;
        c.invoke(&x, &slot(&x, "ad")?, Some(&Value::double(234.0)))?;
        c.invoke(&x, &slot(&x, "abuf")?, Some(&buf(&[0x34, 0x56, 0xab])))?;

        // verify actions modified props as expected
        t.verify_eq(&c.read_prop(&x, &slot(&x, "z")?)?, &Value::bool(true))?;
        t.verify_eq(&c.read_prop(&x, &slot(&x, "i")?)?, &Value::int(123))?;
        t.verify_eq(&c.read_prop(&x, &slot(&x, "d")?)?, &Value::double(1234.0))?;
        t.verify_eq(c.read_prop(&x, &slot(&x, "buf")?)?.to_string().as_str(), "0x[3456ab]")?;
        Ok(())
    }
}
