//! The subset of `java.util.TimeZone` / `java.util.GregorianCalendar` that `Abstime`, `Log`
//! and `Env.timestamp()` need: UTC, fixed offsets, the Java zone ids, the JDK's default zone,
//! and the short zone names `SimpleDateFormat`'s `z` prints.
//!
//! Implemented here instead of pulling a date/time crate: the port needs only "offset, DST
//! flag and name at an instant" plus civil date arithmetic, with the JDK's exact rules.
//!
//! * The offsets of a Java id are the JDK's: the fields of its `sun.util.calendar.ZoneInfo`
//!   (built from the JDK's own tzdb, 2025b for Java 21.0.10), generated in `time_zone_rules`,
//!   with `ZoneInfo.getOffsets`' lookup: the raw offset before 1900, the transition table
//!   to 2037, then the zone's last rule as a `SimpleTimeZone` (or the last offset).  The
//!   system's tzdata, which may be newer or older, plays no part for them.
//! * Zone names are the JDK's: `TimeZone.getDisplayName(daylight, SHORT, locale)`, which is
//!   what `SimpleDateFormat` calls for `z`, recorded from Java 21 for every Java id and every
//!   locale (`BRT` for `America/Sao_Paulo`, where TZif says `-03`).  They depend on the id,
//!   the daylight flag and the default format locale ([`super::locale`]) only.  Ids without
//!   a name print as `GMT+hh:mm` (`TimeZone.getDisplayName`'s fallback).
//! * The default zone follows `TimeZone.setDefaultZone` and the JDK's native lookup: the `TZ`
//!   environment variable (a leading `:` dropped; on Linux also `posix/`), else the zone the
//!   `/etc/localtime` symlink points to (on Linux `/etc/timezone` first, and a copied
//!   `/etc/localtime` is matched against the zoneinfo files), else `GMT`.  An id the JDK
//!   does not know (`Foo/Bar`, a POSIX rule such as `JST-9`, a file path) becomes the
//!   custom zone `GMT+hh:mm` of the offset the C library gives for that `TZ` at startup
//!   (`GMT` for zero, or where that is no valid custom id); this port reads that offset from
//!   the system's TZif data or the POSIX rule, as the C library does (`libc_zone`).
//!
//! Differences from the JDK:
//! * the C library's reading of a `TZ` the JDK does not know follows macOS' tzcode (and
//!   glibc where they differ in the handling of `:`); the default rule of a POSIX `TZ`
//!   with daylight time but no rule is the US one, where tzcode takes `posixrules`;
//! * where there is no `/etc/localtime` (e.g. Windows, where the JDK reads the registry)
//!   the default zone is `GMT`;
//! * `SimpleDateFormat` also takes the month names, the digits and the calendar from the
//!   locale: [`DateFormatSymbols`] has the first two (recorded with the names), but the port
//!   always uses the Gregorian calendar (the Buddhist calendar of `th_TH` and the Japanese
//!   one of `ja_JP_JP` are not reproduced);
//! * for locales the JDK has no data for, the fallback to a locale it has is the plain
//!   chain (`de_US` -> `de`) with the JDK's script inference for Chinese and its CLDR
//!   language aliases (`sh` -> `sr-Latn`); the JDK's provider lookup has rarer special
//!   cases (see `Names::resolve`): `scr_HR` and `drw_AF` have the root zone names in the
//!   JDK, the port gives them those of `scr` (`hr`) and `drw` (`fa-AF`).

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

////////////////////////////////////////////////////////////////
// Civil date arithmetic
////////////////////////////////////////////////////////////////

/// Days since 1 Jan 1970 of the given proleptic Gregorian date (`month` 1-12).
pub fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// The proleptic Gregorian `(year, month 1-12, day 1-31)` of a day number since 1 Jan 1970.
pub fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Weekday of a day number since 1 Jan 1970: 0 = Sunday .. 6 = Saturday.
pub fn weekday_from_days(days: i64) -> i64 {
    (days + 4).rem_euclid(7)
}

/// Days since 1 Jan 1970 of the given proleptic Julian date (`month` 1-12).
pub fn julian_days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(4);
    let yoe = y.rem_euclid(4);
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    era * 1461 + yoe * 365 + doy - 719470
}

/// The proleptic Julian `(year, month 1-12, day 1-31)` of a day number since 1 Jan 1970.
pub fn julian_civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719470;
    let era = z.div_euclid(1461);
    let doe = z.rem_euclid(1461);
    let yoe = (doe - doe / 1460) / 365;
    let doy = doe - 365 * yoe;
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 4;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Day number of 15 Oct 1582, the first day of the Gregorian calendar in the JDK's default
/// `GregorianCalendar` (4 Oct 1582 Julian is followed by 15 Oct 1582 Gregorian).
pub const GREGORIAN_CUTOVER_DAYS: i64 = -141_427;

/// `GregorianCalendar` (hybrid Julian/Gregorian) `(year, month 1-12, day 1-31)` of a day
/// number since 1 Jan 1970.  The year is astronomical (0 is 1 BC); see [`era_year`].
pub fn hybrid_civil_from_days(days: i64) -> (i64, i64, i64) {
    if days >= GREGORIAN_CUTOVER_DAYS {
        civil_from_days(days)
    } else {
        julian_civil_from_days(days)
    }
}

/// `Calendar.get(YEAR)` for an astronomical year: years before 1 AD count backwards in the
/// BC era (astronomical 0 is 1 BC, -1 is 2 BC).
pub fn era_year(astronomical: i64) -> i64 {
    if astronomical <= 0 {
        1 - astronomical
    } else {
        astronomical
    }
}

/// Day number of the date a lenient `GregorianCalendar` makes from `set(year, month-1,
/// day)` (fields out of range carry into the next larger one), following
/// `GregorianCalendar.computeTime`: Julian before 1582, and around the cutover the
/// calendar whose date falls on its side of it.  `carry_days` is the day carry of the time
/// of day fields, which takes part in the cutover decision.
pub fn hybrid_days_from_fields(year: i64, month: i64, day: i64, carry_days: i64) -> i64 {
    let month0 = month - 1;
    let y = year + month0.div_euclid(12);
    let m = month0.rem_euclid(12) + 1;
    let jfd = carry_days + julian_days_from_civil(y, m, 1) + (day - 1);
    if year < 1582 {
        return jfd;
    }
    let gfd = carry_days + days_from_civil(y, m, 1) + (day - 1);
    if gfd >= GREGORIAN_CUTOVER_DAYS {
        gfd
    } else {
        jfd
    }
}

/// Broken down calendar fields, the result of [`TimeZone::fields`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CalendarFields {
    /// `Calendar.YEAR`: the year of the era (1 BC is 1, see [`era_year`])
    pub year: i64,
    /// 1-12
    pub month: i64,
    /// 1-31
    pub day: i64,
    /// 0-23
    pub hour: i64,
    pub minute: i64,
    pub second: i64,
    pub millisecond: i64,
    /// 0 = Sunday .. 6 = Saturday
    pub weekday: i64,
    /// total offset from UTC in milliseconds
    pub offset_millis: i32,
    pub in_daylight_time: bool,
}

/// English short month names, as `SimpleDateFormat("MMM")` prints them in `en_US`.
pub const MONTH_NAMES: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

////////////////////////////////////////////////////////////////
// TimeZone
////////////////////////////////////////////////////////////////

/// A time zone: UTC, a fixed offset, a Java zone id, or a zone loaded from TZif data.
/// Cheap to clone.
#[derive(Debug, Clone)]
pub struct TimeZone(Arc<Zone>);

#[derive(Debug)]
struct Zone {
    id: String,
    kind: Kind,
}

#[derive(Debug)]
enum Kind {
    Fixed { offset_millis: i32, abbrev: String },
    Tzif(Tzif),
    /// A Java zone id: `sun.util.calendar.ZoneInfo` with the JDK's own data.
    Java(JavaZone),
}

/// The fields of a `sun.util.calendar.ZoneInfo` (generated in `time_zone_rules`), offsets in
/// milliseconds.
#[derive(Debug)]
struct JavaZone {
    raw_offset: i32,
    dst_savings: i32,
    /// `(utc millis, total offset, daylight saving amount)`, from 1900 to 2037; empty if the
    /// zone never had daylight saving (`transitions == null`)
    transitions: Vec<(i64, i32, i32)>,
    /// the `SimpleTimeZone` of the last rule, used after the table
    last_rule: Option<SimpleRule>,
}

#[derive(Debug, Clone)]
struct LocalType {
    utoff: i32, // seconds east of UTC
    is_dst: bool,
    abbrev: String,
}

#[derive(Debug)]
struct Tzif {
    transitions: Vec<i64>, // seconds since the epoch
    indices: Vec<u8>,
    types: Vec<LocalType>,
    footer: Option<PosixTz>,
}

/// What is in effect in a zone at some instant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZoneInfo {
    /// Total offset from UTC in milliseconds (standard offset plus daylight saving).
    pub offset_millis: i32,
    pub is_dst: bool,
    /// The TZif abbreviation such as `EST`, `-03` (not what Java prints: see
    /// [`TimeZone::display_name`]); empty for a Java id (the JDK's data has none).
    pub abbrev: String,
}

impl PartialEq for TimeZone {
    /// Like `TimeZone.equals`: same id and same rules (approximated by the raw offset).
    fn eq(&self, other: &TimeZone) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || (self.0.id == other.0.id && self.raw_offset() == other.raw_offset())
    }
}

impl TimeZone {
    /// `TimeZone.getTimeZone("UTC")`
    pub fn utc() -> TimeZone {
        static UTC: OnceLock<TimeZone> = OnceLock::new();
        UTC.get_or_init(|| TimeZone::fixed(0, "UTC")).clone()
    }

    /// `new SimpleTimeZone(offsetMillis, id)`: a zone with a fixed offset and no daylight
    /// saving.
    pub fn fixed(offset_millis: i32, id: &str) -> TimeZone {
        TimeZone(Arc::new(Zone {
            id: id.to_string(),
            kind: Kind::Fixed { offset_millis, abbrev: id.to_string() },
        }))
    }

    /// `TimeZone.getDefault()`: the JDK's default zone, determined once per process (see
    /// [`TimeZone::java_default`]).
    pub fn local() -> TimeZone {
        static LOCAL: OnceLock<TimeZone> = OnceLock::new();
        LOCAL
            .get_or_init(|| {
                let tz = tz_env_value(std::env::var_os("TZ"));
                TimeZone::java_default(tz.as_deref(), now_millis())
            })
            .clone()
    }

    /// The zone `TimeZone.setDefaultZone` picks in a JVM started with the environment
    /// variable `TZ` set to `tz_env` (and no `user.timezone` property) at `now_millis`:
    /// the id from `TZ` or the platform (see the module documentation), else `GMT`; if the
    /// JDK does not know the id, the fixed zone of the offset the C library has for that
    /// `TZ` at `now_millis` (`GMT-05:00`, `GMT` for zero).
    pub fn java_default(tz_env: Option<&str>, now_millis: i64) -> TimeZone {
        let id = match tz_env {
            Some(v) if !v.is_empty() => Some(v.to_string()),
            _ => platform_zone_id(),
        };
        let id = id.map(|s| {
            let s = s.strip_prefix(':').unwrap_or(&s);
            #[cfg(target_os = "linux")]
            let s = s.strip_prefix("posix/").unwrap_or(s);
            s.to_string()
        });
        let id = id.unwrap_or_else(|| "GMT".to_string());
        if let Some(z) = TimeZone::for_java_id(&id) {
            return z;
        }
        let offset = libc_zone(tz_env).offset_at(now_millis) / 1000;
        // getTimeZone(gmtOffsetID, true): falls back to `new ZoneInfo("GMT", 0)`
        TimeZone::for_java_id(&gmt_offset_id(offset)).unwrap_or_else(|| TimeZone::fixed(0, "GMT"))
    }

    /// `TimeZone.getTimeZone(id, false)`: a zone id the JDK knows (`America/New_York`,
    /// `PST`, `Etc/GMT+3`) or a custom id (`GMT+5`, `GMT-03:30`), else `None`.
    pub fn for_java_id(id: &str) -> Option<TimeZone> {
        match names().id_index(id) {
            Some(i) => Some(java_zone(i)),
            None => parse_custom_time_zone(id),
        }
    }

    /// Load a zone by name (`Europe/Berlin`) from the system's zoneinfo directories, as the
    /// C library does.  Its offsets are TZif's at every instant; [`TimeZone::for_java_id`]
    /// gives the JDK's view of a Java id.
    pub fn for_id(id: &str) -> Option<TimeZone> {
        if id == "UTC" {
            return Some(TimeZone::utc());
        }
        load_tzif(id).map(|t| TimeZone(Arc::new(Zone { id: id.to_string(), kind: Kind::Tzif(t) })))
    }

    /// Parse TZif data (RFC 8536, versions 1-4).
    pub fn from_tzif(id: &str, bytes: &[u8]) -> Option<TimeZone> {
        let tzif = parse_tzif(bytes)?;
        Some(TimeZone(Arc::new(Zone { id: id.to_string(), kind: Kind::Tzif(tzif) })))
    }

    /// Make a zone from a POSIX `TZ` rule string such as `EST5EDT,M3.2.0,M11.1.0`.
    pub fn from_posix(rule: &str) -> Option<TimeZone> {
        let posix = PosixTz::parse(rule)?;
        let tzif = Tzif { transitions: Vec::new(), indices: Vec::new(), types: Vec::new(), footer: Some(posix) };
        Some(TimeZone(Arc::new(Zone { id: rule.to_string(), kind: Kind::Tzif(tzif) })))
    }

    /// `TimeZone.getID()`
    pub fn id(&self) -> &str {
        &self.0.id
    }

    /// Offset, DST flag and abbreviation in effect at `millis` since the epoch.
    pub fn info_at(&self, millis: i64) -> ZoneInfo {
        let secs = millis.div_euclid(1000);
        let lt = match &self.0.kind {
            Kind::Fixed { offset_millis, abbrev } => {
                return ZoneInfo { offset_millis: *offset_millis, is_dst: false, abbrev: abbrev.clone() };
            }
            Kind::Tzif(t) => t.lookup(secs),
            Kind::Java(z) => {
                let (offset_millis, save) = z.offsets(millis);
                // GregorianCalendar's DST_OFFSET, which SimpleDateFormat tests for `z`
                return ZoneInfo { offset_millis, is_dst: save != 0, abbrev: String::new() };
            }
        };
        ZoneInfo { offset_millis: lt.utoff.wrapping_mul(1000), is_dst: lt.is_dst, abbrev: lt.abbrev }
    }

    /// `TimeZone.getOffset(millis)`: total offset from UTC in milliseconds.
    pub fn offset_at(&self, millis: i64) -> i32 {
        self.info_at(millis).offset_millis
    }

    /// `TimeZone.inDaylightTime(new Date(millis))`
    pub fn in_daylight_time(&self, millis: i64) -> bool {
        self.info_at(millis).is_dst
    }

    /// `TimeZone.getRawOffset()`: the zone's current standard offset in milliseconds, without
    /// daylight saving.
    pub fn raw_offset(&self) -> i32 {
        match &self.0.kind {
            Kind::Fixed { offset_millis, .. } => *offset_millis,
            Kind::Tzif(t) => t.raw_offset_secs().wrapping_mul(1000),
            Kind::Java(z) => z.raw_offset,
        }
    }

    /// `TimeZone.getDSTSavings()`, as far as the fallback names need it: the daylight saving
    /// amount of the zone's current rule, 0 without one.
    fn dst_savings(&self) -> i32 {
        let footer = match &self.0.kind {
            Kind::Fixed { .. } => None,
            Kind::Java(z) => return z.dst_savings,
            Kind::Tzif(t) => t.footer.as_ref(),
        };
        match footer.and_then(|f| f.dst.as_ref()) {
            Some((dst, _, _)) => dst.utoff.wrapping_sub(footer.map(|f| f.std.utoff).unwrap_or(0)).wrapping_mul(1000),
            None => 0,
        }
    }

    /// `TimeZone.getDisplayName(daylight, TimeZone.SHORT, locale)`, which is what
    /// `SimpleDateFormat` prints for `z` (with `daylight` = the calendar's `DST_OFFSET != 0`):
    /// the JDK's name for a Java id (`EST`, `BRT`, `GMT-03:00`), a custom id itself
    /// (`GMT+05:30`), else `GMT+hh:mm` of the raw offset (plus the daylight saving amount
    /// if `daylight`), as for `new SimpleTimeZone(offset, "Offset")`.
    pub fn display_name(&self, daylight: bool, locale: &Locale) -> String {
        let id = self.id();
        if let Some(n) = names().short_name(id, daylight, locale) {
            return n.to_string();
        }
        if id.len() > 3 && (id.starts_with("GMT+") || id.starts_with("GMT-")) {
            return id.to_string();
        }
        let mut offset = self.raw_offset();
        if daylight {
            offset = offset.wrapping_add(self.dst_savings());
        }
        custom_id(offset)
    }

    /// Break `millis` down into calendar fields in this zone (what a `GregorianCalendar`
    /// with this zone reports after `setTime`, including the switch to the Julian calendar
    /// before 15 Oct 1582 and era years before 1 AD).
    pub fn fields(&self, millis: i64) -> CalendarFields {
        let info = self.info_at(millis);
        let local = millis.wrapping_add(info.offset_millis as i64);
        let days = local.div_euclid(86_400_000);
        let ms_of_day = local.rem_euclid(86_400_000);
        let (year, month, day) = hybrid_civil_from_days(days);
        CalendarFields {
            year: era_year(year),
            month,
            day,
            hour: ms_of_day / 3_600_000,
            minute: ms_of_day / 60_000 % 60,
            second: ms_of_day / 1000 % 60,
            millisecond: ms_of_day % 1000,
            weekday: weekday_from_days(days),
            offset_millis: info.offset_millis,
            in_daylight_time: info.is_dst,
        }
    }
}

fn now_millis() -> i64 {
    match std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
        Ok(d) => d.as_millis() as i64,
        Err(e) => -(e.duration().as_millis() as i64),
    }
}

/// `ZoneInfoFile.toCustomID(gmtOffset)`: `GMT+hh:mm`, with `:ss` appended for seconds.
pub fn custom_id(offset_millis: i32) -> String {
    let mut offset = offset_millis / 1000;
    let sign = if offset >= 0 {
        '+'
    } else {
        offset = -offset;
        '-'
    };
    let (hh, mm, ss) = (offset / 3600, offset % 3600 / 60, offset % 60);
    let mut id = format!("GMT{}{:02}:{:02}", sign, hh, mm);
    if ss != 0 {
        id.push_str(&format!(":{:02}", ss));
    }
    id
}

/// The JDK's native `getGMTOffsetID()`.  macOS: `GMT` for a zero `tm_gmtoff`, else
/// `GMT%c%02d:%02d` of its hours and minutes (seconds dropped, so `GMT+00:00` for an
/// offset under a minute).  Elsewhere: `strftime("%z")`, `GMT` if it is not 5 characters
/// long or is `+0000`, else `GMT+hh:mm`.
fn gmt_offset_id(offset_secs: i32) -> String {
    let sign = if offset_secs < 0 { '-' } else { '+' };
    let minutes = offset_secs.unsigned_abs() / 60;
    let (hh, mm) = (minutes / 60, minutes % 60);
    if cfg!(target_os = "macos") {
        if offset_secs == 0 {
            return "GMT".to_string();
        }
    } else if hh > 99 || (hh == 0 && mm == 0) {
        return "GMT".to_string();
    }
    format!("GMT{}{:02}:{:02}", sign, hh, mm)
}

/// `TimeZone.parseCustomTimeZone` (JDK 21): `GMT` followed by `+` or `-` and `h`, `hh`,
/// `hmm`, `hhmm`, `h:mm`, `hh:mm`, `h:mm:ss` or `hh:mm:ss` (hours up to 23, minutes and
/// seconds up to 59); the zone's id is `ZoneInfoFile.toCustomID` of the offset
/// (`GMT+05:30`, `GMT+05:30:15`), or `GMT+00:00` / `GMT-00:00` for zero.
fn parse_custom_time_zone(id: &str) -> Option<TimeZone> {
    let rest = id.strip_prefix("GMT")?;
    // a non-ASCII id is rejected below, so its byte length can stand for the UTF-16 one
    if id.len() < 5 {
        return None;
    }
    let b = rest.as_bytes();
    let negative = match b[0] {
        b'-' => true,
        b'+' => false,
        _ => return None,
    };
    let (mut hours, mut minutes, mut num, mut count_delim, mut len) = (0i32, 0i32, 0i32, 0, 0);
    for &c in &b[1..] {
        if c == b':' {
            if count_delim > 1 || len == 0 || len > 2 {
                return None;
            }
            if count_delim == 0 {
                hours = num;
            } else {
                minutes = num;
            }
            count_delim += 1;
            num = 0;
            len = 0;
            continue;
        }
        if !c.is_ascii_digit() {
            return None;
        }
        // Java's int arithmetic; the lengths checked below keep it from mattering
        num = num.wrapping_mul(10).wrapping_add((c - b'0') as i32);
        len += 1;
    }
    match count_delim {
        0 if len <= 2 => {
            hours = num;
            minutes = 0;
            num = 0;
        }
        0 if len <= 4 => {
            hours = num / 100;
            minutes = num % 100;
            num = 0;
        }
        0 => return None,
        1 if len == 2 => {
            minutes = num;
            num = 0;
        }
        1 => return None,
        _ if len != 2 => return None,
        _ => {}
    }
    if hours > 23 || minutes > 59 || num > 59 {
        return None;
    }
    let offset = (hours * 3600 + minutes * 60 + num) * 1000;
    if offset == 0 {
        return Some(TimeZone::fixed(0, if negative { "GMT-00:00" } else { "GMT+00:00" }));
    }
    let offset = if negative { -offset } else { offset };
    Some(TimeZone::fixed(offset, &custom_id(offset)))
}

/// The zone of the Java id at `index` of the generated tables.
fn java_zone(index: usize) -> TimeZone {
    let id = names().ids[index];
    let data = rules::ZONES[rules::ZONE_INDEX[index] as usize];
    // generated data: a parse failure is a bug of the generator, caught by the tests
    let zone = JavaZone::parse(data).unwrap_or(JavaZone { raw_offset: 0, dst_savings: 0, transitions: Vec::new(), last_rule: None });
    TimeZone(Arc::new(Zone { id: id.to_string(), kind: Kind::Java(zone) }))
}

impl JavaZone {
    /// Parse the generated `rawOffset,dstSavings|params|offsets|transitions`.
    fn parse(s: &str) -> Option<JavaZone> {
        let mut parts = s.split('|');
        let (raw, dst) = parts.next()?.split_once(',')?;
        let raw_offset = raw.parse::<i32>().ok()?.checked_mul(1000)?;
        let dst_savings = dst.parse::<i32>().ok()?.checked_mul(1000)?;
        let ints = |p: &str| -> Option<Vec<i32>> {
            if p.is_empty() {
                return Some(Vec::new());
            }
            p.split(',').map(|v| v.parse().ok()).collect()
        };
        let params = ints(parts.next()?)?;
        let offsets: Vec<i32> = ints(parts.next()?)?.into_iter().map(|o| o.checked_mul(1000)).collect::<Option<_>>()?;
        let mut transitions = Vec::new();
        let list = parts.next()?;
        if !list.is_empty() {
            let mut secs: i64 = 0;
            for e in list.split(';') {
                let (delta, packed) = e.split_once(',')?;
                secs = secs.checked_add(i64::from_str_radix(delta, 36).ok()?)?;
                let packed: usize = packed.parse().ok()?;
                let offset = *offsets.get(packed & 0xf)?;
                let dst = packed >> 4;
                let save = if dst == 0 { 0 } else { *offsets.get(dst)? };
                transitions.push((secs.checked_mul(1000)?, offset, save));
            }
        }
        let last_rule = match params.len() {
            0 => None,
            8 => Some(SimpleRule::new(raw_offset, [params[0], params[1], params[2], params[3], 0, params[4], params[5], params[6], params[7], 0], dst_savings)),
            10 => Some(SimpleRule::new(raw_offset, params[..].try_into().ok()?, dst_savings)),
            _ => return None,
        };
        Some(JavaZone { raw_offset, dst_savings, transitions, last_rule })
    }

    /// `ZoneInfo.getOffsets(utc, offsets)`: the total offset and the daylight saving amount.
    fn offsets(&self, utc: i64) -> (i32, i32) {
        if self.transitions.is_empty() {
            return (self.raw_offset, 0);
        }
        // getTransitionIndex: the last transition at or before `utc`; past the last one
        // (strictly) the table no longer applies
        let n = self.transitions.partition_point(|&(t, _, _)| t <= utc);
        let last = self.transitions.len() - 1;
        if n == 0 {
            return (self.raw_offset, 0);
        }
        if n - 1 < last || utc == self.transitions[last].0 {
            let (_, offset, save) = self.transitions[n - 1];
            return (offset, save);
        }
        match &self.last_rule {
            Some(rule) => {
                let dst = rule.offset(utc).wrapping_sub(self.raw_offset);
                (rule.raw_offset.wrapping_add(dst), dst)
            }
            None => {
                let (_, offset, save) = self.transitions[last];
                (offset, save)
            }
        }
    }
}

/// The part of `java.util.SimpleTimeZone` `ZoneInfo` uses for its last rule: the offset at
/// an instant (`getOffsets(long, int[])`; its cache never changes a result).  Months are
/// 0-based, days of week 1 (Sunday) to 7, times in milliseconds.
#[derive(Debug)]
struct SimpleRule {
    raw_offset: i32,
    dst_savings: i32,
    use_daylight: bool,
    start: TransitionRule,
    end: TransitionRule,
}

#[derive(Debug)]
struct TransitionRule {
    mode: i32,
    month: i32,
    day: i32,
    day_of_week: i32,
    time: i32,
    time_mode: i32,
}

/// `SimpleTimeZone`'s rule modes and time modes
const DOM_MODE: i32 = 1;
const DOW_IN_MONTH_MODE: i32 = 2;
const DOW_GE_DOM_MODE: i32 = 3;
const DOW_LE_DOM_MODE: i32 = 4;
const WALL_TIME: i32 = 0;
const UTC_TIME: i32 = 2;

/// Days from 1 Jan 1 (Gregorian, fixed date 1) to 1 Jan 1970: `BaseCalendar`'s fixed dates
/// are epoch days plus this.
const EPOCH_FIXED_DATE: i64 = 719_163;

impl TransitionRule {
    /// `decodeStartRule` / `decodeEndRule` (the parameters are the JDK's own, so the range
    /// checks that throw there are not repeated)
    fn decode(month: i32, mut day: i32, mut day_of_week: i32, time: i32, time_mode: i32) -> TransitionRule {
        let mode = if day_of_week == 0 {
            DOM_MODE
        } else if day_of_week > 0 {
            DOW_IN_MONTH_MODE
        } else {
            day_of_week = -day_of_week;
            if day > 0 {
                DOW_GE_DOM_MODE
            } else {
                day = -day;
                DOW_LE_DOM_MODE
            }
        };
        TransitionRule { mode, month, day, day_of_week, time, time_mode }
    }

    /// `SimpleTimeZone.getTransition`: millis of the rule's day in `year` plus `time_of_day`.
    fn transition(&self, year: i64, time_of_day: i32) -> i64 {
        let month = self.month as i64 + 1;
        let first = days_from_civil(year, month, 1);
        let dow = self.day_of_week as i64;
        let days = match self.mode {
            DOW_IN_MONTH_MODE => {
                let next = if month == 12 { days_from_civil(year + 1, 1, 1) } else { days_from_civil(year, month + 1, 1) };
                let d = if self.day < 0 { next - 1 } else { first };
                nth_day_of_week(self.day as i64, dow, d)
            }
            DOW_GE_DOM_MODE => nth_day_of_week(1, dow, first + self.day as i64 - 1),
            DOW_LE_DOM_MODE => nth_day_of_week(-1, dow, first + self.day as i64 - 1),
            _ => first + self.day as i64 - 1,
        };
        days.wrapping_mul(86_400_000).wrapping_add(time_of_day as i64)
    }
}

/// `BaseCalendar.getNthDayOfWeek` on epoch days: the `nth` `dow` (1 = Sunday) after
/// (`nth` > 0) or before (`nth` < 0) `days`, counting `days` itself.
fn nth_day_of_week(nth: i64, dow: i64, days: i64) -> i64 {
    // getDayOfWeekDateOnOrBefore on fixed dates (fixed date 7 is a Sunday)
    let on_or_before = |fixed: i64| fixed - (fixed - (dow - 1)).rem_euclid(7);
    let fixed = days + EPOCH_FIXED_DATE;
    let n = if nth > 0 { 7 * nth + on_or_before(fixed - 1) } else { 7 * nth + on_or_before(fixed + 7) };
    n - EPOCH_FIXED_DATE
}

impl SimpleRule {
    /// `new SimpleTimeZone(rawOffset, id, startMonth, startDay, startDayOfWeek, startTime,
    /// startTimeMode, endMonth, endDay, endDayOfWeek, endTime, endTimeMode, dstSavings)`
    fn new(raw_offset: i32, p: [i32; 10], dst_savings: i32) -> SimpleRule {
        SimpleRule {
            raw_offset,
            dst_savings,
            use_daylight: p[1] != 0 && p[6] != 0,
            start: TransitionRule::decode(p[0], p[1], p[2], p[3], p[4]),
            end: TransitionRule::decode(p[5], p[6], p[7], p[8], p[9]),
        }
    }

    /// `SimpleTimeZone.getOffsets(date, null)` (startYear 0: every year has the rule)
    fn offset(&self, date: i64) -> i32 {
        if !self.use_daylight {
            return self.raw_offset;
        }
        let local_days = date.wrapping_add(self.raw_offset as i64).div_euclid(86_400_000);
        // the year in local standard time, in the Julian calendar before the cutover
        let (year, _, _) = hybrid_civil_from_days(local_days);
        if year < 0 {
            return self.raw_offset;
        }
        let start = |y: i64| {
            let mut time = self.start.time;
            if self.start.time_mode != UTC_TIME {
                time = time.wrapping_sub(self.raw_offset);
            }
            self.start.transition(y, time)
        };
        let end = |y: i64| {
            let mut time = self.end.time;
            if self.end.time_mode != UTC_TIME {
                time = time.wrapping_sub(self.raw_offset);
            }
            if self.end.time_mode == WALL_TIME {
                time = time.wrapping_sub(self.dst_savings);
            }
            self.end.transition(y, time)
        };
        let (s, e) = (start(year), end(year));
        let dst = if s <= e {
            date >= s && date < e
        } else if date < e {
            date >= start(year - 1)
        } else if date >= s {
            date < end(year + 1)
        } else {
            false
        };
        if dst {
            self.raw_offset.wrapping_add(self.dst_savings)
        } else {
            self.raw_offset
        }
    }
}

/// Read the TZif file of a zone name from the system's zoneinfo directories.
fn load_tzif(id: &str) -> Option<Tzif> {
    if id.is_empty() || id.starts_with('/') || id.split('/').any(|p| p == "..") {
        return None;
    }
    load_tzif_relative(id)
}

/// The first of the zoneinfo directories that has a TZif file `name` (which may contain
/// `..`, as the C library allows).
fn load_tzif_relative(name: &str) -> Option<Tzif> {
    ZONEINFO_DIRS.iter().find_map(|dir| read_tzif_file(&Path::new(dir).join(name)).and_then(|b| parse_tzif(&b)))
}

const ZONEINFO_DIRS: [&str; 4] =
    ["/usr/share/zoneinfo", "/var/db/timezone/zoneinfo", "/usr/lib/zoneinfo", "/usr/share/lib/zoneinfo"];

/// The largest file read as TZif data.  The C library reads TZif into a fixed buffer, and
/// real files are far smaller (the largest in tzdata is under 4 KiB); the limit keeps a
/// `TZ` such as `/dev/zero` from reading forever.
const MAX_TZIF_SIZE: u64 = 256 * 1024;

/// The contents of `path` if it is a regular file of at most [`MAX_TZIF_SIZE`] bytes
/// (a device or a FIFO such as `/dev/stdin` is not read: it could block or never end).
fn read_tzif_file(path: &Path) -> Option<Vec<u8>> {
    use std::io::Read;
    let file = std::fs::File::open(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(MAX_TZIF_SIZE + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > MAX_TZIF_SIZE {
        return None;
    }
    Some(bytes)
}

/// The zone the C library uses for `TZ` = `tz_env` (unset: `/etc/localtime`): a zoneinfo
/// file by name or path, else a POSIX rule, else UTC.  As in the C libraries: an empty `TZ`
/// is UTC; a leading `:` is dropped, and after it only a file is looked for (macOS; glibc
/// also reads a POSIX rule, and takes `/etc/localtime` for a lone `:`).
fn libc_zone(tz_env: Option<&str>) -> TimeZone {
    if let Some(tz) = tz_env {
        if tz.is_empty() {
            return TimeZone::utc();
        }
        let (name, colon) = match tz.strip_prefix(':') {
            Some(n) => (n, true),
            None => (tz, false),
        };
        if !(name.is_empty() && colon && cfg!(target_os = "linux")) {
            if name.starts_with('/') {
                let tzif = read_tzif_file(Path::new(name)).and_then(|b| parse_tzif(&b));
                if let Some(t) = tzif {
                    return TimeZone(Arc::new(Zone { id: zone_id_of(Path::new(name)), kind: Kind::Tzif(t) }));
                }
            } else if !name.is_empty() {
                if let Some(t) = load_tzif_relative(name) {
                    return TimeZone(Arc::new(Zone { id: name.to_string(), kind: Kind::Tzif(t) }));
                }
            }
            if !colon || cfg!(target_os = "linux") {
                if let Some(z) = TimeZone::from_posix(name) {
                    return z;
                }
            }
            return TimeZone::utc();
        }
    }
    let localtime = Path::new("/etc/localtime");
    if let Some(tzif) = read_tzif_file(localtime).and_then(|b| parse_tzif(&b)) {
        let id = std::fs::read_link(localtime).map(|p| zone_id_of(&p)).unwrap_or_else(|_| "Local".to_string());
        return TimeZone(Arc::new(Zone { id, kind: Kind::Tzif(tzif) }));
    }
    TimeZone::utc()
}

/// `/usr/share/zoneinfo/Europe/Berlin` -> `Europe/Berlin`
fn zone_id_of(path: &Path) -> String {
    let s = path.to_string_lossy();
    match s.rfind("zoneinfo/") {
        Some(i) => s[i + "zoneinfo/".len()..].to_string(),
        None => PathBuf::from(s.as_ref()).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_else(|| "Local".to_string()),
    }
}

/// The JDK's native `getPlatformTimeZoneID()`: on Linux the first line of `/etc/timezone`;
/// then the part after `zoneinfo/` of the `/etc/localtime` symlink; for a copied
/// `/etc/localtime`, the zoneinfo file with the same contents.
fn platform_zone_id() -> Option<String> {
    #[cfg(target_os = "linux")]
    if let Ok(s) = std::fs::read_to_string("/etc/timezone") {
        let line = s.split('\n').next().unwrap_or("");
        if !line.is_empty() {
            return Some(line.to_string());
        }
    }
    let localtime = Path::new("/etc/localtime");
    let meta = std::fs::symlink_metadata(localtime).ok()?;
    if meta.file_type().is_symlink() {
        if let Ok(link) = std::fs::read_link(localtime) {
            let link = collapse_path(&link.to_string_lossy());
            if let Some(i) = link.find("zoneinfo/") {
                return Some(link[i + "zoneinfo/".len()..].to_string());
            }
        }
    }
    let bytes = read_tzif_file(localtime)?;
    let dir = Path::new("/usr/share/zoneinfo");
    // the JDK looks at the popular zones first
    for popular in ["UTC", "GMT"] {
        if read_tzif_file(&dir.join(popular)).is_some_and(|b| b == bytes) {
            return Some(popular.to_string());
        }
    }
    find_zoneinfo_file(&bytes, dir, "", 0)
}

/// `removeDuplicateSlashes` and `collapse` of the JDK: drop `//`, `/./` and `x/../`.
fn collapse_path(p: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    for c in p.split('/') {
        match c {
            "" | "." => {}
            ".." if out.last().is_some_and(|l| *l != "..") => {
                out.pop();
            }
            _ => out.push(c),
        }
    }
    let joined = out.join("/");
    if p.starts_with('/') {
        format!("/{}", joined)
    } else {
        joined
    }
}

/// The JDK's `findZoneinfoFile`: the first file under `dir` (in name order; the JDK uses
/// `readdir` order) with the contents `bytes`, skipping `ROC`, `posixrules` and `localtime`.
fn find_zoneinfo_file(bytes: &[u8], dir: &Path, prefix: &str, depth: usize) -> Option<String> {
    if depth > 8 {
        return None;
    }
    let mut entries: Vec<_> = std::fs::read_dir(dir).ok()?.filter_map(|e| e.ok()).collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || name == "ROC" || name == "posixrules" || name == "localtime" {
            continue;
        }
        let id = if prefix.is_empty() { name.clone() } else { format!("{}/{}", prefix, name) };
        let path = e.path();
        if path.is_dir() {
            if let Some(found) = find_zoneinfo_file(bytes, &path, &id, depth + 1) {
                return Some(found);
            }
        } else if std::fs::metadata(&path).is_ok_and(|m| m.len() == bytes.len() as u64) && std::fs::read(&path).is_ok_and(|b| b == bytes) {
            return Some(id);
        }
    }
    None
}

////////////////////////////////////////////////////////////////
// Names and locale data (generated tables)
////////////////////////////////////////////////////////////////

use super::locale::Locale;
use super::time_zone_names as tables;
use super::time_zone_rules as rules;
use std::collections::HashMap;

/// The generated tables, split up once.
struct Names {
    ids: Vec<&'static str>,
    pool: Vec<&'static str>,
    /// locale key -> index into `tables::TABLES`
    tables: HashMap<&'static str, usize>,
    /// locale key -> short months and zero digit, where they differ from `en_US`
    formats: HashMap<&'static str, ([&'static str; 12], char)>,
}

fn names() -> &'static Names {
    static NAMES: OnceLock<Names> = OnceLock::new();
    NAMES.get_or_init(|| {
        let mut by_locale = HashMap::new();
        for (i, (locales, _)) in tables::TABLES.iter().enumerate() {
            for l in locales.split(' ') {
                by_locale.insert(l, i);
            }
        }
        let mut formats = HashMap::new();
        for (locales, months, zero) in tables::FORMATS {
            let mut m = MONTH_NAMES;
            for (slot, name) in m.iter_mut().zip(months.split('|')) {
                *slot = name;
            }
            for l in locales.split(' ') {
                formats.insert(l, (m, *zero));
            }
        }
        Names { ids: tables::IDS.split('\n').collect(), pool: tables::POOL.split('\n').collect(), tables: by_locale, formats }
    })
}

impl Names {
    fn id_index(&self, id: &str) -> Option<usize> {
        self.ids.binary_search(&id).ok()
    }

    /// The locale whose data the JDK uses for `locale`: the first of its fallback
    /// candidates the JDK has data for (`de-US` -> `de`, `zh-SG` -> `zh-Hans-SG`, unknown ->
    /// the root locale).  `for_names` selects the zone name provider's stricter view of
    /// Chinese (checked on Java 21): a Chinese locale whose script `ResourceBundle.Control`
    /// cannot infer (`zh_MY`) has the root locale's zone names but still the Chinese month
    /// names.  The JDK's resolution has more such cases (`zh-Hans-TW` gets the names of
    /// `zh-Hans-HK`); this follows the plain fallback chain for them.
    fn resolve(&self, locale: &Locale, for_names: bool) -> &'static str {
        self.resolve_depth(locale, for_names, 0)
    }

    fn resolve_depth(&self, locale: &Locale, for_names: bool, depth: usize) -> &'static str {
        let (l, s, c, v) = (&locale.language, &locale.script, &locale.country, &locale.variant);
        let exact = format!("{}-{}-{}-{}", l, s, c, v);
        // ResourceBundle.Control adds the script of Chinese for the regions it knows
        let script = match (l.as_str(), s.is_empty(), c.as_str()) {
            ("zh", true, "TW" | "HK" | "MO") => "Hant",
            ("zh", true, "CN" | "SG" | "") => "Hans",
            ("zh", true, _) if for_names => {
                return self.tables.get_key_value(exact.as_str()).map(|(k, _)| *k).unwrap_or("---");
            }
            _ => s.as_str(),
        };
        let candidates = [
            exact.clone(),
            format!("{}-{}-{}-", l, s, c),
            format!("{}-{}-{}-", l, script, c),
            format!("{}-{}--", l, script),
            format!("{}--{}-", l, c),
            format!("{}---", l),
        ];
        // the month names and digits of a locale the JDK has no data for but whose CLDR
        // language alias it has are the alias's (`CLDRLocaleProviderAdapter.applyAliases`;
        // checked on Java 21: `sh` has the months of `sr-Latn`, `sh_RS` the root ones).  The
        // zone names of such languages are recorded in the tables (`sh---`: those of
        // `sr-Latn`; `scr---`: the root ones but for `Antarctica/Troll`).
        if !for_names && depth == 0 {
            let tag: Vec<&str> = exact.split('-').filter(|p| !p.is_empty()).collect();
            if let Ok(i) = LANGUAGE_ALIASES.binary_search_by_key(&tag.join("-").as_str(), |a| a.0) {
                if !self.formats.contains_key(exact.as_str()) {
                    return self.resolve_depth(&Locale::from_tag(LANGUAGE_ALIASES[i].1), for_names, depth + 1);
                }
            }
        }
        for k in &candidates {
            if let Some((key, _)) = self.tables.get_key_value(k.as_str()) {
                return key;
            }
        }
        "---"
    }

    fn short_name(&self, id: &str, daylight: bool, locale: &Locale) -> Option<&'static str> {
        let slot = self.id_index(id)? * 2 + daylight as usize;
        let table = self.tables.get(self.resolve(locale, true)).map(|&t| tables::TABLES[t].1).unwrap_or(&[]);
        let pool_index = match table.binary_search_by_key(&(slot as u16), |&(s, _)| s) {
            Ok(k) => table[k].1,
            Err(_) => tables::BASE[slot],
        };
        self.pool.get(pool_index as usize).copied()
    }
}

/// CLDR's language aliases the JDK applies (`CLDRBaseLocaleDataMetaInfo.getLanguageAliasMap`
/// of Java 21.0.10), those whose key a `Locale` of language and country can have and whose
/// target is a plain locale; sorted by key.
const LANGUAGE_ALIASES: &[(&str, &str)] = &[
    ("aam", "aas"), ("adp", "dz"), ("agp", "apf"), ("ais", "ami"), ("ajt", "aeb"), ("asd", "snz"),
    ("aue", "ktz"), ("ayx", "nun"), ("baz", "nvo"), ("bgm", "bcg"), ("bhk", "fbl"), ("bic", "bir"),
    ("bjd", "drl"), ("bjq", "bzc"), ("bkb", "ebk"), ("blg", "iba"), ("btb", "beb"), ("ccq", "rki"),
    ("cjr", "mom"), ("cka", "cmr"), ("cmk", "xch"), ("cnr", "sr-ME"), ("coy", "pij"), ("cqu", "quh"),
    ("daf", "dnj"), ("dap", "njz"), ("dit", "dif"), ("djl", "dze"), ("dkl", "aqd"), ("drh", "mn"),
    ("drr", "kzk"), ("drw", "fa-AF"), ("dud", "uth"), ("duj", "dwu"), ("dwl", "dbt"), ("elp", "amq"),
    ("gav", "dev"), ("gbc", "wny"), ("gfx", "vaj"), ("ggn", "gvr"), ("ggo", "esg"), ("ggr", "gtu"),
    ("gio", "aou"), ("gli", "kzk"), ("gti", "nyc"), ("guv", "duz"), ("hrr", "jal"), ("ibi", "opa"),
    ("ill", "ilm"), ("ilw", "gal"), ("izi", "eza"), ("jar", "jgk"), ("jeg", "oyb"), ("jw", "jv"),
    ("kdv", "zkd"), ("kgc", "tdf"), ("kgd", "ncq"), ("kgh", "kml"), ("koj", "kwv"), ("kpp", "jkm"),
    ("krm", "bmf"), ("ktr", "dtp"), ("kvs", "gdj"), ("kwq", "yam"), ("kxe", "tvd"), ("kxl", "kru"),
    ("kzh", "dgl"), ("kzj", "dtp"), ("kzt", "dtp"), ("lak", "ksp"), ("leg", "enl"), ("lii", "raq"),
    ("llo", "ngt"), ("lmm", "rmx"), ("meg", "cir"), ("mgx", "jbk"), ("mnt", "wnn"), ("mo", "ro"),
    ("mof", "xnt"), ("mst", "mry"), ("mwd", "dmw"), ("mwj", "vaj"), ("myd", "aog"), ("myt", "mry"),
    ("nad", "xny"), ("nbf", "nru"), ("nbx", "ekc"), ("ncp", "kdz"), ("nln", "azd"), ("nlr", "nrk"),
    ("nns", "nbr"), ("nnx", "ngv"), ("nts", "pij"), ("nxu", "bpp"), ("oun", "vaj"), ("pat", "kxr"),
    ("pcr", "adx"), ("pmc", "huw"), ("pmu", "phr"), ("ppa", "bfy"), ("ppr", "lcq"), ("pry", "prt"),
    ("puz", "pub"), ("rmr", "emx"), ("sap", "aqt"), ("sca", "hle"), ("scc", "sr"), ("scr", "hr"),
    ("sgl", "isk"), ("sgn-BR", "bzs"), ("sgn-CO", "csn"), ("sgn-DE", "gsg"), ("sgn-DK", "dsl"),
    ("sgn-ES", "ssp"), ("sgn-FR", "fsl"), ("sgn-GB", "bfi"), ("sgn-GR", "gss"), ("sgn-IE", "isg"),
    ("sgn-IT", "ise"), ("sgn-JP", "jsl"), ("sgn-MX", "mfs"), ("sgn-NI", "ncs"), ("sgn-NL", "dse"),
    ("sgn-NO", "nsi"), ("sgn-PT", "psr"), ("sgn-SE", "swl"), ("sgn-US", "ase"), ("sgn-ZA", "sfs"),
    ("sh", "sr-Latn"), ("skk", "oyb"), ("smd", "kmb"), ("snb", "iba"), ("sul", "sgd"), ("sum", "ulw"),
    ("tdu", "dtp"), ("tgg", "bjp"), ("thc", "tpo"), ("thw", "ola"), ("thx", "oyb"), ("tid", "itd"),
    ("tie", "ras"), ("tkk", "twm"), ("tl", "fil"), ("tlw", "weo"), ("tmp", "tyj"), ("tne", "kak"),
    ("tnf", "fa-AF"), ("tsf", "taj"), ("unp", "wro"), ("uok", "ema"), ("wgw", "wgb"), ("wit", "nol"),
    ("wiw", "nwo"), ("xba", "cax"), ("xia", "acn"), ("xkh", "waw"), ("xrq", "dmw"), ("xsj", "suj"),
    ("ybd", "rki"), ("yen", "ynq"), ("yiy", "yrm"), ("yma", "lrr"), ("ymt", "mtm"), ("yos", "zom"),
    ("yuu", "yug"), ("zir", "scv"),
];

/// What `SimpleDateFormat` takes from its locale besides the zone names: the short month
/// names (`MMM`) and the zero digit of its numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DateFormatSymbols {
    pub short_months: [&'static str; 12],
    pub zero_digit: char,
}

impl DateFormatSymbols {
    /// The symbols of `locale` (resolved as the JDK does).
    pub fn of(locale: &Locale) -> DateFormatSymbols {
        let n = names();
        match n.formats.get(n.resolve(locale, false)) {
            Some(&(short_months, zero_digit)) => DateFormatSymbols { short_months, zero_digit },
            None => DateFormatSymbols { short_months: MONTH_NAMES, zero_digit: '0' },
        }
    }

    /// `SimpleDateFormat.zeroPaddingNumber(value, min, max)`: `value` (non-negative) with
    /// at least `min` and at most `max` digits (the low ones), in the locale's digits.
    pub fn number(&self, value: i64, min: usize, max: usize) -> String {
        let s = value.to_string();
        let s = if s.len() > max { &s[s.len() - max..] } else { &s };
        let mut out = String::new();
        for _ in s.len()..min {
            out.push(self.zero_digit);
        }
        for b in s.bytes() {
            let digit = if b.is_ascii_digit() { char::from_u32(self.zero_digit as u32 + (b - b'0') as u32) } else { None };
            out.push(digit.unwrap_or(b as char));
        }
        out
    }
}

////////////////////////////////////////////////////////////////
// TZif
////////////////////////////////////////////////////////////////

fn be_u32(b: &[u8], at: usize) -> Option<u32> {
    let s = b.get(at..at + 4)?;
    Some(u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
}

fn be_i64(b: &[u8], at: usize) -> Option<i64> {
    let s = b.get(at..at + 8)?;
    Some(i64::from_be_bytes([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]]))
}

struct Header {
    isutcnt: usize,
    isstdcnt: usize,
    leapcnt: usize,
    timecnt: usize,
    typecnt: usize,
    charcnt: usize,
}

fn parse_header(b: &[u8], at: usize) -> Option<(u8, Header)> {
    if b.get(at..at + 4)? != b"TZif" {
        return None;
    }
    let version = *b.get(at + 4)?;
    let c = |i: usize| be_u32(b, at + 20 + i * 4).map(|v| v as usize);
    Some((version, Header { isutcnt: c(0)?, isstdcnt: c(1)?, leapcnt: c(2)?, timecnt: c(3)?, typecnt: c(4)?, charcnt: c(5)? }))
}

fn parse_tzif(b: &[u8]) -> Option<Tzif> {
    let (version, h1) = parse_header(b, 0)?;
    let v1_len = h1.timecnt * 5 + h1.typecnt * 6 + h1.charcnt + h1.leapcnt * 8 + h1.isstdcnt + h1.isutcnt;
    if version < b'2' {
        return parse_block(b, 44, &h1, 4, None);
    }
    let at2 = 44 + v1_len;
    let (_, h2) = parse_header(b, at2)?;
    let body = at2 + 44;
    let len2 = h2.timecnt * 9 + h2.typecnt * 6 + h2.charcnt + h2.leapcnt * 12 + h2.isstdcnt + h2.isutcnt;
    let footer = b.get(body + len2..).and_then(|f| {
        let f = f.strip_prefix(b"\n")?;
        let end = f.iter().position(|&c| c == b'\n')?;
        std::str::from_utf8(&f[..end]).ok().and_then(PosixTz::parse)
    });
    parse_block(b, body, &h2, 8, footer)
}

fn parse_block(b: &[u8], at: usize, h: &Header, time_size: usize, footer: Option<PosixTz>) -> Option<Tzif> {
    let mut p = at;
    // the counts come from the file: never reserve more than the input could hold
    let mut transitions = Vec::with_capacity(h.timecnt.min(b.len() / time_size));
    for _ in 0..h.timecnt {
        let t = if time_size == 8 { be_i64(b, p)? } else { be_u32(b, p)? as i32 as i64 };
        transitions.push(t);
        p += time_size;
    }
    let indices = b.get(p..p + h.timecnt)?.to_vec();
    p += h.timecnt;
    let type_bytes = b.get(p..p + h.typecnt * 6)?;
    p += h.typecnt * 6;
    let chars = b.get(p..p + h.charcnt)?;
    let mut types = Vec::with_capacity(type_bytes.len() / 6);
    for t in type_bytes.chunks_exact(6) {
        let utoff = i32::from_be_bytes([t[0], t[1], t[2], t[3]]);
        let idx = t[5] as usize;
        let name = chars.get(idx..).map(|c| {
            let end = c.iter().position(|&x| x == 0).unwrap_or(c.len());
            String::from_utf8_lossy(&c[..end]).into_owned()
        })?;
        types.push(LocalType { utoff, is_dst: t[4] != 0, abbrev: name });
    }
    if types.is_empty() && footer.is_none() {
        return None;
    }
    if indices.iter().any(|&i| i as usize >= types.len()) {
        return None;
    }
    Some(Tzif { transitions, indices, types, footer })
}

impl Tzif {
    fn lookup(&self, secs: i64) -> LocalType {
        let past_end = self.transitions.last().map(|&last| secs >= last).unwrap_or(true);
        if past_end {
            if let Some(f) = &self.footer {
                return f.lookup(secs);
            }
        }
        if self.types.is_empty() {
            return LocalType { utoff: 0, is_dst: false, abbrev: "UTC".to_string() };
        }
        // index of the last transition <= secs
        let n = self.transitions.partition_point(|&t| t <= secs);
        if n == 0 {
            // before the first transition: the first standard time type
            return self.types.iter().find(|t| !t.is_dst).unwrap_or(&self.types[0]).clone();
        }
        self.types[self.indices[n - 1] as usize].clone()
    }

    fn raw_offset_secs(&self) -> i32 {
        if let Some(f) = &self.footer {
            return f.std.utoff;
        }
        for &i in self.indices.iter().rev() {
            let t = &self.types[i as usize];
            if !t.is_dst {
                return t.utoff;
            }
        }
        self.types.iter().find(|t| !t.is_dst).or(self.types.first()).map(|t| t.utoff).unwrap_or(0)
    }
}

////////////////////////////////////////////////////////////////
// POSIX TZ rules
////////////////////////////////////////////////////////////////

#[derive(Debug, Clone)]
struct PosixTz {
    std: LocalType,
    dst: Option<(LocalType, RuleDate, RuleDate)>,
}

#[derive(Debug, Clone)]
struct RuleDate {
    kind: RuleKind,
    time: i64, // seconds after local midnight
}

#[derive(Debug, Clone)]
enum RuleKind {
    /// `Jn`: day 1-365, 29 Feb never counted
    Julian(i64),
    /// `n`: day 0-365, 29 Feb counted
    ZeroBased(i64),
    /// `Mm.w.d`
    Month { month: i64, week: i64, weekday: i64 },
}

struct Scanner<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> Scanner<'a> {
    fn peek(&self) -> Option<u8> {
        self.b.get(self.i).copied()
    }

    fn eat(&mut self, c: u8) -> bool {
        if self.peek() == Some(c) {
            self.i += 1;
            true
        } else {
            false
        }
    }

    fn name(&mut self) -> Option<String> {
        let start = self.i;
        if self.eat(b'<') {
            while self.peek()? != b'>' {
                self.i += 1;
            }
            let s = std::str::from_utf8(&self.b[start + 1..self.i]).ok()?.to_string();
            self.i += 1;
            return Some(s);
        }
        // tzcode's getzname (macOS): anything up to a digit, ',', '-' or '+', even nothing
        // (`TZ=Etc/GMT+14` is the name `Etc/GMT` and the offset +14)
        while matches!(self.peek(), Some(c) if !c.is_ascii_digit() && !matches!(c, b',' | b'-' | b'+')) {
            self.i += 1;
        }
        Some(String::from_utf8_lossy(&self.b[start..self.i]).into_owned())
    }

    fn number(&mut self) -> Option<i64> {
        let start = self.i;
        let mut v: i64 = 0;
        while let Some(c) = self.peek() {
            if !c.is_ascii_digit() {
                break;
            }
            v = v.checked_mul(10)?.checked_add((c - b'0') as i64)?;
            self.i += 1;
        }
        if self.i == start {
            None
        } else {
            Some(v)
        }
    }

    /// `[+-]hh[:mm[:ss]]` in seconds
    fn time(&mut self) -> Option<i64> {
        let neg = if self.eat(b'-') {
            true
        } else {
            self.eat(b'+');
            false
        };
        // RFC 8536 section 3.3.1 extends POSIX hours to -167..=167; anything larger (or a
        // minute over 59, a second over 60) makes the whole TZ string invalid, which also keeps the
        // arithmetic below and the `as i32` offsets in range.
        let hours = self.number()?;
        if hours > 167 {
            return None;
        }
        let mut secs = hours * 3600;
        if self.eat(b':') {
            let minutes = self.number()?;
            if minutes > 59 {
                return None;
            }
            secs += minutes * 60;
            if self.eat(b':') {
                // 60 for a leap second, as tzcode's getsecs allows
                let seconds = self.number()?;
                if seconds > 60 {
                    return None;
                }
                secs += seconds;
            }
        }
        Some(if neg { -secs } else { secs })
    }

    fn rule(&mut self) -> Option<RuleDate> {
        let kind = if self.eat(b'M') {
            let month = self.number()?;
            if !self.eat(b'.') {
                return None;
            }
            let week = self.number()?;
            if !self.eat(b'.') {
                return None;
            }
            let weekday = self.number()?;
            if !(1..=12).contains(&month) || !(1..=5).contains(&week) || !(0..=6).contains(&weekday) {
                return None;
            }
            RuleKind::Month { month, week, weekday }
        } else if self.eat(b'J') {
            let n = self.number()?;
            if !(1..=365).contains(&n) {
                return None;
            }
            RuleKind::Julian(n)
        } else {
            let n = self.number()?;
            if !(0..=365).contains(&n) {
                return None;
            }
            RuleKind::ZeroBased(n)
        };
        let time = if self.eat(b'/') { self.time()? } else { 2 * 3600 };
        Some(RuleDate { kind, time })
    }
}

impl PosixTz {
    fn parse(s: &str) -> Option<PosixTz> {
        let mut sc = Scanner { b: s.as_bytes(), i: 0 };
        let std_name = sc.name()?;
        let std_off = -sc.time()?;
        let std = LocalType { utoff: std_off as i32, is_dst: false, abbrev: std_name };
        if sc.peek().is_none() {
            return Some(PosixTz { std, dst: None });
        }
        let dst_name = sc.name()?;
        let dst_off = match sc.peek() {
            Some(b',') | None => std_off + 3600,
            _ => -sc.time()?,
        };
        let dst = LocalType { utoff: dst_off as i32, is_dst: true, abbrev: dst_name };
        if sc.peek().is_none() {
            // no rule given: the traditional US default
            let start = RuleDate { kind: RuleKind::Month { month: 3, week: 2, weekday: 0 }, time: 7200 };
            let end = RuleDate { kind: RuleKind::Month { month: 11, week: 1, weekday: 0 }, time: 7200 };
            return Some(PosixTz { std, dst: Some((dst, start, end)) });
        }
        if !sc.eat(b',') {
            return None;
        }
        let start = sc.rule()?;
        if !sc.eat(b',') {
            return None;
        }
        let end = sc.rule()?;
        if sc.peek().is_some() {
            return None;
        }
        Some(PosixTz { std, dst: Some((dst, start, end)) })
    }

    fn lookup(&self, secs: i64) -> LocalType {
        let (dst, start, end) = match &self.dst {
            Some(d) => d,
            None => return self.std.clone(),
        };
        let (year, _, _) = civil_from_days((secs + self.std.utoff as i64).div_euclid(86400));
        // the transitions of the neighbouring years matter around new year
        for y in [year - 1, year, year + 1] {
            let s = start.local_secs(y) - self.std.utoff as i64;
            let e = end.local_secs(y) - dst.utoff as i64;
            if s <= e {
                if s <= secs && secs < e {
                    return dst.clone();
                }
            } else {
                // southern hemisphere: daylight time spans new year
                let next_e = end.local_secs(y + 1) - dst.utoff as i64;
                if s <= secs && secs < next_e {
                    return dst.clone();
                }
            }
        }
        self.std.clone()
    }
}

impl RuleDate {
    /// Seconds since the epoch of this rule in `year`, read as if local time were UTC.
    fn local_secs(&self, year: i64) -> i64 {
        let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
        let jan1 = days_from_civil(year, 1, 1);
        let day = match self.kind {
            RuleKind::Julian(n) => jan1 + (n - 1) + if leap && n >= 60 { 1 } else { 0 },
            RuleKind::ZeroBased(n) => jan1 + n,
            RuleKind::Month { month, week, weekday } => {
                let first = days_from_civil(year, month, 1);
                let first_wd = weekday_from_days(first);
                let mut d = first + (weekday - first_wd).rem_euclid(7) + (week - 1) * 7;
                let next_month = if month == 12 { days_from_civil(year + 1, 1, 1) } else { days_from_civil(year, month + 1, 1) };
                while d >= next_month {
                    d -= 7;
                }
                d
            }
        };
        day * 86400 + self.time
    }
}

/// `getenv("TZ")` as the JDK uses it: the bytes, whatever they are.  A value that is not
/// UTF-8 is still a (non-empty) id, decoded lossily here; no zone matches it and the C
/// library cannot load it either, so the default becomes `GMT`, as in the JDK.
fn tz_env_value(v: Option<std::ffi::OsString>) -> Option<String> {
    v.map(|v| v.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2000, 3, 1), 11017);
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(11016), (2000, 2, 29));
        assert_eq!(civil_from_days(-1), (1969, 12, 31));
        assert_eq!(weekday_from_days(0), 4); // Thursday
        assert_eq!(weekday_from_days(-1), 3);
        for d in (-800_000..800_000).step_by(997) {
            let (y, m, dd) = civil_from_days(d);
            assert_eq!(days_from_civil(y, m, dd), d);
            let (y, m, dd) = julian_civil_from_days(d);
            assert_eq!(julian_days_from_civil(y, m, dd), d);
        }
        // the cutover: 4 Oct 1582 Julian is the day before 15 Oct 1582 Gregorian
        assert_eq!(days_from_civil(1582, 10, 15), GREGORIAN_CUTOVER_DAYS);
        assert_eq!(julian_days_from_civil(1582, 10, 4), GREGORIAN_CUTOVER_DAYS - 1);
        assert_eq!(hybrid_civil_from_days(GREGORIAN_CUTOVER_DAYS - 1), (1582, 10, 4));
        assert_eq!(julian_civil_from_days(julian_days_from_civil(1, 1, 1)), (1, 1, 1));
        assert_eq!(julian_days_from_civil(1, 1, 1), days_from_civil(0, 12, 30));
        // the missing days 5..14 Oct 1582 resolve to the Julian reading (15..24 Oct)
        assert_eq!(hybrid_days_from_fields(1582, 10, 10, 0), days_from_civil(1582, 10, 20));
        assert_eq!(hybrid_days_from_fields(1500, 2, 29, 0), julian_days_from_civil(1500, 2, 29));
        assert_eq!(era_year(0), 1);
        assert_eq!(era_year(-1), 2);
    }

    /// Out of range numbers make a TZ string invalid instead of overflowing.
    #[test]
    fn posix_rules_are_range_checked() {
        for bad in [
            "EST99999999999999999",
            "EST168",
            "EST5:60",
            "EST5:00:61",
            "EST5EDT,J9223372036854775807,M11.1.0",
            "EST5EDT,J0,M11.1.0",
            "EST5EDT,J366,M11.1.0",
            "EST5EDT,366,M11.1.0",
            "EST5EDT,M3.2.0/9999999999999,M11.1.0",
            "EST5EDT9999999999,M3.2.0,M11.1.0",
        ] {
            assert!(TimeZone::from_posix(bad).is_none(), "{}", bad);
        }
        let z = TimeZone::from_posix("EST5EDT,J60/167,0/-167:59:59").unwrap();
        for m in [i64::MIN, -1, 0, 1, i64::MAX] {
            z.fields(m);
        }
        let z = TimeZone::from_posix("<+0330>-3:30").unwrap();
        assert_eq!(z.offset_at(0), 12_600_000);
    }

    /// Header counts larger than the data are rejected without reserving for them.
    #[test]
    fn tzif_counts_beyond_the_data() {
        let mut b = b"TZif2".to_vec();
        b.resize(44, 0);
        b[32..36].copy_from_slice(&0xffff_fff0u32.to_be_bytes()); // timecnt
        assert!(TimeZone::from_tzif("x", &b).is_none());
        let mut b = b"TZif\0".to_vec();
        b.resize(44, 0);
        b[32..36].copy_from_slice(&0xffff_fff0u32.to_be_bytes());
        b[36..40].copy_from_slice(&0xffff_fff0u32.to_be_bytes()); // typecnt
        assert!(TimeZone::from_tzif("x", &b).is_none());
    }

    #[test]
    fn fixed_zones() {
        let utc = TimeZone::utc();
        assert_eq!(utc.id(), "UTC");
        assert_eq!(utc.offset_at(0), 0);
        assert!(!utc.in_daylight_time(0));
        let f = utc.fields(951_827_696_789); // 2000-02-29T12:34:56.789Z
        assert_eq!((f.year, f.month, f.day, f.hour, f.minute, f.second, f.millisecond, f.weekday), (2000, 2, 29, 12, 34, 56, 789, 2));
        let z = TimeZone::fixed(-5 * 3_600_000, "Offset");
        assert_eq!(z.raw_offset(), -18_000_000);
        let f = z.fields(0);
        assert_eq!((f.year, f.month, f.day, f.hour), (1969, 12, 31, 19));
        assert_eq!(TimeZone::fixed(0, "UTC"), TimeZone::utc());
        assert_ne!(z, TimeZone::utc());
    }

    #[test]
    fn posix_rules() {
        let ny = TimeZone::from_posix("EST5EDT,M3.2.0,M11.1.0").unwrap();
        // 2024-01-15T12:00:00Z
        let winter = ny.info_at(1_705_320_000_000);
        assert_eq!((winter.offset_millis, winter.is_dst, winter.abbrev.as_str()), (-18_000_000, false, "EST"));
        // 2024-07-15T12:00:00Z
        let summer = ny.info_at(1_721_044_800_000);
        assert_eq!((summer.offset_millis, summer.is_dst, summer.abbrev.as_str()), (-14_400_000, true, "EDT"));
        // spring forward 2024-03-10 07:00:00Z
        assert!(!ny.in_daylight_time(1_710_054_000_000 - 1));
        assert!(ny.in_daylight_time(1_710_054_000_000));
        // fall back 2024-11-03 06:00:00Z
        assert!(ny.in_daylight_time(1_730_613_600_000 - 1));
        assert!(!ny.in_daylight_time(1_730_613_600_000));
        assert_eq!(ny.raw_offset(), -18_000_000);

        // southern hemisphere, daylight time spans new year
        let syd = TimeZone::from_posix("AEST-10AEDT,M10.1.0,M4.1.0/3").unwrap();
        assert!(syd.in_daylight_time(1_705_320_000_000));
        assert!(!syd.in_daylight_time(1_721_044_800_000));
        assert_eq!(syd.info_at(1_705_320_000_000).offset_millis, 39_600_000);

        let fixed = TimeZone::from_posix("<+03>-3").unwrap();
        let i = fixed.info_at(0);
        assert_eq!((i.offset_millis, i.is_dst, i.abbrev.as_str()), (10_800_000, false, "+03"));
        assert!(TimeZone::from_posix("garbage!").is_none());
    }

    #[test]
    fn tzif_v1_and_v2() {
        // hand-built TZif: one transition at t=1000 from STD(+1h) to DST(+2h)
        fn block(time_size: usize) -> Vec<u8> {
            let mut b = Vec::new();
            if time_size == 8 {
                b.extend_from_slice(&1000i64.to_be_bytes());
            } else {
                b.extend_from_slice(&1000i32.to_be_bytes());
            }
            b.push(1); // index
            b.extend_from_slice(&3600i32.to_be_bytes());
            b.extend_from_slice(&[0, 0]);
            b.extend_from_slice(&7200i32.to_be_bytes());
            b.extend_from_slice(&[1, 4]);
            b.extend_from_slice(b"STD\0DST\0");
            b
        }
        fn header(version: u8) -> Vec<u8> {
            let mut h = b"TZif".to_vec();
            h.push(version);
            h.extend_from_slice(&[0; 15]);
            for c in [0u32, 0, 0, 1, 2, 8] {
                h.extend_from_slice(&c.to_be_bytes());
            }
            h
        }
        let mut v1 = header(0);
        v1.extend(block(4));
        let z = TimeZone::from_tzif("Test/V1", &v1).unwrap();
        assert_eq!(z.info_at(999_999), ZoneInfo { offset_millis: 3_600_000, is_dst: false, abbrev: "STD".into() });
        assert_eq!(z.info_at(1_000_000), ZoneInfo { offset_millis: 7_200_000, is_dst: true, abbrev: "DST".into() });
        assert_eq!(z.raw_offset(), 3_600_000);

        let mut v2 = header(b'2');
        v2.extend(block(4));
        v2.extend(header(b'2'));
        v2.extend(block(8));
        v2.extend_from_slice(b"\n<+05>-5\n");
        let z = TimeZone::from_tzif("Test/V2", &v2).unwrap();
        assert_eq!(z.info_at(0).abbrev, "STD");
        // after the last transition the footer rule applies
        assert_eq!(z.info_at(2_000_000), ZoneInfo { offset_millis: 18_000_000, is_dst: false, abbrev: "+05".into() });
        assert_eq!(z.raw_offset(), 18_000_000);
        assert!(TimeZone::from_tzif("bad", b"nope").is_none());
    }

    #[test]
    fn custom_ids() {
        assert_eq!(custom_id(0), "GMT+00:00");
        assert_eq!(custom_id(-12_600_000), "GMT-03:30");
        assert_eq!(custom_id(19_800_000), "GMT+05:30");
        assert_eq!(custom_id(-1_521_000), "GMT-00:25:21");
        assert_eq!(gmt_offset_id(0), "GMT");
        // macOS formats tm_gmtoff, so only a zero offset is GMT; strftime("%z") drops seconds
        assert_eq!(gmt_offset_id(-30), if cfg!(target_os = "macos") { "GMT-00:00" } else { "GMT" });
        assert_eq!(gmt_offset_id(-17_762), "GMT-04:56");
        assert_eq!(gmt_offset_id(32_400), "GMT+09:00");
        let id = |s: &str| TimeZone::for_java_id(s).map(|z| (z.id().to_string(), z.raw_offset()));
        assert_eq!(id("GMT+5"), Some(("GMT+05:00".into(), 18_000_000)));
        assert_eq!(id("GMT-0330"), Some(("GMT-03:30".into(), -12_600_000)));
        assert_eq!(id("GMT+3:30"), Some(("GMT+03:30".into(), 12_600_000)));
        assert_eq!(id("GMT-0"), Some(("GMT-00:00".into(), 0)));
        assert_eq!(id("GMT+00:00"), Some(("GMT+00:00".into(), 0)));
        // JDK 21: seconds
        assert_eq!(id("GMT+05:30:15"), Some(("GMT+05:30:15".into(), 19_815_000)));
        assert_eq!(id("GMT+5:30:00"), Some(("GMT+05:30".into(), 19_800_000)));
        assert_eq!(id("GMT+12:00:00"), Some(("GMT+12:00".into(), 43_200_000)));
        assert_eq!(id("GMT+00:00:01"), Some(("GMT+00:00:01".into(), 1000)));
        assert_eq!(id("GMT-00:00:00"), Some(("GMT-00:00".into(), 0)));
        assert_eq!(id("GMT-23:59:59"), Some(("GMT-23:59:59".into(), -86_399_000)));
        for bad in [
            "GMT+24", "GMT+1:60", "GMT+123:00", "GMT+12345", "GMT+", "GMT*5", "GMT+1:2", "GMT+:30", "Foo/Bar", "america/new_york",
            "GMT-1:2:3", "GMT+05:30:5", "GMT+05:30:60", "GMT+05:30:", "GMT+05:30:15:00", "GMT+0530:00", "GMT+05::15",
        ] {
            assert_eq!(id(bad), None, "{}", bad);
        }
    }

    /// A `TZ` that is not UTF-8 (JDK 21: `TZ=$'Europe/Berlin\xff'` and `TZ=$'\xff'` both
    /// give `GMT`) is not taken as unset.
    #[cfg(unix)]
    #[test]
    fn non_utf8_tz_is_gmt() {
        use std::os::unix::ffi::OsStringExt;
        for bytes in [&b"Europe/Berlin\xff"[..], &b"\xff"[..]] {
            let tz = tz_env_value(Some(std::ffi::OsString::from_vec(bytes.to_vec())));
            assert!(tz.is_some());
            assert_eq!(TimeZone::java_default(tz.as_deref(), 1_721_044_800_000).id(), "GMT");
        }
        assert_eq!(tz_env_value(None), None);
    }

    /// The fallbacks of the default zone: the C library's reading of `TZ` (compared with a
    /// JVM in tests/zone_differential.rs, `zone_env.txt`).
    #[test]
    fn default_zone_fallbacks() {
        let m = 1_721_044_800_000;
        let id = |tz: &str| TimeZone::java_default(Some(tz), m).id().to_string();
        // an offset of a day or more is no custom id: getTimeZone(id, true) gives GMT
        assert_eq!(id("UTC+25"), "GMT");
        assert_eq!(id("XYZ-24"), "GMT");
        assert_eq!(id("GMT+05:30:15"), "GMT+05:30:15");
        assert_eq!(id("Etc/GMT+14"), "GMT-14:00");
        assert_eq!(id("AB-1"), "GMT+01:00");
        assert_eq!(id("5"), "GMT-05:00");
        // a device is not read (it would never end)
        assert_eq!(id("/dev/zero"), "GMT");
        assert!(read_tzif_file(Path::new("/dev/zero")).is_none());
        #[cfg(target_os = "macos")]
        {
            assert_eq!(id(":"), "GMT");
            assert_eq!(id(":JST-9"), "GMT");
        }
        assert_eq!(libc_zone(Some("")).offset_at(m), 0);
    }

    #[test]
    fn java_ids() {
        let us = Locale::us();
        // fixed in Java whatever TZif says
        let est = TimeZone::for_java_id("EST").unwrap();
        assert_eq!((est.raw_offset(), est.offset_at(-5_000_000_000_000)), (-18_000_000, -18_000_000));
        assert_eq!(est.display_name(false, &us), "EST");
        assert_eq!(TimeZone::for_java_id("Etc/GMT+3").unwrap().display_name(false, &us), "GMT-03:00");
        // SystemV: the recorded rules (US rules of 1976 onwards: last Sunday of April)
        let sv = TimeZone::for_java_id("SystemV/EST5EDT").unwrap();
        assert!(sv.in_daylight_time(days_from_civil(2024, 4, 29) * 86_400_000));
        assert!(!sv.in_daylight_time(days_from_civil(2024, 3, 20) * 86_400_000));
        assert_eq!(sv.display_name(true, &us), "EDT");
        // names of ids, custom ids and other zones
        let fixed = TimeZone::fixed(-4 * 3_600_000, "Offset");
        assert_eq!((fixed.display_name(false, &us), fixed.display_name(true, &us)), ("GMT-04:00".into(), "GMT-04:00".into()));
        assert_eq!(TimeZone::for_java_id("GMT-8").unwrap().display_name(false, &us), "GMT-08:00");
        assert_eq!(TimeZone::utc().display_name(false, &us), "UTC");
        let sp = TimeZone::for_java_id("America/Sao_Paulo").unwrap();
        assert_eq!(sp.display_name(false, &us), "BRT");
        assert_eq!(sp.display_name(true, &us), "BRST");
        // before 1900: ZoneInfo's raw offset, not LMT
        assert_eq!(sp.offset_at(days_from_civil(1800, 1, 1) * 86_400_000), -10_800_000);
        // the JDK's tzdb (2025b), whatever the system's tzdata says: Pacific time in
        // December 2026, MST7MDT as Denver in 1965, Windhoek's raw offset after 2037
        let info = |id: &str, m: i64| {
            let i = TimeZone::for_java_id(id).unwrap().info_at(m);
            (i.offset_millis, i.is_dst)
        };
        assert_eq!(info("America/Vancouver", 1_796_817_600_000), (-28_800_000, false));
        assert_eq!(info("America/Havana", 1_796_817_600_000), (-18_000_000, false));
        assert_eq!(info("MST7MDT", -139_721_400_000), (-21_600_000, true));
        assert_eq!(info("Africa/Windhoek", 4_119_336_000_000), (3_600_000, false));
        // after 2037: the last rule as a SimpleTimeZone (southern and northern hemisphere)
        assert_eq!(info("America/New_York", days_from_civil(2099, 7, 15) * 86_400_000), (-14_400_000, true));
        assert_eq!(info("Australia/Sydney", days_from_civil(2099, 1, 15) * 86_400_000), (39_600_000, true));
        assert_eq!(info("Australia/Sydney", days_from_civil(2099, 7, 15) * 86_400_000), (36_000_000, false));
        // locale fallback: unknown locales take the root names, regions their language's
        let ca = Locale::new("en", "", "CA", "");
        let honolulu = TimeZone::for_java_id("Pacific/Honolulu").unwrap();
        assert_eq!((honolulu.display_name(false, &us), honolulu.display_name(false, &ca)), ("HST".into(), "HAST".into()));
        let r = |l: &str, s: &str, c: &str, names_: bool| names().resolve(&Locale::new(l, s, c, ""), names_);
        assert_eq!(r("de", "", "US", true), "de---");
        assert_eq!((r("zh", "", "MY", true), r("zh", "", "MY", false)), ("---", "zh---"));
        assert_eq!(r("zh", "", "", true), "zh---");
        assert_eq!(r("zh", "", "TW", true), "zh--TW-");
        assert_eq!(r("xx", "", "YY", true), "---");
        // CLDR language aliases: the recorded names of the language; the month names of the
        // alias for the language alone
        assert!(LANGUAGE_ALIASES.windows(2).all(|w| w[0].0 < w[1].0));
        assert_eq!(r("sh", "", "RS", true), r("sh", "", "", true));
        assert_eq!(r("sh", "", "", false), "sr-Latn--");
        assert_eq!(DateFormatSymbols::of(&Locale::new("sh", "", "RS", "")).short_months, MONTH_NAMES);
        let sh = Locale::new("sh", "", "RS", "");
        assert_eq!(TimeZone::for_java_id("Antarctica/Troll").unwrap().display_name(false, &sh), "GMT");
    }

    #[test]
    fn symbols() {
        let us = DateFormatSymbols::of(&Locale::us());
        assert_eq!(us.short_months, MONTH_NAMES);
        assert_eq!((us.number(5, 2, 2), us.number(2024, 2, 2), us.number(7, 4, usize::MAX), us.number(33658, 4, usize::MAX)), ("05".into(), "24".into(), "0007".into(), "33658".into()));
        let gb = DateFormatSymbols::of(&Locale::new("en", "", "GB", ""));
        assert_eq!(gb.short_months[8], "Sept");
        let fa = DateFormatSymbols::of(&Locale::new("fa", "", "IR", ""));
        assert_eq!(fa.number(16, 2, 2), "\u{6f1}\u{6f6}");
    }

    #[test]
    fn paths() {
        assert_eq!(collapse_path("/var//db/./timezone/zoneinfo/../zoneinfo/Europe/Paris"), "/var/db/timezone/zoneinfo/Europe/Paris");
        assert_eq!(collapse_path("../usr/share/zoneinfo/UTC"), "../usr/share/zoneinfo/UTC");
    }

    #[test]
    fn system_zone_if_present() {
        // only meaningful on machines with zoneinfo installed
        if let Some(ny) = TimeZone::for_id("America/New_York") {
            let w = ny.info_at(1_705_320_000_000);
            assert_eq!((w.offset_millis, w.is_dst, w.abbrev.as_str()), (-18_000_000, false, "EST"));
            let s = ny.info_at(1_721_044_800_000);
            assert_eq!((s.offset_millis, s.is_dst, s.abbrev.as_str()), (-14_400_000, true, "EDT"));
            // far future: footer rule
            assert!(ny.in_daylight_time(days_from_civil(2099, 7, 15) * 86_400_000));
            assert!(!ny.in_daylight_time(days_from_civil(2099, 1, 15) * 86_400_000));
            let f = ny.fields(1_721_044_800_000);
            assert_eq!((f.year, f.month, f.day, f.hour, f.weekday), (2024, 7, 15, 8, 1));
        }
        // the local zone must load without panicking whatever the machine has
        let local = TimeZone::local();
        let _ = local.fields(0);
        assert!(TimeZone::for_id("../etc/passwd").is_none());
    }
}
