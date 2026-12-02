//
// Copyright 2009 Tridium, Inc. All Rights Reserved.
//

//! Port of `sedonacert.prov.ProvInit` (Matthew Giannini, Dec 4, 2009): remove the
//! `soxcert` component the sox bundle added, save the app, and back up the device's app and
//! image for the other provisioning tests.

use super::prov::ProvFields;
use super::prov_test::{get_app, get_scode};
use crate::bundle::TestBody;
use crate::runner::Runner;
use crate::sox::sox::slot;
use crate::test::Test;
use crate::throwable::{non_null, Result};
use sedona::offline::OfflineApp;

pub struct ProvInit;

impl TestBody<ProvFields> for ProvInit {
    fn name(&self) -> &'static str {
        "init"
    }

    fn run(&mut self, t: &mut Test, runner: &mut Runner, prov: &mut ProvFields) -> Result<()> {
        let c = runner.sox()?;
        let app = non_null(c.load_app()?)?;
        let sox_cert = match app.child("soxcert")? {
            Some(s) => s,
            None => return Err(Test::fail_msg("Could not get soxcert component")),
        };

        // remove soxcert component that sox bundle added and save
        c.delete(&sox_cert)?;
        c.invoke(&app, &slot(&app, "save")?, None)?;

        // save off the current app and scode state to the bundle
        // so that other tests can restore it.
        get_app(runner, &prov.init_sab)?;
        get_scode(runner, &prov.init_scode)?;

        // sanity check the saved app
        let a = OfflineApp::decode_app(&prov.init_sab)?;
        t.verify_eq(a.schema.key(), c.read_schema()?.key())?;

        // initial app cannot have soxcert kit installed
        if a.schema.kit_named("soxcert").is_some() {
            return Err(Test::fail_msg("soxcert kit cannot be installed by default"));
        }
        Ok(())
    }
}
