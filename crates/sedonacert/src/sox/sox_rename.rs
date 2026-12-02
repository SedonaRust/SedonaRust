//
// Copyright (c) 2009 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   22 Jun 09  Brian Frank  Creation
//

//! Port of `sedonacert.sox.SoxRename`: test that we can rename a component.

use super::sox::{buf, slot, SoxFields};
use crate::bundle::TestBody;
use crate::runner::Runner;
use crate::test::Test;
use crate::throwable::Result;

pub struct SoxRename;

impl TestBody<SoxFields> for SoxRename {
    fn name(&self) -> &'static str {
        "rename"
    }

    fn run(&mut self, t: &mut Test, runner: &mut Runner, bundle: &mut SoxFields) -> Result<()> {
        let c = runner.sox()?;
        let x = bundle.sox_cert_comp(runner)?;

        // verify name we used in SoxAdd
        t.verify_eq(&x.name(), &Some("soxcert".to_string()))?;

        // rename
        c.rename(&x, "brian")?;
        c.invoke(&x, &slot(&x, "name2buf")?, None)?;
        t.verify_eq(&c.read_prop(&x, &slot(&x, "buf")?)?, &buf(b"bri\0"))?;

        // cleanup
        c.rename(&x, "soxcert")?;
        Ok(())
    }
}
