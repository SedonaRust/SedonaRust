//
// Copyright (c) 2009 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   23 Jun 09  Brian Frank  Creation
//

//! Port of `sedonacert.prov.Prov`: the bundle for provisioning tests.

use super::{prov_add_kit::ProvAddKit, prov_init::ProvInit, prov_restore::ProvRestore};
use crate::bundle::Bundle;
use crate::runner::Runner;
use std::path::PathBuf;

/// The fields of the bundle class: where `ProvInit` saves the device's original app and
/// image (which `ProvRestore` puts back), and where `ProvAddKit` saves the provisioned ones.
#[derive(Debug, Clone)]
pub struct ProvFields {
    pub init_sab: PathBuf,
    pub init_scode: PathBuf,
    pub add_sab: PathBuf,
    pub add_scode: PathBuf,
}

/// The `prov` bundle.
pub type Prov = Bundle<ProvFields>;

/// `new Prov(runner)`
pub fn new(runner: &Runner) -> Prov {
    let dir = &runner.test_dir;
    Bundle::new(
        "prov",
        vec![Box::new(ProvInit), Box::new(ProvAddKit::default()), Box::new(ProvRestore)],
        ProvFields {
            init_sab: dir.join("provInit.sab"),
            init_scode: dir.join("provInit.scode"),
            add_sab: dir.join("provAdd.sab"),
            add_scode: dir.join("provAdd.scode"),
        },
    )
}
