//! Port of `sedona.manifest.ManifestDb`.
//!
//! The original is a set of static methods over `{sedona home}/manifests` with a static
//! cache.  Here a `ManifestDb` is a value: [`ManifestDb::global`] is the one under the
//! process-wide Sedona home ([`crate::env::home`]), [`ManifestDb::new`] one under any
//! other home (with its own kit database, properties and caches).  Manifests are handed
//! out as `Arc<KitManifest>`; the database is `Send + Sync`.
//!
//! The database also holds the cache of loaded schemas (the original's static
//! `Schema.cache`), so that schemas loaded through different databases stay apart.

use super::KitManifest;
use crate::depend::Depend;
use crate::env::{self, Env};
use crate::kit::KitDb;
use crate::kit_part::KitPart;
use crate::schema::Schema;
use crate::util::file_util;
use crate::util::log::Log;
use crate::util::sedonadev::download;
use crate::util::zip::ZipFile;
use crate::util::{Exception, Result};
use crate::xml::{XParser, XWriter};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

/// The original's `ManifestDb.log`.
pub fn log() -> &'static Log {
    static LOG: OnceLock<Log> = OnceLock::new();
    LOG.get_or_init(|| Log::new("manifestdb"))
}

/// ManifestDb manages the cache of kit manifests on disk under the
/// `{sedona_home}/manifests` directory.  Each kit gets a directory and each manifest is
/// stored in a file called "kitName-checksum.xml".
pub struct ManifestDb {
    /// `{home}/manifests`
    pub dir: PathBuf,
    kit_db: KitDb,
    /// The environment whose properties configure downloads.
    env: EnvSource,
    cache: Mutex<HashMap<String, Arc<KitManifest>>>,
    schemas: Mutex<HashMap<String, Schema>>,
    /// Serialises `load` (the original synchronizes on the cache).
    load_lock: Mutex<()>,
}

enum EnvSource {
    /// The process-wide environment.
    Global,
    /// The environment of another Sedona home.
    Loaded(Box<Env>),
    /// A home without `lib/sedona.properties`: nothing is configured, so nothing is
    /// downloaded.
    None,
}

/// A KitPart plus its file in the manifest db.
struct Info {
    name: String,
    checksum: i32,
    key: String,
    file: PathBuf,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl ManifestDb {
    /// The manifest database of the process-wide Sedona home.
    pub fn global() -> &'static ManifestDb {
        static GLOBAL: OnceLock<ManifestDb> = OnceLock::new();
        GLOBAL.get_or_init(|| ManifestDb::make(env::home(), EnvSource::Global))
    }

    /// The manifest database under the given Sedona home.  Its `lib/sedona.properties`
    /// (if any) is read for the download settings.
    pub fn new(home: &Path) -> ManifestDb {
        let env = if home.join("lib").join("sedona.properties").is_file() {
            EnvSource::Loaded(Box::new(Env::load(home)))
        } else {
            EnvSource::None
        };
        ManifestDb::make(home, env)
    }

    fn make(home: &Path, env: EnvSource) -> ManifestDb {
        ManifestDb {
            dir: home.join("manifests"),
            kit_db: KitDb::new(home),
            env,
            cache: Mutex::new(HashMap::new()),
            schemas: Mutex::new(HashMap::new()),
            load_lock: Mutex::new(()),
        }
    }

    /// The kit database of the same Sedona home.
    pub fn kit_db(&self) -> &KitDb {
        &self.kit_db
    }

    fn info(&self, name: &str, checksum: i32) -> Info {
        let key = KitPart::new(name, checksum).key;
        Info { name: name.to_string(), checksum, file: file_util::child(&self.dir, &format!("{}/{}.xml", name, key)), key }
    }

    pub(crate) fn cached_schema(&self, key: &str) -> Option<Schema> {
        lock(&self.schemas).get(key).cloned()
    }

    pub(crate) fn cache_schema(&self, key: &str, schema: &Schema) {
        lock(&self.schemas).insert(key.to_string(), schema.clone());
    }

    /// Load the manifest for the local kit zip file or return `None` if kit is not found.
    pub fn load_for_local_kit(&self, name: &str) -> Result<Option<Arc<KitManifest>>> {
        // first check cache for special "kit-local" key
        if let Some(km) = lock(&self.cache).get(&to_local_key(name)) {
            return Ok(Some(km.clone()));
        }

        // attempt to load from kit using -1 wildcard checksum
        self.load_from_local_kit(self.info(name, -1))
    }

    /// Lookup the manifest for the specified kit part using the algorithm:
    ///
    /// 1. If already loaded, return cached manifest
    /// 2. If found, load from `{home}/manifests/kit/{kitName}-{checksum}.xml`
    /// 3. If `/kits/{kitName}-xxx.kit` has matching checksum, then copy to manifest
    ///    database and load that.
    /// 4. If not locally available, attempt to download from a sedonadev.org website and
    ///    save it to the local manifest database.
    /// 5. Return `None`
    pub fn load(&self, part: &KitPart) -> Result<Option<Arc<KitManifest>>> {
        let _guard = lock(&self.load_lock);

        // build name/checksum key
        let info = self.info(&part.name, part.checksum);

        // check local cache
        if let Some(km) = lock(&self.cache).get(&info.key) {
            return Ok(Some(km.clone()));
        }

        // check local manifest database
        if let Some(km) = self.load_from_db(&info)? {
            return Ok(Some(km));
        }

        // check manifest in local kit file
        if let Some(km) = self.load_from_local_kit(info)? {
            return Ok(Some(km));
        }

        // check sedonadev.org websites
        let fetched = match &self.env {
            EnvSource::Global => download::fetch_manifest_xml_in(Env::global(), &part.key)?,
            EnvSource::Loaded(env) => download::fetch_manifest_xml_in(env, &part.key)?,
            EnvSource::None => None,
        };
        if let Some(xml) = fetched {
            let km = KitManifest::from_xml(&xml)?;
            self.save(&km);
            return Ok(Some(Arc::new(km)));
        }

        // no dice
        Ok(None)
    }

    /// Attempt to load manifest from local manifest database.
    fn load_from_db(&self, info: &Info) -> Result<Option<Arc<KitManifest>>> {
        // check if db file exists
        if !info.file.exists() {
            return Ok(None);
        }
        log().debug(&format!("ManifestDb: Load [{}]", info.file.display()));

        // parse into memory
        let mut km = KitManifest::new(&info.name);
        km.decode_xml(&XParser::from_file(&info.file)?.parse()?)?;
        if km.checksum != info.checksum {
            return Err(Exception::exception(format!("Mismatched checksum: {}", info.file.display())));
        }

        // store in cache and return
        let km = Arc::new(km);
        lock(&self.cache).insert(info.key.clone(), km.clone());
        Ok(Some(km))
    }

    /// Attempt to load manifest from kit zip file.
    fn load_from_local_kit(&self, mut info: Info) -> Result<Option<Arc<KitManifest>>> {
        // check if kit exists, or if checksum is wildcard
        // then find the highest version available
        let kit_file = if info.checksum == -1 {
            self.kit_db.match_best_named(&info.name)?
        } else {
            self.kit_db.match_best(&Depend::make_checksum(&info.name, info.checksum))?
        };
        let kit_file = match kit_file {
            Some(kit_file) => kit_file,
            None => return Ok(None),
        };

        // decode manifest found in zip
        let zip = ZipFile::open(&kit_file.file)?;
        let mut km = KitManifest::new(&info.name);
        let entry = zip.read_entry("manifest.xml")?.ok_or_else(|| {
            Exception::exception(format!("Missing 'manifest.xml' manifest in {}", info.file.display()))
        })?;
        km.decode_xml(&XParser::from_bytes(&kit_file.to_string(), entry).parse()?)?;

        // if info has -1 wildcard checksum, then
        // recreate an info we know will match
        if info.checksum == -1 {
            info = self.info(&info.name, km.checksum);
        }

        // if not a matching checksum, then bail
        if km.checksum != info.checksum {
            log().debug(&format!("Local kit not match [{}]", kit_file));
            return Ok(None);
        }

        // we have a matching checksum
        log().debug(&format!("Local kit is match [{}]", kit_file));

        // store in cache under explicit checksum, store as local key,
        // save back to manifest db, and return
        let km = Arc::new(km);
        {
            let mut cache = lock(&self.cache);
            cache.insert(info.key.clone(), km.clone());
            cache.insert(to_local_key(&info.name), km.clone());
        }

        // save back if not already in local db
        if !info.file.exists() {
            self.save(&km);
        }

        Ok(Some(km))
    }

    /// List the name of all the kits installed into the local manifest database.  This
    /// method just scans the file system directories, it does not attempt to open the
    /// manifests themselves.  Returns the list of installed kits by name (in directory
    /// order), or an empty list if the sedona manifests home directory does not exist.
    pub fn list_installed_kits(&self) -> Vec<String> {
        let dirs = match std::fs::read_dir(&self.dir) {
            Ok(dirs) => dirs,
            Err(_) => return Vec::new(),
        };
        dirs.flatten().filter(|d| d.path().is_dir()).map(|d| d.file_name().to_string_lossy().into_owned()).collect()
    }

    /// Given a kit name, return all the checksum manifests installed in the local manifest
    /// database.  This method just scans the file system, it does not attempt to open the
    /// manifests themselves.  Returns the list of installed KitParts (in directory order),
    /// or an empty list if the kit's directory does not exist.
    pub fn list_installed_parts(&self, kit: &str) -> Vec<KitPart> {
        let files = match std::fs::read_dir(file_util::child(&self.dir, kit)) {
            Ok(files) => files,
            Err(_) => return Vec::new(),
        };
        let mut acc = Vec::new();
        for f in files.flatten() {
            let n = f.file_name().to_string_lossy().into_owned();
            if !(n.starts_with(kit) && n.ends_with(".xml")) {
                continue;
            }
            if let Ok(part) = KitPart::parse(&n[..n.len() - 4]) {
                acc.push(part);
            }
        }
        acc
    }

    /// Given a kit name/checksum pair, get the file on the local file system which should
    /// store the manifest XML.
    pub fn to_file(&self, kit: &KitPart) -> PathBuf {
        file_util::child(&self.dir, &format!("{}/{}.xml", kit.name, kit))
    }

    /// Save a kit back to the local manifest database.  This method will not fail but
    /// returns true on success and false on failure (which is logged).
    pub fn save(&self, km: &KitManifest) -> bool {
        let info = self.info(&km.name, km.checksum);
        let result = (|| -> Result<()> {
            if let Some(parent) = info.file.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let mut out = XWriter::to_file(&info.file)?;
            log().debug(&format!("Save [{}]", info.file.display()));
            let encoded = km.encode_xml(&mut out);
            let closed = out.close();
            encoded?;
            closed?;
            Ok(())
        })();
        match result {
            Ok(()) => true,
            Err(e) => {
                log().error_ex(
                    &format!("ManifestDb: Cannot save manifest back to disk [{}]", info.file.display()),
                    &e.to_java_string(),
                );
                false
            }
        }
    }
}

fn to_local_key(kit_name: &str) -> String {
    format!("{}-local", kit_name)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `new File(dir, name + File.separator + key + ".xml")`: a kit name from an untrusted
    /// schema cannot leave the manifests directory.
    #[test]
    fn manifest_paths_stay_in_db() {
        let home = std::env::temp_dir().join(format!("sedona-manifest-db-{}", std::process::id()));
        let db = ManifestDb::new(&home);
        let dir = home.join("manifests");
        assert_eq!(db.info("/etc", 0x12).file, dir.join("etc/etc-00000012.xml"));
        assert_eq!(db.to_file(&KitPart::new("/etc", 0x12)), dir.join("etc/etc-00000012.xml"));
        assert!(db.list_installed_parts("/").is_empty());
    }
}
