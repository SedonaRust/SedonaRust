//
// Copyright (c) 2009 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   22 Jun 09  Brian Frank  Creation
//

//! Port of `sedonacert.sox.SoxLinks`: test that we can add/remove links and they actually
//! work.

use super::sox::{cert_values, link, schema_type_nn, slot, SoxFields};
use crate::bundle::TestBody;
use crate::runner::Runner;
use crate::test::Test;
use crate::throwable::{non_null, Result, Throwable};
use sedona::Value;
use std::time::Duration;

pub struct SoxLinks;

/// `Thread.sleep(ms)`: a negative value throws `IllegalArgumentException`.
pub fn sleep(ms: i64) -> Result<()> {
    if ms < 0 {
        return Err(Throwable::new("java.lang.IllegalArgumentException", Some("timeout value is negative")));
    }
    std::thread::sleep(Duration::from_millis(ms as u64));
    Ok(())
}

impl TestBody<SoxFields> for SoxLinks {
    fn name(&self) -> &'static str {
        "links"
    }

    fn run(&mut self, t: &mut Test, runner: &mut Runner, bundle: &mut SoxFields) -> Result<()> {
        let c = runner.sox()?;
        let x = bundle.sox_cert_comp(runner)?;
        let schema = c.read_schema()?;
        let sox_cert_type = schema_type_nn(&schema, "sox::SoxCert")?;
        let app = non_null(c.load_app()?)?;
        let scan_period = c.read_prop(&app, &slot(&app, "scanPeriod")?)?.as_int()? as i64;

        // add two components a, b under x
        let a = c.add(&x, &sox_cert_type, "a", &cert_values(0)?)?;
        let b = c.add(&x, &sox_cert_type, "b", &cert_values(0)?)?;

        // create link a.i -> b.i
        let link = link(&a, "i", &b, "i")?;
        c.link(&link)?;

        // change a.i, verify b.i modified
        t.verify_eq(&c.read_prop(&a, &slot(&a, "i")?)?, &Value::int(0xcafebabe_u32 as i32))?;
        t.verify_eq(&c.read_prop(&b, &slot(&b, "i")?)?, &Value::int(0xcafebabe_u32 as i32))?;
        c.write(&a, &slot(&a, "i")?, &Value::int(-37))?;
        sleep(scan_period * 2)?;
        t.verify_eq(&c.read_prop(&a, &slot(&a, "i")?)?, &Value::int(-37))?;
        t.verify_eq(&c.read_prop(&b, &slot(&b, "i")?)?, &Value::int(-37))?;

        // unlink a.i -> b.i, verify b.i defaults to zero
        c.unlink(&link)?;
        t.verify_eq(&c.read_prop(&b, &slot(&b, "i")?)?, &Value::int(0))?;

        // change a.i, verify b.i *not* modified
        c.write(&a, &slot(&a, "i")?, &Value::int(123456))?;
        sleep(scan_period * 2)?;
        t.verify_eq(&c.read_prop(&a, &slot(&a, "i")?)?, &Value::int(123456))?;
        t.verify_eq(&c.read_prop(&b, &slot(&b, "i")?)?, &Value::int(0))?;

        // delete components we created
        c.delete(&a)?;
        c.delete(&b)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn negative_sleep_throws() {
        assert_eq!(
            sleep(-2).unwrap_err().to_java_string(),
            "java.lang.IllegalArgumentException: timeout value is negative"
        );
        sleep(0).unwrap();
    }
}
