//! Port of `sedona.platform.PlatformDb`.
//!
//! The original is a singleton over `{sedona home}/platforms/db`.  Here a `PlatformDb` is
//! a value: [`PlatformDb::db`] is the one under the process-wide Sedona home,
//! [`PlatformDb::new`] one under any other home.
//!
//! Operations that throw `PlatformDbException` in the original return an
//! [`Exception`] of class `sedona.platform.PlatformDbException`; where the original wraps
//! a cause, the message is the cause's `toString()` (as `Throwable(Throwable)` does).

use super::{ParFile, PlatformManifest};
use crate::env::{self, Env};
use crate::facets::Facets;
use crate::util::file_util;
use crate::util::java;
use crate::util::sedonadev::download;
use crate::util::text_util;
use crate::util::zip::{ZipInputStream, ZipOutputStream};
use crate::util::{Exception, Result};
use crate::xml::{XElem, XException, XLocation, XParser, XWriter};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

const MANIFEST_NAME: &str = "platformManifest.xml";
const PAR_DIR_NAME: &str = ".par";
const PLATFORM_DB_EXCEPTION: &str = "sedona.platform.PlatformDbException";

/// `new PlatformDbException(message)`
fn db_err(msg: impl Into<String>) -> Exception {
    Exception::new(PLATFORM_DB_EXCEPTION, msg)
}

/// `new PlatformDbException(cause)`
fn wrap(cause: Exception) -> Exception {
    if cause.class == PLATFORM_DB_EXCEPTION {
        return cause;
    }
    db_err(cause.to_java_string())
}

fn file_name(file: &Path) -> String {
    file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// PlatformDb manages the directory of platform archives.
#[derive(Debug, Clone)]
pub struct PlatformDb {
    /// `{home}/platforms/db`
    pub db_dir: PathBuf,
    /// Whether downloads consult the process-wide environment's properties.
    global: bool,
}

/// Represents an SVM stored in the database.  See [`PlatformDb::get_vm`].
#[derive(Debug, Clone)]
pub struct DbVm {
    platform_id: String,
    svm: PathBuf,
}

impl DbVm {
    /// The platform id corresponding to this SVM.
    pub fn id(&self) -> &str {
        &self.platform_id
    }

    /// The name of the SVM file.
    pub fn name(&self) -> String {
        file_name(&self.svm)
    }

    /// Copy the SVM from the database to the given destination directory, which must
    /// exist.  Returns the file that was created in `dest_dir` for the SVM.
    pub fn copy_to(&self, dest_dir: &Path) -> Result<PathBuf> {
        let out_svm = dest_dir.join(self.name());
        file_util::copy_file(&self.svm, &out_svm)?;
        Ok(out_svm)
    }
}

struct PlatformMatch {
    manifest: PathBuf,
    match_id: String,
}

impl PlatformDb {
    /// Get the platform database instance of the process-wide Sedona home.
    pub fn db() -> &'static PlatformDb {
        static INSTANCE: OnceLock<PlatformDb> = OnceLock::new();
        INSTANCE.get_or_init(|| PlatformDb::make(env::home(), true))
    }

    /// The platform database under the given Sedona home.  It never downloads.
    pub fn new(home: &Path) -> PlatformDb {
        PlatformDb::make(home, false)
    }

    fn make(home: &Path, global: bool) -> PlatformDb {
        let db_dir = home.join("platforms").join("db");
        // Make sure database root directory exists
        if !db_dir.exists() {
            let _ = std::fs::create_dir_all(&db_dir);
        }
        PlatformDb { db_dir, global }
    }

    ////////////////////////////////////////////////////////////////
    // Install
    ////////////////////////////////////////////////////////////////

    /// Convenience to install a platform into the database when only the platform manifest
    /// is available.  Any platform matching the one specified by the given platform
    /// manifest will be deleted prior to installation.
    pub fn install_manifest(&self, platform_manifest: &PlatformManifest) -> Result<()> {
        self.do_install_manifest(platform_manifest).map_err(wrap)
    }

    fn do_install_manifest(&self, platform_manifest: &PlatformManifest) -> Result<()> {
        PlatformManifest::validate(Some(platform_manifest))?;
        let install_dir = self.init_install(platform_manifest)?;
        self.write_manifest(&install_dir, platform_manifest)
    }

    fn write_manifest(&self, install_dir: &Path, manifest: &PlatformManifest) -> Result<()> {
        let mut xout = XWriter::to_file(&install_dir.join(MANIFEST_NAME))?;
        let encoded = manifest.encode_xml(&mut xout);
        let closed = xout.close();
        encoded?;
        closed?;
        Ok(())
    }

    /// Installs the given PAR file into the local platform database.  If the PAR is
    /// already present in the platform database, it is deleted before being re-installed.
    pub fn install_par(&self, par: &ParFile) -> Result<()> {
        let manifest = par.get_platform_manifest();
        let install = || -> Result<()> {
            PlatformManifest::validate(manifest.as_ref())?;
            let install_dir = match &manifest {
                Some(manifest) => self.init_install(manifest)?,
                None => return Err(Exception::exception("null manifest")),
            };
            for entry in par.entries() {
                let bytes = par.zip().read(entry)?;
                write_entry(&install_dir, &entry.name, &bytes)?;
            }
            Ok(())
        };
        install().map_err(wrap)
    }

    /// Install a PAR file from the bytes of a zip, read sequentially the way a
    /// `ZipInputStream` is.  No files get installed unless the zip contains a valid
    /// platform manifest.  If the PAR already exists in the database, then it is deleted
    /// and re-installed.
    pub fn install_zip(&self, zip: &[u8]) -> Result<()> {
        self.do_install_zip(zip).map_err(wrap)
    }

    fn do_install_zip(&self, zip: &[u8]) -> Result<()> {
        // Cache the entire zip file in memory - whoa baby!
        let mut todo: Vec<(String, Vec<u8>)> = Vec::new();
        let mut manifest = None;
        let mut zin = ZipInputStream::new(zip);
        while let Some((entry, content)) = zin.next_entry()? {
            let name = entry.name;
            if name.starts_with(&format!("/{}", MANIFEST_NAME)) || name.starts_with(MANIFEST_NAME) {
                manifest = Some(PlatformManifest::decode_xml(&XParser::from_bytes(&name, content).parse()?)?);
                continue;
            }
            todo.push((name, content));
        }

        PlatformManifest::validate(manifest.as_ref())?;
        let manifest = manifest.ok_or_else(|| Exception::exception("null manifest"))?;
        let install_dir = self.init_install(&manifest)?;

        // write manifest
        self.write_manifest(&install_dir, &manifest)?;

        // write others
        for (name, content) in &todo {
            write_entry(&install_dir, name, content)?;
        }
        Ok(())
    }

    /// Cleans and makes the target directory for the PAR file and returns the installation
    /// directory.
    fn init_install(&self, manifest: &PlatformManifest) -> Result<PathBuf> {
        let install_dir = self.to_par_location(manifest.id.as_deref().unwrap_or(""));
        file_util::delete(&install_dir, None)?;
        file_util::mkdir(&install_dir, None)?;
        Ok(install_dir)
    }

    ////////////////////////////////////////////////////////////////
    // Extract
    ////////////////////////////////////////////////////////////////

    /// Extract all PAR file contents for the given platform id to the given destination
    /// directory.  The destination directory will be created, if necessary.
    pub fn extract(&self, platform_id: &str, dest_dir: &Path) -> Result<()> {
        let db_par = self.to_par_location(platform_id);
        if !db_par.exists() {
            return Err(db_err(format!("'{}' is not in the database", platform_id)));
        }
        file_util::copy_dir(&db_par, dest_dir, None).map_err(wrap)
    }

    /// Extract all PAR file contents for the given platform id to the given file.  The
    /// file will be written as a zipped par file.  All directories will be created if they
    /// don't exist.
    pub fn extract_par(&self, platform_id: &str, par_file: &Path) -> Result<()> {
        let db_par = self.to_par_location(platform_id);
        if !db_par.exists() {
            return Err(db_err(format!("'{}' is not in the database", platform_id)));
        }
        let extract = || -> Result<()> {
            // FileUtil.mkdir(parFile.getParentFile(), null): a bare file name (or "/") has
            // no parent, and mkdir's dir.exists() throws
            match par_file.parent() {
                Some(parent) if !parent.as_os_str().is_empty() => file_util::mkdir(parent, None)?,
                _ => {
                    return Err(Exception::new(
                        "java.lang.NullPointerException",
                        "Cannot invoke \"java.io.File.exists()\" because \"<parameter1>\" is null",
                    ))
                }
            }
            // new ZipOutputStream(new FileOutputStream(parFile)) comes first, and the
            // finally's zip.close() writes the entries zipped before a failure
            let mut out = crate::util::create_output(par_file)?;
            let mut zip = ZipOutputStream::new();
            let zipped = zip_dir(&mut zip, &db_par, "");
            std::io::Write::write_all(&mut out, &zip.finish())?;
            zipped
        };
        extract().map_err(wrap)
    }

    ////////////////////////////////////////////////////////////////
    // List
    ////////////////////////////////////////////////////////////////

    /// List all the platformIds defined in the local database, sorted.
    pub fn list(&self) -> Result<Vec<String>> {
        let mut acc = Vec::new();
        list_dir(&mut acc, &self.db_dir, &mut Vec::new())?;
        acc.sort_by(|a, b| java::compare_to(a, b));
        Ok(acc)
    }

    ////////////////////////////////////////////////////////////////
    // Load
    ////////////////////////////////////////////////////////////////

    /// Find the platform manifest that best matches the given platform id.  Returns the
    /// PlatformManifest for the best match, or `None` if no platforms matched.
    pub fn load(&self, platform_id: &str) -> std::result::Result<Option<PlatformManifest>, XException> {
        let platform = match self.match_best(platform_id)? {
            Some(platform) => platform,
            None => return Ok(None),
        };

        let xml = parse_manifest(&platform.manifest)?;

        // This is a valid platform manifest for the given platformId if the
        // platformId starts with the matched fileId
        if !xml.get("platformId")?.starts_with(&platform.match_id) {
            return Err(XException::new(
                format!("{} does not start with matched platform manifest id {}", platform_id, platform.match_id),
                Some(xml.location()),
            ));
        }
        Ok(Some(PlatformManifest::decode_xml(&xml)?))
    }

    /// Returns the PlatformManifest for the platform that exactly matches the given
    /// platform id, or `None` if no match was found.
    pub fn load_exact(&self, platform_id: &str) -> std::result::Result<Option<PlatformManifest>, XException> {
        Ok(self.load(platform_id)?.filter(|manifest| manifest.id.as_deref() == Some(platform_id)))
    }

    /// Convenience for `get_vm(platform.id)`.
    pub fn get_vm_for(&self, platform: &PlatformManifest) -> Result<Option<DbVm>> {
        match platform.id.as_deref() {
            Some(id) => self.get_vm(id),
            None => Err(Exception::bare("java.lang.NullPointerException")),
        }
    }

    /// Checks the database and returns the best matching vm for the given platform id, or
    /// `None` if one could not be found.  (An empty platform id is a
    /// `NullPointerException`, as in the original.)
    pub fn get_vm(&self, platform_id: &str) -> Result<Option<DbVm>> {
        let platform = match self.match_best(platform_id)? {
            Some(platform) => platform,
            None => return Ok(None),
        };

        let vm_dir = match platform.manifest.parent() {
            Some(par_dir) => par_dir.join("svm"),
            None => return Ok(None),
        };
        let files = match std::fs::read_dir(&vm_dir) {
            Ok(files) => files,
            Err(_) => return Ok(None),
        };

        // There should only be one vm in the platform's svm directory, AND
        // it should not have any of these extensions: { .xml, .scode, .sax, .sab }.
        // So, assume the first file we find w/diff extension is the SVM executable.
        for f in files.flatten() {
            let n = f.file_name().to_string_lossy().into_owned();
            if n.ends_with(".xml") || n.ends_with(".scode") || n.ends_with(".sax") || n.ends_with(".sab") {
                continue;
            }
            return Ok(Some(DbVm { platform_id: platform.match_id, svm: f.path() }));
        }
        Ok(None)
    }

    /// Returns the ".par" directory for the given platformId.
    fn to_par_location(&self, platform_id: &str) -> PathBuf {
        let mut dir = self.db_dir.clone();
        for tok in text_util::split(platform_id, '-') {
            // new File(dir, tok): a token starting with '/' must not replace the path
            dir = file_util::child(&dir, &tok);
        }
        dir.join(PAR_DIR_NAME)
    }

    /// Try to find the xml manifest by walking up the directory tree looking for the best
    /// match.  The search is rooted at `sedona_home/platforms/db`.
    ///
    /// If an exact match is not found, attempt to download and install a PAR file with the
    /// given `platform_id` from one of the sedonadev.org websites.  If we find an exact
    /// match from a website, return the exact match.
    ///
    /// For example, if platformId is `tridium-jace-win32-1.0.37` the following directories
    /// will be searched in order for a platformManifest.xml file.
    ///
    /// 1. tridium/jace/win32/1.0.37/.par
    /// 2. tridium/jace/win32/.par
    /// 3. tridium/jace/.par
    /// 4. tridium/.par
    fn match_best(&self, platform_id: &str) -> Result<Option<PlatformMatch>> {
        // split the file up into its token parts
        let toks = text_util::split(platform_id, '-');

        // try to find the xml manifest by walking up
        // the directory tree looking for the best match
        let mut file: Option<PathBuf> = None;
        let mut file_id: Option<String> = None;
        for i in (1..=toks.len()).rev() {
            let id = text_util::join_range(&toks, 0, i, "-");

            // Build up path to potential manifest file
            let f = self.to_par_location(&id).join(MANIFEST_NAME);
            let exists = f.exists();
            file = Some(f);
            file_id = Some(id);
            if exists {
                break;
            }
        }

        // TODO: if not exact match, try to download...
        if file_id.as_deref() != Some(platform_id) && self.global {
            if let Ok(Some(par)) = download::fetch_par_in(Env::global(), platform_id) {
                if self.install_zip(&par).is_ok() {
                    file = Some(self.to_par_location(platform_id).join(MANIFEST_NAME));
                    file_id = Some(platform_id.to_string());
                }
            }
        }

        // an id without tokens (the empty string) leaves the original with a null file
        let (file, file_id) = match (file, file_id) {
            (Some(file), Some(file_id)) => (file, file_id),
            _ => return Err(Exception::bare("java.lang.NullPointerException")),
        };
        if file.exists() {
            Ok(Some(PlatformMatch { manifest: file, match_id: file_id }))
        } else {
            Ok(None)
        }
    }

    ////////////////////////////////////////////////////////////////
    // Main
    ////////////////////////////////////////////////////////////////

    /// The original's `PlatformDb.main`, against the process-wide database.  Returns the
    /// process exit code where the original calls `System.exit` (and 0 where it returns).
    pub fn main(args: &[String]) -> i32 {
        let options = match parse_opts(args) {
            Ok(options) => options,
            Err(code) => return code,
        };
        let run = || -> Result<Option<i32>> {
            if options.getb("list")? {
                for platform in PlatformDb::db().list()? {
                    println!("{}", platform);
                }
            } else if options.getb("install")? {
                let par = options.gets("par")?.unwrap_or("");
                PlatformDb::db().install_par(&ParFile::open(Path::new(par))?)?;
            } else if options.getb("extract")? {
                let id = options.gets("id")?.unwrap_or("");
                let out = options.gets_or("out", id)?;
                PlatformDb::db().extract(id, Path::new(out))?;
            } else {
                return Ok(Some(err("No actions to take")));
            }
            Ok(None)
        };
        match run() {
            Ok(code) => code.unwrap_or(0),
            Err(e) => {
                // e.printStackTrace(); err(e.getMessage()) (a null message prints "null")
                eprintln!("{}", e.to_java_string());
                err(e.msg.as_deref().unwrap_or("null"))
            }
        }
    }
}

/// Write the zip entry to disk rooted at `base_dir`.
fn write_entry(base_dir: &Path, entry_name: &str, bytes: &[u8]) -> Result<()> {
    // everything is relative
    let name = entry_name.strip_prefix('/').unwrap_or(entry_name);

    // make directories (could be empty and we will preserve these)
    // (entry.isDirectory() looks at the name before the slash was stripped)
    if name.ends_with('/') || entry_name.ends_with('/') {
        return file_util::mkdir(&file_util::child(base_dir, name), None);
    }

    // we cannot assume parent entries come before children entries,
    // so always make the directory for a file.
    if let Some(idx) = name.rfind('/') {
        if idx > 0 {
            file_util::mkdir(&file_util::child(base_dir, &name[..idx]), None)?;
        }
    }

    // write file (new File(baseDir, name) always stays under baseDir), through
    // new FileOutputStream(..), whose open failures read `<path> (<reason>)`
    let mut out = crate::util::create_output(&file_util::child(base_dir, name))?;
    std::io::Write::write_all(&mut out, bytes)?;
    Ok(())
}

fn zip_dir(zip: &mut ZipOutputStream, dir: &Path, entry_path: &str) -> Result<()> {
    for f in std::fs::read_dir(dir)?.flatten() {
        let path = f.path();
        let name = f.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            zip_dir(zip, &path, &format!("{}{}/", entry_path, name))?;
        } else {
            // putNextEntry comes before new FileInputStream(f): an entry that cannot be
            // opened is left in the zip, empty
            let entry = format!("{}{}", entry_path, name);
            let bytes = match crate::util::open_input(&path) {
                Ok(mut f) => {
                    let mut bytes = Vec::new();
                    std::io::Read::read_to_end(&mut f, &mut bytes)?;
                    bytes
                }
                Err(e) => {
                    zip.put_entry(&entry, &[])?;
                    return Err(e);
                }
            };
            zip.put_entry(&entry, &bytes)?;
        }
    }
    Ok(())
}

fn list_dir(acc: &mut Vec<String>, dir: &Path, dirs: &mut Vec<String>) -> Result<()> {
    let kids = std::fs::read_dir(dir).map_err(|_| Exception::bare("java.lang.NullPointerException"))?;
    for kid in kids.flatten() {
        let name = kid.file_name().to_string_lossy().into_owned();
        if kid.path().is_dir() {
            if name == PAR_DIR_NAME {
                acc.push(text_util::join(dirs, "-"));
                continue;
            }
            dirs.push(name);
            list_dir(acc, &kid.path(), dirs)?;
            dirs.pop();
        }
    }
    Ok(())
}

fn parse_manifest(manifest: &Path) -> std::result::Result<XElem, XException> {
    XParser::from_file(manifest).and_then(|mut p| p.parse()).map_err(|_| {
        XException::new("Cannot parse XML file", Some(XLocation::with_file(&manifest.to_string_lossy())))
    })
}

/// Parse the command line; `Err` is the exit code where the original exits.
fn parse_opts(args: &[String]) -> std::result::Result<Facets, i32> {
    let mut options = Facets::new();
    let mut set = |name: &str, val: crate::value::Value| {
        // a fresh Facets is writable, so this cannot fail
        let _ = options.set(name, val);
    };
    if args.is_empty() {
        return Err(err("No options"));
    }
    let missing_arg = |i: usize| i + 1 >= args.len() || args[i + 1].starts_with('-');
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        if arg == "-h" || arg == "--help" {
            return Err(show_help(0));
        } else if arg == "-l" || arg == "--list" {
            set("list", true.into());
        } else if arg == "-i" {
            if missing_arg(i) {
                return Err(err("Missing argument for -i option"));
            }
            set("install", true.into());
            i += 1;
            set("par", args[i].as_str().into());
        } else if arg == "-x" || arg == "--extract" {
            if missing_arg(i) {
                return Err(err("Missing argument for -x option"));
            }
            set("extract", true.into());
            i += 1;
            set("id", args[i].as_str().into());
        } else if arg == "-o" || arg == "--out" {
            if missing_arg(i) {
                return Err(err("Missing argument for -o option"));
            }
            i += 1;
            set("out", args[i].as_str().into());
        } else {
            return Err(err(&format!("Unrecognized option '{}'", arg)));
        }
        i += 1;
    }
    Ok(options)
}

fn err(msg: &str) -> i32 {
    eprintln!("\nError: {}", msg);
    show_help(1)
}

fn show_help(exit_code: i32) -> i32 {
    println!();
    println!("usage:");
    println!("  PlatformDb [OPTIONS]");
    println!("options:");
    println!("  -l, --list          List all platforms in the database");
    println!("  -i platform.par     Install the given PAR file into the platform database");
    println!("  -x, --extract <ID>  Extract all files for the platform with the given ID");
    println!("                      to ./<ID>/. Use -o to change the output location.");
    println!("  -o, --out LOC       Change the default output location to LOC");
    println!("  -h, --help          Print this usage");
    println!();
    exit_code
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_home(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sedona-platform-db-{}-{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// `new File(dir, tok)` appends even a token that starts with '/': the location of an
    /// id like `acme-/tmp/x` stays inside the database.
    #[test]
    fn par_location_stays_in_db() {
        let home = temp_home("loc");
        let db = PlatformDb::new(&home);
        let db_dir = home.join("platforms").join("db");
        assert_eq!(db.to_par_location("acme-jace-1.0"), db_dir.join("acme/jace/1.0/.par"));
        assert_eq!(db.to_par_location("acme-/tmp/x"), db_dir.join("acme/tmp/x/.par"));
        assert_eq!(db.to_par_location("acme-//etc"), db_dir.join("acme/etc/.par"));
        std::fs::remove_dir_all(&home).unwrap();
    }

    /// writeEntry: one leading slash is dropped, `new File(baseDir, name)` keeps whatever is
    /// left under the base, and the entry "/" is a directory.
    #[test]
    fn entries_stay_in_install_dir() {
        let base = temp_home("entries");
        write_entry(&base, "//etc/x", b"1").unwrap();
        assert_eq!(std::fs::read(base.join("etc/x")).unwrap(), b"1");
        write_entry(&base, "/", b"").unwrap();
        assert!(base.is_dir());
        write_entry(&base, "/a/b/", b"").unwrap();
        assert!(base.join("a/b").is_dir());
        write_entry(&base, "/c.txt", b"2").unwrap();
        assert_eq!(std::fs::read(base.join("c.txt")).unwrap(), b"2");
        std::fs::remove_dir_all(&base).unwrap();
    }

    /// FileOutputStream's message for a name that is an existing directory.
    #[test]
    fn entry_write_errors_read_like_file_output_stream() {
        let base = temp_home("entry-err");
        write_entry(&base, "svm/x", b"1").unwrap();
        let e = wrap(write_entry(&base, "svm", b"2").unwrap_err());
        assert_eq!(
            e.to_java_string(),
            format!(
                "sedona.platform.PlatformDbException: java.io.FileNotFoundException: {} (Is a directory)",
                base.join("svm").display()
            )
        );
        std::fs::remove_dir_all(&base).unwrap();
    }

    /// extractPar: `parFile.getParentFile()` of a bare name is null; a file zips into the
    /// PAR, written through FileOutputStream.
    #[test]
    fn extract_par_parent_and_output() {
        let home = temp_home("extract");
        let db = PlatformDb::new(&home);
        let par_dir = db.to_par_location("acme-x-1");
        std::fs::create_dir_all(par_dir.join("svm")).unwrap();
        std::fs::write(par_dir.join("svm/a.txt"), b"abc").unwrap();
        let e = db.extract_par("acme-x-1", Path::new("bare-name-sedona-test.par")).unwrap_err();
        assert_eq!(
            e.to_java_string(),
            "sedona.platform.PlatformDbException: java.lang.NullPointerException: \
             Cannot invoke \"java.io.File.exists()\" because \"<parameter1>\" is null"
        );
        assert!(!Path::new("bare-name-sedona-test.par").exists());
        let out = home.join("out/x.par");
        db.extract_par("acme-x-1", &out).unwrap();
        let bytes = std::fs::read(&out).unwrap();
        let mut zip = ZipInputStream::new(&bytes);
        let (entry, data) = zip.next_entry().unwrap().unwrap();
        assert_eq!((entry.name.as_str(), data.as_slice()), ("svm/a.txt", &b"abc"[..]));
        // the output is a directory: FileOutputStream's message
        let e = db.extract_par("acme-x-1", &home.join("out")).unwrap_err();
        assert_eq!(
            e.to_java_string(),
            format!("sedona.platform.PlatformDbException: java.io.FileNotFoundException: {} (Is a directory)", home.join("out").display())
        );
        std::fs::remove_dir_all(&home).unwrap();
    }
}
