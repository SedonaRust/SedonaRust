//
// Copyright 2009 Tridium, Inc. All Rights Reserved.
//

//! Port of `sedonacert.prov.ProvAddKit` (Matthew Giannini, Dec 4, 2009): test that we can
//! provision the device to run an app with a new kit.

use super::prov::ProvFields;
use super::prov_test::{compile, get_app, get_scode, make_scode, provision};
use crate::bundle::TestBody;
use crate::runner::Runner;
use crate::sox::sox::slot;
use crate::test::Test;
use crate::throwable::{non_null, Result};
use sedona::kit::KitDb;
use sedona::offline::{OfflineApp, OfflineComponent};
use sedona::util::{file_util, text_util};
use sedona::xml::{XElem, XParser};
use sedona::{Component, Schema, Value};
use std::path::{Path, PathBuf};

pub const CERT_NAME: &str = "cert";

#[derive(Default)]
pub struct ProvAddKit {
    add_sax: PathBuf,
    add_sab: PathBuf,
    add_scode_xml: PathBuf,
    add_scode_bin: PathBuf,
    schema: Option<Schema>,
    int_val: Option<Value>,
}

impl TestBody<ProvFields> for ProvAddKit {
    fn name(&self) -> &'static str {
        "addKit"
    }

    fn run(&mut self, t: &mut Test, runner: &mut Runner, prov: &mut ProvFields) -> Result<()> {
        self.init(runner);
        self.create_add_sab(t, runner, prov)?;
        let schema = non_null(self.schema.clone())?;
        make_scode(runner, &schema, &self.add_scode_xml, true)?;
        provision(runner, &self.add_sab, &self.add_scode_bin)?;

        // now get the running app and scode. Verify the schema
        get_app(runner, &prov.add_sab)?;
        get_scode(runner, &prov.add_scode)?;
        let saved_app = OfflineApp::decode_app_binary_file(&prov.add_sab)?;
        t.verify_eq(saved_app.schema.key(), schema.key())?;

        // verify the cert component
        let c = runner.sox()?;
        let app = non_null(c.load_app()?)?;
        let cert = app.child(CERT_NAME)?;
        t.verify(cert.is_some())?;
        let cert = non_null(cert)?;
        t.verify_eq(&c.read_prop(&cert, &slot(&cert, "certInt")?)?, &non_null(self.int_val.clone())?)?;
        Ok(())
    }
}

impl ProvAddKit {
    fn init(&mut self, runner: &Runner) {
        self.add_sax = runner.test_dir.join("addKit.sax");
        self.add_sab = runner.test_dir.join("addKit.sab");
        self.add_scode_xml = runner.test_dir.join("addKit.xml");
        self.add_scode_bin = runner.test_dir.join("addKit.scode");
    }

    fn create_add_sab(&mut self, t: &mut Test, runner: &Runner, prov: &ProvFields) -> Result<()> {
        // convert initSab to sax
        compile(&prov.init_sab)?;

        // add soxcert kit
        let mut root = XParser::from_file(&get_sax(runner, &prov.init_sab))?.parse()?;
        let cert_kit = match KitDb::global().match_best_named("soxcert")? {
            Some(k) => k,
            None => return Err(Test::fail_msg("soxcert kit not in the kit database")),
        };
        let mut kit = XElem::new("kit");
        kit.add_attr("name", &cert_kit.name).add_attr("checksum", &text_util::int_to_hex_string(cert_kit.checksum));
        non_null(root.elem_mut("schema"))?.add_content(kit);

        // re-load app with new schema and add CertComp component
        let mut add_app = OfflineApp::decode_app_xml(&root)?;
        t.verify(add_app.schema.kit_named("soxcert").is_some())?;
        let schema = add_app.schema.clone();
        self.schema = Some(schema.clone());

        let cert_type = non_null(schema.type_named("soxcert::CertComp")?)?;
        let mut cert_comp = OfflineComponent::with_name(cert_type, CERT_NAME)?;
        let int_val = Value::int(cert_kit.checksum);
        self.int_val = Some(int_val.clone());
        let cert_int = non_null(cert_comp.slot("certInt"))?;
        cert_comp.set(&cert_int, Some(int_val))?;

        let root_comp = add_app.root();
        add_app.add(root_comp, cert_comp)?;
        add_app.assign_ids();
        add_app.encode_app_binary_file(&self.add_sab)?;
        Ok(())
    }
}

/// `getSax(sab)`: the `.sax` file the compiler converts `sab` to (in the test directory).
fn get_sax(runner: &Runner, sab: &Path) -> PathBuf {
    let name = sab.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    runner.test_dir.join(format!("{}.sax", file_util::get_base(&name)))
}
