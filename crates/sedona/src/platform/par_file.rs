//! Port of `sedona.platform.ParFile`.

use super::PlatformManifest;
use crate::util::zip::{ZipEntry, ZipFile};
use crate::xml::{XException, XParser};
use crate::util::Result;
use std::path::Path;

/// ParFile models a Platform ARchive: a zip file with a `platformManifest.xml` entry.
/// (The original extends `java.util.zip.ZipFile`; here it wraps one.)
#[derive(Debug, Clone)]
pub struct ParFile {
    zip: ZipFile,
}

impl ParFile {
    pub fn open(file: &Path) -> Result<ParFile> {
        Ok(ParFile { zip: ZipFile::open(file)? })
    }

    /// A PAR held in memory; `name` is used in error locations.
    pub fn from_bytes(name: &str, data: Vec<u8>) -> Result<ParFile> {
        Ok(ParFile { zip: ZipFile::from_bytes(name, data)? })
    }

    /// The underlying zip file.
    pub fn zip(&self) -> &ZipFile {
        &self.zip
    }

    /// `ZipFile.getName()`
    pub fn name(&self) -> &str {
        self.zip.name()
    }

    /// `ZipFile.entries()`
    pub fn entries(&self) -> &[ZipEntry] {
        self.zip.entries()
    }

    /// Get the Platform manifest, or `None` if none.  As in the original, a manifest that
    /// cannot be read or decoded is reported on standard error and is `None` too.
    pub fn get_platform_manifest(&self) -> Option<PlatformManifest> {
        let decode = || -> std::result::Result<Option<PlatformManifest>, XException> {
            let entry = match self.zip.read_entry("platformManifest.xml")? {
                Some(entry) => entry,
                None => return Ok(None),
            };
            Ok(Some(PlatformManifest::decode_xml(&XParser::from_bytes(self.name(), entry).parse()?)?))
        };
        match decode() {
            Ok(m) => m,
            Err(e) => {
                eprintln!("{}", e.to_java_string());
                None
            }
        }
    }
}
