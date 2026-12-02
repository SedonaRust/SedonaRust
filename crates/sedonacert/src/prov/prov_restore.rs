//
// Copyright 2009 Tridium, Inc. All Rights Reserved.
//

//! Port of `sedonacert.prov.ProvRestore` (Matthew Giannini, Dec 8, 2009): restore the app
//! and scode that were backed up by ProvInit.

use super::prov::ProvFields;
use super::prov_add_kit::CERT_NAME;
use super::prov_test::provision;
use crate::bundle::TestBody;
use crate::runner::Runner;
use crate::test::Test;
use crate::throwable::{non_null, Result};
use sedona::offline::OfflineApp;

pub struct ProvRestore;

impl TestBody<ProvFields> for ProvRestore {
    fn name(&self) -> &'static str {
        "restore"
    }

    fn run(&mut self, t: &mut Test, runner: &mut Runner, prov: &mut ProvFields) -> Result<()> {
        provision(runner, &prov.init_sab, &prov.init_scode)?;

        let orig_app = OfflineApp::decode_app_binary_file(&prov.init_sab)?;
        let c = runner.sox()?;
        let running_schema = non_null(runner.schema.clone())?;
        t.verify_eq(orig_app.schema.key(), running_schema.key())?;

        let app = non_null(c.load_app()?)?;
        t.verify(app.child(CERT_NAME)?.is_none())?;
        t.verify(app.child("soxcert")?.is_none())?; // deleted by ProvInit
        Ok(())
    }
}
