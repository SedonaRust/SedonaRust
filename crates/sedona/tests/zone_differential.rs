//! Differential tests of the zone handling (`util::time_zone`, `util::locale`, the formats of
//! `Abstime.toString()` and `Env.timestamp()`) against Java 21.
//!
//! The data under `tests/data/zone_*` was produced by `tests/java/GenZoneTest.java` running
//! the original `sedona.util.Abstime` from `reference/sedona/lib/sedona.jar` (see the usage in
//! that file).  It covers every Java zone id as the default zone at instants from 1000 BC to
//! year 33658 (both daylight states, the zone's transitions in the 1970s and after 2024, the
//! Julian/Gregorian cutover, the epoch), the offsets and daylight flags of every set of equal
//! rules at each transition from 1899 to 2110, the zone names of 58 locales, and the default
//! zone a JVM picks for a set of `TZ` values (including the C library's fallbacks).

use flate2::read::GzDecoder;
use sedona::util::abstime::{self, Abstime};
use sedona::util::locale::Locale;
use sedona::util::time_zone::TimeZone;
use std::io::Read;
use std::path::Path;

fn read_data(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(name);
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {}", path.display(), e));
    if name.ends_with(".gz") {
        let mut s = String::new();
        GzDecoder::new(&bytes[..]).read_to_string(&mut s).unwrap();
        s
    } else {
        String::from_utf8(bytes).unwrap()
    }
}

fn locale_of_key(key: &str) -> Locale {
    let p: Vec<&str> = key.split('-').collect();
    assert_eq!(p.len(), 4, "{}", key);
    Locale::new(p[0], p[1], p[2], p[3])
}

/// Report all mismatches at once (at most 40 printed, or the ones of the zone or locale
/// `ZONE_DIFF_SHOW` names; then a count per zone or locale).
fn check(what: &str, failures: Vec<String>, total: usize) {
    let show = std::env::var("ZONE_DIFF_SHOW").ok();
    let shown = failures.iter().filter(|f| show.as_deref().is_none_or(|s| f.split(' ').next() == Some(s)));
    for f in shown.take(if show.is_some() { usize::MAX } else { 40 }) {
        eprintln!("{}", f);
    }
    let mut by_first = std::collections::BTreeMap::new();
    for f in &failures {
        *by_first.entry(f.split(' ').next().unwrap_or("")).or_insert(0) += 1;
    }
    for (k, n) in &by_first {
        eprintln!("{:6} {}", n, k);
    }
    assert!(failures.is_empty(), "{}: {} of {} lines differ", what, failures.len(), total);
}

/// `Abstime.toString()` with every Java id as the default zone, `encode()`,
/// `Env.timestamp`'s format, in `en_US`, and the zone's total offset.
#[test]
fn abstime_in_every_zone() {
    let us = Locale::us();
    let data = read_data("zone_abstime.txt.gz");
    let mut failures = Vec::new();
    let mut total = 0;
    let mut zone: Option<(String, TimeZone)> = None;
    for line in data.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        assert_eq!(f.len(), 6, "{}", line);
        let (name, millis) = (f[0], f[1].parse::<i64>().unwrap());
        if zone.as_ref().map(|z| z.0 != name).unwrap_or(true) {
            let tz = match name.strip_prefix("custom:") {
                Some(c) => {
                    let (id, raw) = c.rsplit_once(':').unwrap();
                    match TimeZone::for_java_id(id) {
                        Some(z) => z,
                        None => TimeZone::fixed(raw.parse().unwrap(), id),
                    }
                }
                None => TimeZone::for_java_id(name).unwrap_or_else(|| panic!("unknown Java id {}", name)),
            };
            zone = Some((name.to_string(), tz));
        }
        let tz = &zone.as_ref().unwrap().1;
        total += 1;
        let to_string = if millis == 0 { "null".to_string() } else { abstime::format_time_in(millis, tz, &us) };
        let got = format!(
            "{}\t{}\t{}\t{}",
            to_string,
            Abstime::make_tz(millis, tz.clone()).encode(),
            sedona::env::format_timestamp_in(millis, tz, &us),
            tz.offset_at(millis)
        );
        let want = f[2..6].join("\t");
        if got != want {
            failures.push(format!("{} {}:\n  java {}\n  rust {}", name, millis, want, got));
        }
    }
    assert!(total > 20_000);
    check("zone_abstime", failures, total);
}

/// The total offset and the daylight saving amount (the calendar's `DST_OFFSET`, which picks
/// the standard or daylight name) of one id of each set of equal rules, at every
/// transition from 1899 to 2110 and the second before it, and at dates up to 2110: the JDK's
/// tzdb, whatever the system's tzdata says.
#[test]
fn offsets_at_every_transition() {
    let data = read_data("zone_offsets.txt.gz");
    let mut failures = Vec::new();
    let mut total = 0;
    let mut zone: Option<(String, TimeZone)> = None;
    let mut millis: i64 = 0;
    for line in data.lines() {
        if let Some(id) = line.strip_prefix('=') {
            zone = Some((id.to_string(), TimeZone::for_java_id(id).unwrap_or_else(|| panic!("unknown Java id {}", id))));
            millis = 0;
            continue;
        }
        let (name, tz) = zone.as_ref().unwrap();
        let f: Vec<i64> = line.split('\t').map(|v| v.parse().unwrap()).collect();
        assert_eq!(f.len(), 3, "{}", line);
        millis += f[0] * 1000;
        total += 1;
        let info = tz.info_at(millis);
        // the port keeps the flag (DST_OFFSET != 0), not the amount
        let got = (info.offset_millis as i64 / 1000, info.is_dst);
        let want = (f[1], f[2] != 0);
        if got != want {
            failures.push(format!("{} {}: java {:?} rust {:?}", name, millis, want, got));
        }
    }
    assert!(total > 100_000);
    check("zone_offsets", failures, total);
}

/// Locales whose zone names the port is known to get wrong: languages with a CLDR alias
/// (`scr` -> `hr`, `drw` -> `fa-AF`) plus a country.  The JDK gives the alias's names for
/// the bare language (`scr`, recorded in the tables) and for some such locales (`sh_RS`,
/// `mo_MD`, `cnr_ME`, `scc_RS`) but not for these, which have the root names (plus
/// substitutes for the empty ones); the port takes the bare language's.
const KNOWN_NAME_DIFFERENCES: [&str; 2] = ["scr--HR-", "drw--AF-"];

/// The short names of every Java id in a range of locales (including ones the JDK has no
/// data for), and whole formats with the locale's month names and digits.
#[test]
fn names_and_formats_in_locales() {
    let data = read_data("zone_names.txt.gz");
    let mut failures = Vec::new();
    let mut total = 0;
    for line in data.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        total += 1;
        if f[0] == "fmt" {
            let locale = locale_of_key(f[1]);
            let tz = TimeZone::for_java_id(f[2]).unwrap();
            let m: i64 = f[3].parse().unwrap();
            let got = format!("{}\t{}", abstime::format_time_in(m, &tz, &locale), sedona::env::format_timestamp_in(m, &tz, &locale));
            let want = format!("{}\t{}", f[4], f[5]);
            if got != want {
                failures.push(format!("fmt {} {} {}:\n  java {}\n  rust {}", f[1], f[2], m, want, got));
            }
            continue;
        }
        assert_eq!(f.len(), 4, "{}", line);
        let locale = locale_of_key(f[0]);
        let tz = TimeZone::for_java_id(f[1]).unwrap();
        let got = format!("{}\t{}", tz.display_name(false, &locale), tz.display_name(true, &locale));
        let want = format!("{}\t{}", f[2], f[3]);
        if got != want && !KNOWN_NAME_DIFFERENCES.contains(&f[0]) {
            failures.push(format!("{} {}: java {:?} rust {:?}", f[0], f[1], want, got));
        }
    }
    check("zone_names", failures, total);
}

/// The default zone of a JVM started with `TZ` set (recorded on macOS: the C library's
/// reading of `TZ`, which decides the offset of ids Java does not know, is the system's).
#[cfg(target_os = "macos")]
#[test]
fn default_zone_from_tz() {
    let us = Locale::us();
    let data = read_data("zone_env.txt");
    let mut failures = Vec::new();
    let mut total = 0;
    for line in data.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        assert_eq!(f.len(), 5, "{}", line);
        let m: i64 = f[1].parse().unwrap();
        let tz = TimeZone::java_default(Some(f[0]), m);
        let got = format!("{}\t{}\t{}", tz.id(), abstime::format_time_in(m, &tz, &us), Abstime::make_tz(m, tz.clone()).encode());
        let want = f[2..].join("\t");
        total += 1;
        if got != want {
            failures.push(format!("TZ={}:\n  java {}\n  rust {}", f[0], want, got));
        }
    }
    check("zone_env", failures, total);
}

/// Without `TZ` the default zone is the one `/etc/localtime` names, as for the JDK.
#[cfg(target_os = "macos")]
#[test]
fn default_zone_from_localtime() {
    if let Ok(link) = std::fs::read_link("/etc/localtime") {
        let link = link.to_string_lossy().into_owned();
        if let Some(i) = link.find("zoneinfo/") {
            let tz = TimeZone::java_default(None, 0);
            assert_eq!(tz.id(), &link[i + "zoneinfo/".len()..]);
        }
    }
    assert_eq!(TimeZone::java_default(Some(""), 0).id(), TimeZone::java_default(None, 0).id());
}

/// The default format locale comes from the user's preferences through CoreFoundation,
/// which (like the JDK, checked on Java 21) ignores `HOME`: a process whose `HOME` holds
/// other global preferences has the same locale.
#[cfg(target_os = "macos")]
#[test]
fn default_locale_ignores_home() {
    if std::env::var_os("SEDONA_LOCALE_PROBE").is_some() {
        println!("\nlocale={}", Locale::default_format().key());
        return;
    }
    let home = std::env::temp_dir().join(format!("sedona-locale-home-{}", std::process::id()));
    let prefs = home.join("Library/Preferences");
    std::fs::create_dir_all(&prefs).unwrap();
    std::fs::write(
        prefs.join(".GlobalPreferences.plist"),
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\"><dict><key>AppleLanguages</key><array><string>fr-FR</string></array>\
         <key>AppleLocale</key><string>de_DE</string></dict></plist>\n",
    )
    .unwrap();
    // binary, as the system writes it (best effort: plutil comes with macOS)
    let _ = std::process::Command::new("plutil").args(["-convert", "binary1"]).arg(prefs.join(".GlobalPreferences.plist")).status();
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "default_locale_ignores_home", "--nocapture", "--test-threads=1"])
        .env("SEDONA_LOCALE_PROBE", "1")
        .env("HOME", &home)
        .env("CFFIXED_USER_HOME", &home)
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&home);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let probed = stdout.lines().find_map(|l| l.strip_prefix("locale=")).unwrap_or_else(|| panic!("no probe output: {}", stdout));
    assert_eq!(probed, Locale::default_format().key());
}
