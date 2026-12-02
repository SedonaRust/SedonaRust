//
// Copyright (c) 2009 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   16 Jun 09  Brian Frank  Creation
//

//! Port of `sedonacert.sox.SoxLogin`: tests basic sox connectivity and login tests.

use super::sox::SoxFields;
use crate::bundle::TestBody;
use crate::runner::Runner;
use crate::test::Test;
use crate::throwable::{non_null, Result};
use sedona_sox::sox::SoxClient;

pub struct SoxLogin;

impl TestBody<SoxFields> for SoxLogin {
    fn name(&self) -> &'static str {
        "login"
    }

    fn run(&mut self, t: &mut Test, runner: &mut Runner, _bundle: &mut SoxFields) -> Result<()> {
        let sox = runner.sox()?;
        let username = non_null(runner.username.clone())?;

        // try valid username, bad password
        let c = SoxClient::new(sox.socket.clone(), sox.addr, sox.port, &username, "__bad__");
        match c.connect() {
            Ok(()) => return Err(Test::fail_msg("Login with bad password")),
            Err(sedona_sox::Error::Dasp(_)) => t.verify(true)?,
            Err(e) => return Err(e.into()),
        }

        // try bad username
        let c = SoxClient::new(sox.socket.clone(), sox.addr, sox.port, "__bad__", "");
        match c.connect() {
            Ok(()) => return Err(Test::fail_msg("Login with bad user")),
            Err(sedona_sox::Error::Dasp(_)) => t.verify(true)?,
            Err(e) => return Err(e.into()),
        }
        Ok(())
    }
}
