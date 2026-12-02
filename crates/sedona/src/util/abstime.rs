//! Port of `sedona.util.Abstime`.
//!
//! JDK dependencies and how they are covered:
//! * `TimeZone` / `GregorianCalendar`: [`super::time_zone`] (the JDK's hybrid calendar:
//!   Julian before 15 Oct 1582, Gregorian from then on);
//! * `SimpleDateFormat("HH:mm:ss dd-MMM-yy z")` in `toString()`: formatted by hand with the
//!   JDK's zone names, month names and digits for the default format locale (see
//!   [`super::time_zone`] and [`super::locale`]).

use super::locale::Locale;
use super::time_zone::{DateFormatSymbols, TimeZone};
use super::{Exception, Result};
use std::cmp::Ordering;
use std::fmt;

/// Abstime models an absolute point in time modeled as millis since the epoch 1 Jan 1970.
/// It also provides access to time of day components relative to a specified time zone:
/// year, month, day, hour, min, and seconds.
///
/// Equality, ordering and hashing consider the millis only, never the time zone.
#[derive(Debug, Clone)]
pub struct Abstime {
    millis: i64,
    time_zone: TimeZone,
}

const DAYS_IN_MONTH: [i32; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];

impl Abstime {
    ////////////////////////////////////////////////////////////////
    // Constructor
    ////////////////////////////////////////////////////////////////

    /// Construct for current time and default time zone.
    pub fn now() -> Abstime {
        let millis = match std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
            Ok(d) => d.as_millis() as i64,
            Err(e) => -(e.duration().as_millis() as i64),
        };
        Abstime { millis, time_zone: TimeZone::local() }
    }

    /// Construct for specified millis and default time zone.
    pub fn make(millis: i64) -> Abstime {
        Abstime { millis, time_zone: TimeZone::local() }
    }

    /// Construct for specified millis and time zone.
    pub fn make_tz(millis: i64, time_zone: TimeZone) -> Abstime {
        Abstime { millis, time_zone }
    }

    /// Parse from string (ISO 8601 as written by [`Abstime::encode`]).  The result is in the
    /// default time zone whatever offset the string carries.
    pub fn parse(s: &str) -> Result<Abstime> {
        let millis = decode(s).ok_or_else(|| Exception::runtime(format!("Invalid abstime: {}", s)))?;
        Ok(Abstime { millis, time_zone: TimeZone::local() })
    }

    ////////////////////////////////////////////////////////////////
    // Get Functions
    ////////////////////////////////////////////////////////////////

    /// Millis since the epoch relative to UTC.  This result is independent of this
    /// Abstime's time zone.
    pub fn get_millis(&self) -> i64 {
        self.millis
    }

    /// The year as a four digit integer (ie 2001).
    pub fn get_year(&self) -> i32 {
        (self.time_zone.fields(self.millis).year & 0xFFFF) as i32
    }

    /// The month: 1-12
    pub fn get_month(&self) -> i32 {
        self.time_zone.fields(self.millis).month as i32
    }

    /// The day: 1-31.
    pub fn get_day(&self) -> i32 {
        self.time_zone.fields(self.millis).day as i32
    }

    /// The hour: 0-23.
    pub fn get_hour(&self) -> i32 {
        self.time_zone.fields(self.millis).hour as i32
    }

    /// The minute: 0-59.
    pub fn get_minute(&self) -> i32 {
        self.time_zone.fields(self.millis).minute as i32
    }

    /// The seconds: 0-59.
    pub fn get_second(&self) -> i32 {
        self.time_zone.fields(self.millis).second as i32
    }

    /// The milliseconds: 0-999.
    pub fn get_millisecond(&self) -> i32 {
        self.time_zone.fields(self.millis).millisecond as i32
    }

    /// The weekday: 0-6 (0 = Sunday)
    pub fn get_weekday(&self) -> i32 {
        self.time_zone.fields(self.millis).weekday as i32
    }

    /// Get the number of milliseconds into the day for this Abstime.  An example is that
    /// 1:00 AM would return 3600000.
    pub fn get_time_of_day_millis(&self) -> i64 {
        let f = self.time_zone.fields(self.millis);
        f.hour * 60 * 60 * 1000 + f.minute * 60 * 1000 + f.second * 1000 + f.millisecond
    }

    ////////////////////////////////////////////////////////////////
    // TimeZone
    ////////////////////////////////////////////////////////////////

    /// Get timezone used to compute relative fields such as year, month, day, hour, and
    /// minutes.  The time zone never has any bearing on get_millis().
    pub fn get_time_zone(&self) -> &TimeZone {
        &self.time_zone
    }

    /// Return the offset in millis from GMT taking daylight savings time into account if
    /// appropriate.
    pub fn get_time_zone_offset(&self) -> i32 {
        if !self.in_daylight_time() {
            return self.time_zone.raw_offset();
        }
        self.time_zone.offset_at(self.millis)
    }

    /// Does this time fall in daylight savings time based on the current TimeZone.
    pub fn in_daylight_time(&self) -> bool {
        self.time_zone.in_daylight_time(self.millis)
    }

    /// Convert this instance to an equivalent instance in the current VM's local time zone.
    pub fn to_local_time(&self) -> Abstime {
        Abstime { millis: self.millis, time_zone: TimeZone::local() }
    }

    /// Convert this instance to an equivalent instance in UTC.
    pub fn to_utc_time(&self) -> Abstime {
        Abstime { millis: self.millis, time_zone: TimeZone::utc() }
    }

    ////////////////////////////////////////////////////////////////
    // Comparsion
    ////////////////////////////////////////////////////////////////

    /// Compare to another Abstime: -1, 0 or 1.
    pub fn compare_to(&self, that: &Abstime) -> i32 {
        match self.millis.cmp(&that.millis) {
            Ordering::Less => -1,
            Ordering::Equal => 0,
            Ordering::Greater => 1,
        }
    }

    /// Return true if this time is before the specified time.
    pub fn is_before(&self, x: &Abstime) -> bool {
        self.compare_to(x) < 0
    }

    /// Return true if this time is after the specified time.
    pub fn is_after(&self, x: &Abstime) -> bool {
        self.compare_to(x) > 0
    }

    /// Abstime hash code is based on the the absolute time in millis.
    pub fn hash_code(&self) -> i32 {
        (self.millis ^ (self.millis >> 32)) as i32
    }

    /// Is the date of the specified instance equal to the date of this instance?
    pub fn date_equals(&self, that: &Abstime) -> bool {
        that.get_year() == self.get_year() && that.get_month() == self.get_month() && that.get_day() == self.get_day()
    }

    /// Is the time of the specified instance equal to the time of this instance?
    pub fn time_equals(&self, that: &Abstime) -> bool {
        that.get_time_of_day_millis() == self.get_time_of_day_millis()
    }

    ////////////////////////////////////////////////////////////////
    // Leap Years
    ////////////////////////////////////////////////////////////////

    /// Return if today is Feb 29.
    pub fn is_leap_day(&self) -> bool {
        self.get_month() == 2 && self.get_day() == 29
    }

    /// Return if the specified year (as a four digit number) is a leap year.
    pub fn is_leap_year(year: i32) -> bool {
        if year >= 1582 {
            // Gregorian
            (year % 4 == 0) && ((year % 100 != 0) || (year % 400 == 0))
        } else {
            // Julian
            year % 4 == 0
        }
    }

    /// Given a year and month (1-12), return the number of days in that month taking into
    /// consideration leap years.
    pub fn get_days_in_month(year: i32, month: i32) -> Result<i32> {
        if !(1..=12).contains(&month) {
            return Err(Exception::illegal_argument("Month must be 1 to 12"));
        }
        if month == 2 {
            Ok(if Self::is_leap_year(year) { 29 } else { 28 })
        } else {
            Ok(DAYS_IN_MONTH[(month - 1) as usize])
        }
    }

    /// Given a year, return the number of days in that year taking into consideration leap
    /// years.
    pub fn get_days_in_year(year: i32) -> i32 {
        if Self::is_leap_year(year) {
            366
        } else {
            365
        }
    }

    ////////////////////////////////////////////////////////////////
    // String Encoding
    ////////////////////////////////////////////////////////////////

    /// Encode the value as a string in ISO 8601: `2009-06-25T13:45:02.123-04:00`, with `Z`
    /// for a zero offset.
    pub fn encode(&self) -> String {
        let f = self.time_zone.fields(self.millis);
        let mut s = format!(
            "{}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}",
            f.year & 0xFFFF,
            f.month,
            f.day,
            f.hour,
            f.minute,
            f.second,
            f.millisecond
        );

        let offset = self.get_time_zone_offset();
        if offset == 0 {
            s.push('Z');
        } else {
            let hr_off = (offset / (1000 * 60 * 60)).wrapping_abs();
            let min_off = ((offset % (1000 * 60 * 60)) / (1000 * 60)).wrapping_abs();
            s.push(if offset < 0 { '-' } else { '+' });
            s.push_str(&format!("{:02}:{:02}", hr_off, min_off));
        }
        s
    }
}

/// Decode the value from a string; `None` for everything the original rejects with
/// "Invalid abstime".
///
/// This follows the original character by character, including what it tolerates: digits
/// are not validated (`c - '0'`), fields may overflow into the next unit (the calendar is
/// lenient), fractional digits beyond three are skipped, and anything after the zone is
/// ignored.
fn decode(val: &str) -> Option<i64> {
    let c: Vec<u16> = val.encode_utf16().collect();
    // c[i] with the original's ArrayIndexOutOfBoundsException turned into None
    let at = |i: usize| -> Option<i32> { c.get(i).map(|&u| u as i32) };
    let d = |i: usize| -> Option<i32> { at(i).map(|u| u - '0' as i32) };
    let is = |i: usize, ch: char| -> Option<()> {
        if at(i)? == ch as i32 {
            Some(())
        } else {
            None
        }
    };
    let digit = |u: i32| ('0' as i32..='9' as i32).contains(&u);

    let mut i = 0;
    let year = d(i)? * 1000 + d(i + 1)? * 100 + d(i + 2)? * 10 + d(i + 3)?;
    i += 4;
    is(i, '-')?;
    i += 1;
    let mon = d(i)? * 10 + d(i + 1)?;
    i += 2;
    is(i, '-')?;
    i += 1;
    let day = d(i)? * 10 + d(i + 1)?;
    i += 2;
    is(i, 'T')?;
    i += 1;
    let hour = d(i)? * 10 + d(i + 1)?;
    i += 2;
    is(i, ':')?;
    i += 1;
    let min = d(i)? * 10 + d(i + 1)?;
    i += 2;
    is(i, ':')?;
    i += 1;
    let sec = d(i)? * 10 + d(i + 1)?;
    i += 2;

    let mut ms = 0;
    if at(i)? == '.' as i32 {
        i += 1;
        ms = d(i)? * 100;
        i += 1;
        if digit(at(i)?) {
            ms += d(i)? * 10;
            i += 1;
        }
        if digit(at(i)?) {
            ms += d(i)?;
            i += 1;
        }
        // skip any additional fractional digits
        while i < c.len() && digit(at(i)?) {
            i += 1;
        }
    }

    // timezone offset sign
    let mut tz_off: i32 = 0;
    let sign = at(i)?;
    i += 1;
    if sign != 'Z' as i32 {
        if sign != '+' as i32 && sign != '-' as i32 {
            return None;
        }

        // timezone hours
        let mut hr_off = d(i)?;
        i += 1;
        if i < c.len() && at(i)? != ':' as i32 {
            hr_off = hr_off * 10 + d(i)?;
            i += 1;
        }

        // timezone minutes
        let mut min_off = 0;
        if i < c.len() {
            is(i, ':')?;
            i += 1;
            min_off = 10 * d(i)? + d(i + 1)?;
        }

        tz_off = hr_off.wrapping_mul(60 * 60 * 1000).wrapping_add(min_off.wrapping_mul(60 * 1000));
        if sign == '-' as i32 {
            tz_off = tz_off.wrapping_neg();
        }
    }

    // new GregorianCalendar(year, mon-1, day, hour, min, sec) is lenient: out of range
    // fields carry into the next larger one
    // (GregorianCalendar.computeTime: the time of day carries whole days into the date
    // before the Julian/Gregorian choice is made)
    let time_of_day = hour as i64 * 3_600_000 + min as i64 * 60_000 + sec as i64 * 1000 + ms as i64;
    let carry = time_of_day.div_euclid(86_400_000);
    let days = super::time_zone::hybrid_days_from_fields(year as i64, mon as i64, day as i64, carry);
    let millis = days * 86_400_000 + time_of_day.rem_euclid(86_400_000) - tz_off as i64;
    Some(millis)
}

impl PartialEq for Abstime {
    fn eq(&self, that: &Abstime) -> bool {
        self.millis == that.millis
    }
}

impl Eq for Abstime {}

impl PartialOrd for Abstime {
    fn partial_cmp(&self, that: &Abstime) -> Option<Ordering> {
        Some(self.cmp(that))
    }
}

impl Ord for Abstime {
    fn cmp(&self, that: &Abstime) -> Ordering {
        self.millis.cmp(&that.millis)
    }
}

impl std::hash::Hash for Abstime {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.millis.hash(state);
    }
}

impl fmt::Display for Abstime {
    /// Return a nice human formatted String: `HH:mm:ss dd-MMM-yy z` in the **default** time
    /// zone (the original's formatter ignores the Abstime's own zone), or `null` for
    /// millis 0.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.millis == 0 {
            return f.write_str("null");
        }
        f.write_str(&format_time(self.millis, &TimeZone::local()))
    }
}

/// `new SimpleDateFormat("HH:mm:ss dd-MMM-yy z")` for the given zone, in the default format
/// locale.
pub fn format_time(millis: i64, tz: &TimeZone) -> String {
    format_time_in(millis, tz, Locale::default_format())
}

/// `new SimpleDateFormat("HH:mm:ss dd-MMM-yy z", locale)` for the given zone.
pub fn format_time_in(millis: i64, tz: &TimeZone, locale: &Locale) -> String {
    let fl = tz.fields(millis);
    let sym = DateFormatSymbols::of(locale);
    let n = |v: i64| sym.number(v, 2, 2);
    format!(
        "{}:{}:{} {}-{}-{} {}",
        n(fl.hour),
        n(fl.minute),
        n(fl.second),
        n(fl.day),
        sym.short_months[(fl.month - 1) as usize],
        n(fl.year),
        tz.display_name(fl.in_daylight_time, locale)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: i64 = 951_827_696_789; // 2000-02-29T12:34:56.789Z, a Tuesday

    #[test]
    fn fields_utc() {
        let a = Abstime::make_tz(T, TimeZone::utc());
        assert_eq!(a.get_millis(), T);
        assert_eq!((a.get_year(), a.get_month(), a.get_day()), (2000, 2, 29));
        assert_eq!((a.get_hour(), a.get_minute(), a.get_second(), a.get_millisecond()), (12, 34, 56, 789));
        assert_eq!(a.get_weekday(), 2);
        assert_eq!(a.get_time_of_day_millis(), 12 * 3_600_000 + 34 * 60_000 + 56_789);
        assert!(a.is_leap_day());
        assert!(!a.in_daylight_time());
        assert_eq!(a.get_time_zone_offset(), 0);
        assert_eq!(a.encode(), "2000-02-29T12:34:56.789Z");
        assert_eq!(format_time_in(T, &TimeZone::utc(), &Locale::us()), "12:34:56 29-Feb-00 UTC");
        assert_eq!(Abstime::make_tz(0, TimeZone::utc()).to_string(), "null");
    }

    #[test]
    fn encode_offsets() {
        let a = Abstime::make_tz(T, TimeZone::fixed(-4 * 3_600_000, "Offset"));
        assert_eq!(a.encode(), "2000-02-29T08:34:56.789-04:00");
        let a = Abstime::make_tz(T, TimeZone::fixed(5 * 3_600_000 + 30 * 60_000, "Offset"));
        assert_eq!(a.encode(), "2000-02-29T18:04:56.789+05:30");
        let a = Abstime::make_tz(7, TimeZone::utc());
        assert_eq!(a.encode(), "1970-01-01T00:00:00.007Z");
    }

    #[test]
    fn parse_valid() {
        let p = |s: &str| Abstime::parse(s).unwrap().get_millis();
        assert_eq!(p("2000-02-29T12:34:56.789Z"), T);
        assert_eq!(p("2000-02-29T08:34:56.789-04:00"), T);
        assert_eq!(p("2000-02-29T18:04:56.789+05:30"), T);
        assert_eq!(p("2000-02-29T12:34:56Z"), T - 789);
        assert_eq!(p("2000-02-29T12:34:56.7Z"), T - 89);
        assert_eq!(p("2000-02-29T12:34:56.78Z"), T - 9);
        assert_eq!(p("2000-02-29T12:34:56.789999Z"), T);
        assert_eq!(p("2000-02-29T12:34:56.789-4"), T + 4 * 3_600_000);
        assert_eq!(p("2000-02-29T12:34:56.789-04"), T + 4 * 3_600_000);
        assert_eq!(p("2000-02-29T12:34:56.789Zjunk"), T);
        assert_eq!(p("1970-01-01T00:00:00.000Z"), 0);
        // lenient calendar: month 13 is January of the next year, day 0 the last of the
        // previous month
        assert_eq!(p("1999-13-01T00:00:00Z"), p("2000-01-01T00:00:00Z"));
        assert_eq!(p("2000-03-00T00:00:00Z"), p("2000-02-29T00:00:00Z"));
        assert_eq!(p("2000-01-01T24:00:00Z"), p("2000-01-02T00:00:00Z"));
    }

    #[test]
    fn parse_invalid() {
        for bad in ["", "2000", "2000-02-29", "2000-02-29T12:34:56", "2000-02-29T12:34:56.789", "2000/02/29T12:34:56Z", "2000-02-29 12:34:56Z", "2000-02-29T12:34:56.789X", "2000-02-29T12:34:56.Z", "2000-02-29T12:34:56+", "2000-02-29T12:34:56+01:0"] {
            let e = Abstime::parse(bad).unwrap_err();
            assert_eq!(e.to_java_string(), format!("java.lang.RuntimeException: Invalid abstime: {}", bad), "{}", bad);
        }
    }

    #[test]
    fn roundtrip() {
        for tz in [TimeZone::utc(), TimeZone::fixed(3_600_000, "Offset"), TimeZone::fixed(-34_200_000, "Offset")] {
            for &m in &[1i64, T, 1_700_000_000_123, 4_102_444_800_000, 86_399_999] {
                let a = Abstime::make_tz(m, tz.clone());
                assert_eq!(Abstime::parse(&a.encode()).unwrap().get_millis(), m, "{}", a.encode());
            }
        }
    }

    #[test]
    fn compare_and_calendar() {
        let a = Abstime::make(1000);
        let b = Abstime::make_tz(2000, TimeZone::utc());
        assert_eq!(a.compare_to(&b), -1);
        assert!(a.is_before(&b) && b.is_after(&a));
        assert_eq!(a, Abstime::make_tz(1000, TimeZone::utc()));
        assert!(a < b);
        assert_eq!(Abstime::make(0x1_0000_0005).hash_code(), 4);
        assert!(Abstime::is_leap_year(2000) && !Abstime::is_leap_year(1900) && Abstime::is_leap_year(1500));
        assert_eq!(Abstime::get_days_in_month(2000, 2).unwrap(), 29);
        assert_eq!(Abstime::get_days_in_month(2001, 2).unwrap(), 28);
        assert_eq!(Abstime::get_days_in_month(2001, 12).unwrap(), 31);
        assert_eq!(Abstime::get_days_in_month(2001, 13).unwrap_err().message(), "Month must be 1 to 12");
        assert_eq!(Abstime::get_days_in_year(2004), 366);
        let x = Abstime::make_tz(T, TimeZone::utc());
        assert!(x.date_equals(&Abstime::make_tz(T + 1000, TimeZone::utc())));
        assert!(x.time_equals(&Abstime::make_tz(T + 86_400_000, TimeZone::utc())));
        assert_eq!(x.to_utc_time().get_time_zone(), &TimeZone::utc());
        assert_eq!(x.to_local_time().get_time_zone(), &TimeZone::local());
        assert!(Abstime::now().get_millis() > 1_600_000_000_000);
    }
}
