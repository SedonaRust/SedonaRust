//
// Copyright (c) 2009 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   23 Jun 09  Brian Frank  Creation
//

//! Port of `sedonacert.sox.SoxQuery`: test that we can use the query request.

use super::sox::{at, len, schema_type, schema_type_nn, SoxFields};
use crate::bundle::TestBody;
use crate::runner::Runner;
use crate::test::Test;
use crate::throwable::{non_null, Result};

pub struct SoxQuery;

impl TestBody<SoxFields> for SoxQuery {
    fn name(&self) -> &'static str {
        "query"
    }

    fn run(&mut self, t: &mut Test, runner: &mut Runner, bundle: &mut SoxFields) -> Result<()> {
        let c = runner.sox()?;
        let _x = bundle.sox_cert_comp(runner)?;
        let schema = c.read_schema()?;

        // sox service
        let ids = c.query_service(&schema_type_nn(&schema, "sox::SoxService")?)?;
        t.verify_eq(&len(&ids), &1)?;
        let sox = at(&ids, 0)?;
        t.verify_eq(non_null(c.load(sox)?)?.type_().qname.as_str(), "sox::SoxService")?;

        // user service
        let ids = c.query_service(&schema_type_nn(&schema, "sys::UserService")?)?;
        t.verify_eq(&len(&ids), &1)?;
        let user = at(&ids, 0)?;
        t.verify_eq(non_null(c.load(user)?)?.type_().qname.as_str(), "sys::UserService")?;

        // all services
        let ids = c.query_service(&schema_type_nn(&schema, "sys::Service")?)?;
        t.verify(ids.len() >= 2)?;

        // verify SoxService and UserService found in list of all services
        let sox_found = ids.contains(&sox);
        let user_found = ids.contains(&user);
        t.verify(sox_found)?;
        t.verify(user_found)?;

        // bad services
        let ids = c.query_service(&non_null(schema_type(&schema, "sys::User")?)?)?;
        t.verify_eq(&len(&ids), &0)?;
        Ok(())
    }
}
