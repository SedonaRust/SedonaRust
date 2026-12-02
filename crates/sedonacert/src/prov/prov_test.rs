//
// Copyright 2009 Tridium, Inc. All Rights Reserved.
//

//! Port of `sedonacert.prov.ProvTest` (Matthew Giannini, Dec 4, 2009): the base class of
//! the provisioning tests, here a set of functions taking the runner.

use crate::runner::Runner;
use crate::test::Test;
use crate::throwable::{non_null, Result, Throwable};
use sedona::util::text_util;
use sedona::xml::XElem;
use sedona::{Depend, Schema};
use sedona_sox::java::JavaProperties;
use sedona_sox::sox::sox_file;
use sedonac::compiler::Compiler;
use std::path::Path;

/// `runner.sox.<method>(...)` in this class: a `null` `sox` gives the JDK 21 helpful
/// `NullPointerException` (see [`Runner::sox_for`]).
fn sox_for(runner: &Runner, method: &str) -> Result<sedona_sox::sox::SoxClient> {
    runner.sox_for(method, "this.runner.sox")
}

const RENAME_FILE: &str = "sedona.sox.SoxClient.renameFile(String, String)";
const GET_FILE: &str =
    "sedona.sox.SoxClient.getFile(String, sedona.sox.SoxFile, java.util.Properties, sedona.sox.ISoxComm$TransferListener)";
const PUT_FILE: &str =
    "sedona.sox.SoxClient.putFile(String, sedona.sox.SoxFile, java.util.Properties, sedona.sox.ISoxComm$TransferListener)";

/// `provision(appSab, scodeBin)`: stage the app and image on the device and restart it.
pub fn provision(runner: &mut Runner, app_sab: &Path, scode_bin: &Path) -> Result<()> {
    put_file(runner, app_sab, "app.sab.writing")?;
    put_file(runner, scode_bin, "kits.scode.writing")?;
    sox_for(runner, RENAME_FILE)?.rename_file("app.sab.writing", "app.sab.stage")?;
    sox_for(runner, RENAME_FILE)?.rename_file("kits.scode.writing", "kits.scode.stage")?;
    if !runner.restart() {
        return Err(Test::fail_msg("could not restart device"));
    }
    Ok(())
}

/// `getApp(saveFile)`: read the device's `app.sab` into the file.
pub fn get_app(runner: &Runner, save_file: &Path) -> Result<JavaProperties> {
    Ok(sox_for(runner, GET_FILE)?.get_file("app.sab", sox_file::make(save_file), None, None)?)
}

/// `getScode(saveFile)`: read the device's `kits.scode` into the file.
pub fn get_scode(runner: &Runner, save_file: &Path) -> Result<JavaProperties> {
    Ok(sox_for(runner, GET_FILE)?.get_file("kits.scode", sox_file::make(save_file), None, None)?)
}

/// `putFile(toPut, name)`: write the file to the device as `name`.
pub fn put_file(runner: &Runner, to_put: &Path, name: &str) -> Result<JavaProperties> {
    Ok(sox_for(runner, PUT_FILE)?.put_file(name, sox_file::make(to_put), None, None)?)
}

/// `compile(src)`: run the compiler on the file (its output goes to standard output).
pub fn compile(src: &Path) -> Result<()> {
    let mut c = Compiler::new();
    c.compile(src)?;
    Ok(())
}

/// `makeScode(schema, out, compile)`: write an scode manifest for the kits of `schema` and
/// the runner's platform, preferring the kit versions installed on the device, and compile
/// it when asked.
pub fn make_scode(runner: &Runner, schema: &Schema, out: &Path, compile_it: bool) -> Result<()> {
    let plat = non_null(runner.platform.as_ref())?;

    let mut root = XElem::new("sedonaCode");
    root.add_attr("name", "addKit-cert")
        .add_attr("endian", non_null(plat.endian.as_deref())?)
        .add_attr("armDouble", &plat.arm_double.to_string())
        .add_attr("blockSize", &plat.block_size.to_string())
        .add_attr("refSize", &plat.ref_size.to_string())
        .add_attr("main", "sys::Sys.main")
        .add_attr("debug", &plat.debug.to_string())
        .add_attr("test", &plat.test.to_string());

    let device_kits = &non_null(runner.version.as_ref())?.kits;
    let schema_kits = schema.kits();

    for kit in &schema_kits {
        let name = &kit.name;
        let checksum = format!("0x{}", text_util::int_to_hex_string(kit.checksum));
        let mut version = kit.manifest.version.as_ref().map(|v| v.to_string());
        for dk in device_kits {
            // prefer the version on the device to the one determined locally.
            if &dk.name == name {
                version = Some(dk.version.to_string());
                if dk.checksum != kit.checksum {
                    return Err(Throwable::illegal_state(&format!(
                        "checksum mismatch for {}: {} <> {}",
                        name, dk.checksum, kit.checksum
                    )));
                }
                break;
            }
        }
        let version = version.unwrap_or_else(|| "null".to_string());
        let d = Depend::parse(&format!("{} {}=, {}", name, version, checksum))?;
        let mut depend = XElem::new("depend");
        depend.add_attr("on", &d.to_string());
        root.add_content(depend);
    }

    root.write_file(out)?;
    if compile_it {
        compile(out)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn null_sox_messages() {
        let r = Runner::new();
        assert_eq!(
            put_file(&r, Path::new("x.sab"), "app.sab.writing").unwrap_err().to_java_string(),
            "java.lang.NullPointerException: Cannot invoke \"sedona.sox.SoxClient.putFile(String, sedona.sox.SoxFile, \
             java.util.Properties, sedona.sox.ISoxComm$TransferListener)\" because \"this.runner.sox\" is null"
        );
        assert_eq!(
            get_app(&r, Path::new("x.sab")).unwrap_err().to_java_string(),
            "java.lang.NullPointerException: Cannot invoke \"sedona.sox.SoxClient.getFile(String, sedona.sox.SoxFile, \
             java.util.Properties, sedona.sox.ISoxComm$TransferListener)\" because \"this.runner.sox\" is null"
        );
    }
}
