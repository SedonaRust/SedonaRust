//! Port of `sedona.Env`: the Sedona environment (its the "Sys" for the sedona runtime and
//! compiler).
//!
//! What changed with the move from the JVM:
//!
//! * **Home.**  Java took the home directory from `-Dsedona.home=...` (set by the launcher
//!   scripts).  Here it is the environment variable `SEDONA_HOME`, then `sedona_home`, and
//!   failing that the first directory containing `lib/sedona.properties` found by walking
//!   up from the running executable and then from the current directory.
//! * **Version.**  Java read `/version.txt` from its jar, which the build generated from
//!   `buildVersion` in `lib/sedona.properties`.  Here it is that property directly (falling
//!   back to the crate version when the file has none).
//! * **Properties.**  `java.util.Properties` semantics are provided by
//!   [`crate::util::properties`].
//! * **Hostname.**  `InetAddress.getLocalHost().getHostName()` has no std equivalent; the
//!   name comes from the OS's own records (see [`detect_hostname`]).
//! * `checkJavaVersion()` has no counterpart, and `printVersion` omits the `java.home` /
//!   `java.version` lines.
//!
//! The original is all static state initialized on class load.  Here [`Env`] is an ordinary
//! value ([`Env::load`]) and the static behaviour is the lazily created [`Env::global`],
//! which the free functions of this module read.

use crate::util::abstime::Abstime;
use crate::util::java;
use crate::util::properties::Properties;
use crate::util::locale::Locale;
use crate::util::time_zone::{DateFormatSymbols, TimeZone};
use crate::util::Exception;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Instant;

pub const COPYRIGHT: &str = "Copyright (c) 2007-2013 Tridium, Inc.";

/// The Sedona environment: home directory, host name, version and `lib/sedona.properties`.
#[derive(Debug, Clone)]
pub struct Env {
    pub home: PathBuf,
    pub hostname: String,
    pub version: String,
    props: Properties,
}

static GLOBAL: OnceLock<Env> = OnceLock::new();

impl Env {
    /// The process-wide environment, created on first use from [`find_home`].
    pub fn global() -> &'static Env {
        GLOBAL.get_or_init(|| Env::load(&find_home()))
    }

    /// Make `home` the process-wide Sedona home.  Only has an effect before the first use
    /// of [`Env::global`]; returns the environment actually in effect.
    pub fn init(home: &Path) -> &'static Env {
        GLOBAL.get_or_init(|| Env::load(home))
    }

    /// Load the environment rooted at `home`: reads `<home>/lib/sedona.properties` (every
    /// value trimmed).  Problems are reported the way the original does, as `WARNING:`
    /// lines on standard output.  A file that cannot be opened leaves the properties empty;
    /// a parse error keeps the entries read before it, untrimmed, as in the original.
    pub fn load(home: &Path) -> Env {
        let home = home.canonicalize().unwrap_or_else(|_| home.to_path_buf());
        let mut props = Properties::new();
        let props_file = home.join("lib").join("sedona.properties");
        let loaded = read_props_file(&props_file).and_then(|bytes| props.load_bytes(&bytes));
        match loaded {
            Ok(()) => props.trim_values(),
            Err(e) => {
                println!("WARNING: Cannot load properties file: {}", props_file.display());
                if e.class != "java.io.FileNotFoundException" {
                    println!("  {}", e.to_java_string());
                }
            }
        }
        let version = props.get_property("buildVersion").map(|s| s.to_string()).unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string());
        Env { home, hostname: detect_hostname(), version, props }
    }

    /// Get the props configured via "/lib/sedona.properties".
    pub fn get_properties(&self) -> &Properties {
        &self.props
    }

    /// Get a sedona property defined in "lib/sedona.properties".
    pub fn get_property(&self, key: &str) -> Option<&str> {
        self.props.get_property(key)
    }

    /// Get a sedona property defined in "lib/sedona.properties", or `def`.
    pub fn get_property_or<'a>(&'a self, key: &str, def: &'a str) -> &'a str {
        self.props.get_property_or(key, def)
    }

    /// Get a boolean property: true only for the exact value `true`.
    pub fn get_property_bool(&self, key: &str, def: bool) -> bool {
        match self.get_property(key) {
            None => def,
            Some(s) => s == "true",
        }
    }

    /// Get a int property.  A value that is not an int is a `NumberFormatException`.
    pub fn get_property_int(&self, key: &str, def: i32) -> Result<i32, Exception> {
        match self.get_property(key) {
            None => Ok(def),
            Some(s) => java::parse_int(s),
        }
    }

    /// Get a long property.  A value that is not a long is a `NumberFormatException`.
    pub fn get_property_long(&self, key: &str, def: i64) -> Result<i64, Exception> {
        match self.get_property(key) {
            None => Ok(def),
            Some(s) => java::parse_long(s),
        }
    }

    /// The text [`print_version`] prints.
    pub fn version_text(&self, program_name: &str) -> String {
        format!(
            "{} {}\n{}\nsedona.version = {}\nsedona.home    = {}\n",
            program_name,
            self.version,
            COPYRIGHT,
            self.version,
            self.home.display()
        )
    }
}

////////////////////////////////////////////////////////////////
// Static API
////////////////////////////////////////////////////////////////

/// `Env.home`
pub fn home() -> &'static Path {
    &Env::global().home
}

/// `Env.hostname`
pub fn hostname() -> &'static str {
    &Env::global().hostname
}

/// `Env.version`
pub fn version() -> &'static str {
    &Env::global().version
}

/// Get the current time as a String: `dd-MMM-yyyy HH:mm` in local time.
pub fn timestamp() -> String {
    format_timestamp(Abstime::now().get_millis(), &TimeZone::local())
}

/// `new SimpleDateFormat("dd-MMM-yyyy HH:mm")` for the given instant and zone, in the default
/// format locale.
pub fn format_timestamp(millis: i64, tz: &TimeZone) -> String {
    format_timestamp_in(millis, tz, Locale::default_format())
}

/// `new SimpleDateFormat("dd-MMM-yyyy HH:mm", locale)` for the given instant and zone.
pub fn format_timestamp_in(millis: i64, tz: &TimeZone, locale: &Locale) -> String {
    let f = tz.fields(millis);
    let sym = DateFormatSymbols::of(locale);
    format!(
        "{}-{}-{} {}:{}",
        sym.number(f.day, 2, 2),
        sym.short_months[(f.month - 1) as usize],
        sym.number(f.year, 4, usize::MAX),
        sym.number(f.hour, 2, 2),
        sym.number(f.minute, 2, 2)
    )
}

/// Format a 32-bit floating point value to a String (`java.lang.Float.toString`).
pub fn float_format(f: f32) -> String {
    java::float_to_string(f)
}

/// Format a 64-bit floating point value to a String (`java.lang.Double.toString`).
pub fn double_format(f: f64) -> String {
    java::double_to_string(f)
}

/// Print version information to standard output.
pub fn print_version(program_name: &str) {
    print!("{}", Env::global().version_text(program_name));
}

/// Get the props configured via "/lib/sedona.properties".
pub fn get_properties() -> &'static Properties {
    Env::global().get_properties()
}

/// Get a sedona property defined in "lib/sedona.properties".
pub fn get_property(key: &str) -> Option<&'static str> {
    Env::global().get_property(key)
}

/// Get a sedona property defined in "lib/sedona.properties", or `def`.
pub fn get_property_or<'a>(key: &str, def: &'a str) -> &'a str {
    Env::global().get_property(key).unwrap_or(def)
}

/// Get a boolean property.
pub fn get_property_bool(key: &str, def: bool) -> bool {
    Env::global().get_property_bool(key, def)
}

/// Get a int property.
pub fn get_property_int(key: &str, def: i32) -> Result<i32, Exception> {
    Env::global().get_property_int(key, def)
}

/// Get a long property.
pub fn get_property_long(key: &str, def: i64) -> Result<i64, Exception> {
    Env::global().get_property_long(key, def)
}

/// Get the current time as a number of milliseconds independent of wall-time changes.  The
/// origin is arbitrary (the first call), only differences are meaningful.
pub fn ticks() -> i64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as i64
}

////////////////////////////////////////////////////////////////
// Home / hostname
////////////////////////////////////////////////////////////////

/// Resolve the Sedona home directory: `SEDONA_HOME`, then `sedona_home`, then the nearest
/// ancestor of the running executable or of the current directory that contains
/// `lib/sedona.properties`.  When nothing is found an error line is printed and `.` is used
/// (the original prints a stack trace and does the same).
pub fn find_home() -> PathBuf {
    for var in ["SEDONA_HOME", "sedona_home"] {
        if let Some(v) = std::env::var_os(var) {
            if v.is_empty() {
                continue;
            }
            let h = PathBuf::from(v);
            let h = h.canonicalize().unwrap_or(h);
            if !h.exists() {
                println!("ERROR: environment variable '{}' does not exist: {}", var, h.display());
            } else if !h.is_dir() {
                println!("ERROR: environment variable '{}' is not a directory: {}", var, h.display());
            }
            return h;
        }
    }
    let exe = std::env::current_exe().ok().and_then(|p| p.canonicalize().ok());
    let cwd = std::env::current_dir().ok();
    for start in [exe.as_deref().and_then(Path::parent), cwd.as_deref()].into_iter().flatten() {
        if let Some(h) = find_home_above(start) {
            return h;
        }
    }
    println!("ERROR: Must set environment variable 'SEDONA_HOME'");
    PathBuf::from(".")
}

/// The nearest ancestor of `start` (itself included) containing `lib/sedona.properties`.
pub fn find_home_above(start: &Path) -> Option<PathBuf> {
    let mut dir = Some(start);
    while let Some(d) = dir {
        if d.join("lib").join("sedona.properties").is_file() {
            return Some(d.canonicalize().unwrap_or_else(|_| d.to_path_buf()));
        }
        dir = d.parent();
    }
    None
}

/// The machine's host name, or `Unknown`.
///
/// Looked up without FFI: the kernel's record on Linux, `/etc/hostname`, the `hostname`
/// command (macOS, BSD, Windows), then the `HOSTNAME` / `COMPUTERNAME` variables.
pub fn detect_hostname() -> String {
    let clean = |s: String| -> Option<String> {
        let t = s.trim();
        if t.is_empty() {
            None
        } else {
            Some(t.to_string())
        }
    };
    for file in ["/proc/sys/kernel/hostname", "/etc/hostname"] {
        if let Some(h) = std::fs::read_to_string(file).ok().and_then(clean) {
            return h;
        }
    }
    if let Ok(out) = std::process::Command::new("hostname").stdin(std::process::Stdio::null()).output() {
        if out.status.success() {
            if let Some(h) = clean(String::from_utf8_lossy(&out.stdout).into_owned()) {
                return h;
            }
        }
    }
    for var in ["HOSTNAME", "COMPUTERNAME"] {
        if let Some(h) = std::env::var(var).ok().and_then(clean) {
            return h;
        }
    }
    "Unknown".to_string()
}

/// Read `lib/sedona.properties` through `new FileInputStream(propsFile)`: every open
/// failure (missing, unreadable, a directory) is a `java.io.FileNotFoundException`.
fn read_props_file(props_file: &Path) -> Result<Vec<u8>, Exception> {
    let mut f = crate::util::open_input(props_file)?;
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut f, &mut bytes)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo_home() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    #[test]
    fn props_file_open_failures_are_file_not_found() {
        let dir = std::env::temp_dir().join(format!("sedona-env-props-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // a directory where the properties file should be
        let e = read_props_file(&dir).unwrap_err();
        assert_eq!(e.class, "java.io.FileNotFoundException");
        let e = read_props_file(&dir.join("missing")).unwrap_err();
        assert_eq!(e.class, "java.io.FileNotFoundException");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn load_repo_home() {
        let env = Env::load(&repo_home());
        assert!(env.home.is_absolute());
        assert!(env.home.join("lib/sedona.properties").is_file());
        assert_eq!(env.version, "1.2.29");
        assert_eq!(env.get_property("buildVersion"), Some("1.2.29"));
        assert_eq!(env.get_property("dasp.idealMax"), None); // commented out
        assert_eq!(env.get_property_or("nope", "x"), "x");
        assert!(env.get_property_bool("nope", true));
        assert!(!env.get_property_bool("buildVersion", true));
        assert_eq!(env.get_property_int("nope", 7).unwrap(), 7);
        assert_eq!(
            env.get_property_int("buildVersion", 7).unwrap_err().to_java_string(),
            "java.lang.NumberFormatException: For input string: \"1.2.29\""
        );
        assert_eq!(env.get_property_long("nope", 1 << 40).unwrap(), 1 << 40);
        assert!(!env.hostname.is_empty());
        assert_eq!(
            env.version_text("sedonac"),
            format!(
                "sedonac 1.2.29\nCopyright (c) 2007-2013 Tridium, Inc.\nsedona.version = 1.2.29\nsedona.home    = {}\n",
                env.home.display()
            )
        );
    }

    #[test]
    fn properties_are_trimmed_and_missing_file_is_tolerated() {
        let dir = std::env::temp_dir().join(format!("sedona-env-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("lib")).unwrap();
        std::fs::write(dir.join("lib/sedona.properties"), "a = 1   \nsedonadev.autodownload=true\t\nn = 42 \n").unwrap();
        let env = Env::load(&dir);
        assert_eq!(env.get_property("a"), Some("1"));
        assert!(env.get_property_bool("sedonadev.autodownload", false));
        assert_eq!(env.get_property_int("n", 0).unwrap(), 42);
        assert_eq!(env.version, env!("CARGO_PKG_VERSION"));
        assert_eq!(find_home_above(&dir.join("lib")).unwrap(), dir.canonicalize().unwrap());
        std::fs::remove_dir_all(&dir).unwrap();

        let env = Env::load(&dir); // nothing there any more
        assert!(env.get_properties().is_empty());
    }

    #[test]
    fn home_search_and_statics() {
        let found = find_home_above(&repo_home().join("crates/sedona/src")).unwrap();
        assert_eq!(found, repo_home().canonicalize().unwrap());
        assert!(find_home_above(Path::new("/")).is_none() || Path::new("/lib/sedona.properties").is_file());

        // the test binary lives under <repo>/target, so the global env finds the repo
        // (unless SEDONA_HOME points elsewhere)
        let g = Env::global();
        assert_eq!(home(), g.home.as_path());
        assert_eq!(version(), g.version);
        assert_eq!(hostname(), g.hostname);
        assert_eq!(get_property_or("definitely.not.set", "d"), "d");
        assert!(get_property("definitely.not.set").is_none());

        assert_eq!(float_format(1.0e10), "1.0E10");
        assert_eq!(double_format(0.1), "0.1");
        assert_eq!(format_timestamp_in(951_827_696_789, &TimeZone::utc(), &Locale::us()), "29-Feb-2000 12:34");
        assert_eq!(timestamp().len(), 17);
        let t0 = ticks();
        assert!(ticks() >= t0);
    }
}
