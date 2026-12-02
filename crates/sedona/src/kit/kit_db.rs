//! Port of `sedona.kit.KitDb`.
//!
//! The original is a set of static methods over `{sedona home}/kits`.  Here a `KitDb` is a
//! value holding that directory: [`KitDb::global`] is the one under the process-wide
//! Sedona home ([`crate::env::home`]), [`KitDb::new`] one under any other home.

use super::KitFile;
use crate::depend::Depend;
use crate::env;
use crate::manifest::KitManifest;
use crate::util::file_util;
use crate::util::java;
use crate::util::{Exception, Result, Version};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// KitDb manages the directory of kit versions on the local disk.  Each kit gets a
/// directory and each kit is stored in a file called "kitName-checksum-version.kit".
#[derive(Debug, Clone)]
pub struct KitDb {
    /// `{home}/kits`
    pub dir: PathBuf,
}

impl KitDb {
    /// The kit database of the process-wide Sedona home.
    pub fn global() -> &'static KitDb {
        static GLOBAL: OnceLock<KitDb> = OnceLock::new();
        GLOBAL.get_or_init(|| KitDb::new(env::home()))
    }

    /// The kit database under the given Sedona home.
    pub fn new(home: &Path) -> KitDb {
        KitDb { dir: home.join("kits") }
    }

    /// Compute the directory used to store the specified kit.
    pub fn to_dir(&self, kit_name: &str) -> PathBuf {
        file_util::child(&self.dir, kit_name)
    }

    /// Compute the filename for the kitName, checksum, version tuple.
    pub fn to_file(&self, kit_name: &str, checksum: i32, version: Option<&Version>) -> PathBuf {
        let version = version.map_or("null".to_string(), |v| v.to_string());
        file_util::child(&self.to_dir(kit_name), &format!("{}-{}-{}.kit", kit_name, java::int_to_hex_string(checksum), version))
    }

    /// Compute the filename from the manifest.
    pub fn to_file_for(&self, manifest: &KitManifest) -> PathBuf {
        self.to_file(&manifest.name, manifest.checksum, manifest.version.as_ref())
    }

    /// Return a list of all kits installed, in directory order.  (The original fails with
    /// a `NullPointerException` if the kits directory does not exist.)
    pub fn kits(&self) -> Result<Vec<String>> {
        let list = std::fs::read_dir(&self.dir).map_err(|_| Exception::bare("java.lang.NullPointerException"))?;
        let mut acc = Vec::new();
        for entry in list.flatten() {
            if entry.path().is_dir() {
                acc.push(entry.file_name().to_string_lossy().into_owned());
            }
        }
        Ok(acc)
    }

    /// List all the kit files available for the specified kit name, sorted by file name.
    /// If no kit versions are installed return an empty list.  A `.kit` file whose name
    /// is not `{name}-{checksum}-{version}.kit` is an error.
    pub fn list(&self, kit_name: &str) -> Result<Vec<KitFile>> {
        let files = match std::fs::read_dir(self.to_dir(kit_name)) {
            Ok(files) => files,
            Err(_) => return Ok(Vec::new()),
        };
        let mut kits = Vec::new();
        for entry in files.flatten() {
            let f = entry.path();
            if KitFile::is_kit_file(&f) {
                kits.push(KitFile::new(&f)?);
            }
        }
        kits.sort();
        Ok(kits)
    }

    /// Given a kit dependency, return every kit file which meets the dependency.  If no
    /// matches return an empty list.
    pub fn match_all(&self, depend: &Depend) -> Result<Vec<KitFile>> {
        let kits = self.list(depend.name())?;
        Ok(kits.into_iter().filter(|k| depend.match_(Some(&k.version), k.checksum)).collect())
    }

    /// Return the highest version available of the specified kit.
    pub fn match_best_named(&self, kit_name: &str) -> Result<Option<KitFile>> {
        self.match_best(&Depend::parse(&format!("{} 0+", kit_name))?)
    }

    /// Given a kit dependency, return the best match available which is the highest
    /// matching version.  If no matching kit versions are available return `None`.
    pub fn match_best(&self, depend: &Depend) -> Result<Option<KitFile>> {
        let kits = self.list(depend.name())?;
        let mut best = None;
        for kit in kits {
            if depend.match_(Some(&kit.version), kit.checksum) {
                best = KitFile::best(best, Some(kit));
            }
        }
        Ok(best)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `new File(dir, kitName)`: a kit name from an untrusted manifest cannot leave the
    /// kits directory.
    #[test]
    fn kit_paths_stay_in_db() {
        let db = KitDb::new(Path::new("/home"));
        assert_eq!(db.to_dir("sys"), Path::new("/home/kits/sys"));
        assert_eq!(db.to_dir("/etc"), Path::new("/home/kits/etc"));
        assert_eq!(db.to_file("/etc", 1, None), Path::new("/home/kits/etc/etc-1-null.kit"));
    }
}
