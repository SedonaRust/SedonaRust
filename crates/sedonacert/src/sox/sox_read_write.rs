//
// Copyright (c) 2009 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   22 Jun 09  Brian Frank  Creation
//

//! Port of `sedonacert.sox.SoxReadWrite`: test that we can read/write each property.

use super::sox::{buf, byte, get_bool, get_buf, get_double, get_float, get_int, get_long, len, short, slot, SoxFields, CONFIG, LINKS, RUNTIME, TREE};
use crate::bundle::TestBody;
use crate::runner::Runner;
use crate::test::Test;
use crate::throwable::Result;
use sedona::Value;

pub struct SoxReadWrite;

impl TestBody<SoxFields> for SoxReadWrite {
    fn name(&self) -> &'static str {
        "read-write"
    }

    fn run(&mut self, t: &mut Test, runner: &mut Runner, bundle: &mut SoxFields) -> Result<()> {
        let c = runner.sox()?;
        let x = bundle.sox_cert_comp(runner)?;

        // write each SoxCert property
        c.write(&x, &slot(&x, "z")?, &Value::bool(false))?;
        c.write(&x, &slot(&x, "b")?, &byte(200)?)?;
        c.write(&x, &slot(&x, "s")?, &short(64000)?)?;
        c.write(&x, &slot(&x, "i")?, &Value::int(-123456789))?;
        c.write(&x, &slot(&x, "l")?, &Value::long(-135557))?;
        c.write(&x, &slot(&x, "f")?, &Value::float(-567.0))?;
        c.write(&x, &slot(&x, "d")?, &Value::double(-1972.0))?;
        c.write(&x, &slot(&x, "buf")?, &buf(&[1, 2, 3, 4]))?;

        // verify readProp
        t.verify_eq(&c.read_prop(&x, &slot(&x, "z")?)?, &Value::bool(false))?;
        t.verify_eq(&c.read_prop(&x, &slot(&x, "b")?)?, &byte(200)?)?;
        t.verify_eq(&c.read_prop(&x, &slot(&x, "s")?)?, &short(64000)?)?;
        t.verify_eq(&c.read_prop(&x, &slot(&x, "i")?)?, &Value::int(-123456789))?;
        t.verify_eq(&c.read_prop(&x, &slot(&x, "l")?)?, &Value::long(-135557))?;
        t.verify_eq(&c.read_prop(&x, &slot(&x, "f")?)?, &Value::float(-567.0))?;
        t.verify_eq(&c.read_prop(&x, &slot(&x, "d")?)?, &Value::double(-1972.0))?;
        t.verify_eq(c.read_prop(&x, &slot(&x, "buf")?)?.to_string().as_str(), "0x[01020304]")?;

        // verify update
        c.update(&x, TREE | CONFIG | RUNTIME | LINKS)?;
        t.verify_eq(&x.parent_id(), &0)?;
        t.verify_eq(&len(&x.children_ids()), &0)?;
        t.verify_eq(&get_bool(&x, "z")?, &false)?;
        t.verify_eq(&get_int(&x, "b")?, &200)?;
        t.verify_eq(&get_int(&x, "s")?, &64000)?;
        t.verify_eq(&get_int(&x, "i")?, &-123456789)?;
        t.verify_eq(&get_long(&x, "l")?, &-135557)?;
        t.verify_eq(&get_float(&x, "f")?, &-567.0f32)?;
        t.verify_eq(&get_double(&x, "d")?, &-1972.0)?;
        t.verify_eq(get_buf(&x, "buf")?.to_string().as_str(), "0x[01020304]")?;
        Ok(())
    }
}
