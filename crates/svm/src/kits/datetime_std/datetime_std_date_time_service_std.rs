//
// Copyright (c) 2009 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   24 Feb 09  Dan Giorgis  Creation
//
// Port of src/kits/datetimeStd/native/std/datetimeStd_DateTimeServiceStd.[hc]
//

use std::time::{SystemTime, UNIX_EPOCH};

use crate::sedona::*;

//  Difference in seconds between ANSI C Epoch of midnight Jan 1 1970 and
//  the Sedona epoch of midnight Jan 1 2000.  There were 7 leap years
//  in this timeframe - 72,76,80,84,88,92,96
pub const SEDONA_EPOCH_OFFSET_SECS: i64 = ((365 * 30) + 7) * 24 * 60 * 60;

/// `time(NULL)`
fn time_now() -> i64 {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_secs() as i64,
        // the clock is set before 1970
        Err(e) => {
            let d = e.duration();
            -(d.as_secs() as i64) - i64::from(d.subsec_nanos() > 0)
        }
    }
}

/// `time(NULL)` of the i386 build's 32-bit time_t: -1 when the time does
/// not fit.
pub(crate) fn time_t32(t: i64) -> i32 {
    i32::try_from(t).unwrap_or(-1)
}

////////////////////////////////////////////////////////////////
// Native Methods
////////////////////////////////////////////////////////////////

// long doNow()
pub fn datetime_std_date_time_service_std_do_now(_vm: &mut SedonaVm, _params: usize) -> NativeResult {
    // time_t is 32 bits in the i386 build: glibc's time() fails with -1
    // (EOVERFLOW) after 2038-01-19, and `now -= ...` wraps in 32 bits
    let now = time_t32(time_now()).wrapping_sub(SEDONA_EPOCH_OFFSET_SECS as i32) as i64;
    // nanos = ((int64_t) now * 1000 * 1000 *1000)
    now.wrapping_mul(1000).wrapping_mul(1000).wrapping_mul(1000)
}

// int doGetUtcOffset()
pub fn datetime_std_date_time_service_std_do_get_utc_offset(_vm: &mut SedonaVm, _params: usize) -> NativeResult {
    //  Per Microsoft CRT docs, timezone global variable is updated whenever
    //  localtime is called.  QNX follows same convention.
    //  timezone is difference between localtime and GMT, so we must negate to
    //  get utcOffset as we define it.
    let (timezone, daylight) = libc_timezone();

    let mut result = (timezone as i32).wrapping_neg();
    if daylight != 0 {
        result = result.wrapping_add(3600); //  if daylight savings active, advance one hour
    }

    ival_cell(result)
}

/// The C library's `timezone` and `daylight` variables after
/// `tzset(); localtime(&now);`.
///
/// Note what the C code makes of them, which the port keeps: `daylight`
/// says whether the time zone has daylight saving rules at all, not
/// whether they are in effect now, so in such a zone the result is one
/// hour ahead during standard time.
fn libc_timezone() -> (i64, i32) {
    extern "C" {
        fn tzset();
        static timezone: std::ffi::c_long;
        static daylight: std::ffi::c_int;
    }

    // SAFETY: the natives' definition of the UTC offset is the value of
    // these two globals of the C library, which only an FFI access can
    // read; there is no safe interface to them (computing an offset from
    // the tz database instead gives different results, see above).  tzset
    // and localtime take the C library's own lock while they update the
    // variables, the VM is single threaded, and the two variables are
    // plain integers read by value.  `localtime` is given a valid pointer
    // and its result is not used.
    unsafe {
        tzset(); // set up time zone related variables before calling localtime()

        let now: libc::time_t = time_now() as libc::time_t;
        let _lcltime = libc::localtime(&now);

        (timezone as i64, daylight)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_is_a_32_bit_time_t() {
        assert_eq!(time_t32(1_800_000_000), 1_800_000_000);
        assert_eq!(time_t32(i32::MAX as i64), i32::MAX);
        // 2038-01-19T03:14:08Z and later: time() fails
        assert_eq!(time_t32(i32::MAX as i64 + 1), -1);
    }

    #[test]
    fn epoch_offset() {
        // 2000-01-01T00:00:00Z
        assert_eq!(SEDONA_EPOCH_OFFSET_SECS, 946_684_800);
    }

    #[test]
    fn utc_offset_is_plausible() {
        let (timezone, daylight) = libc_timezone();
        // between UTC-12 and UTC+14, in seconds west of UTC
        assert!((-14 * 3600..=12 * 3600).contains(&timezone), "{timezone}");
        assert!(daylight == 0 || daylight == 1, "{daylight}");
    }
}
