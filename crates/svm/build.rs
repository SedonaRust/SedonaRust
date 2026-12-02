//! Provides the C preprocessor's `__DATE__` and `__TIME__`, which main.c
//! prints in the version banner ("buildDate: Dec  1 2026 13:45:07"), as the
//! environment variables SVM_BUILD_DATE and SVM_BUILD_TIME.
//!
//! In C the stamp is taken whenever main.c is compiled, i.e. whenever the VM
//! is rebuilt after a change to its sources.  Cargo can only rerun this script
//! on watched inputs, so it watches the whole of `src` (and this file): any
//! change to the VM's sources, which is what rebuilds the binary, renews the
//! stamp.  Remaining differences: the time is UTC (the C preprocessor uses
//! local time, which std cannot compute without unsafe libc calls), a rebuild
//! caused only by a dependency or compiler change keeps the old stamp, and a
//! change to a source file other than main.c renews it (the C build would only
//! recompile that file).  SOURCE_DATE_EPOCH, if set, replaces the current
//! time.

use std::time::{SystemTime, UNIX_EPOCH};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-env-changed=SOURCE_DATE_EPOCH");

    let secs = std::env::var("SOURCE_DATE_EPOCH")
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or_else(|| SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0));

    let (days, rem) = (secs / 86400, secs % 86400);
    let (year, month, day) = civil_from_days(days as i64);
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

    // __DATE__ is "Mmm dd yyyy" with the day padded with a space
    println!("cargo:rustc-env=SVM_BUILD_DATE={} {:2} {}", MONTHS[month as usize - 1], day, year);
    // __TIME__ is "hh:mm:ss"
    println!("cargo:rustc-env=SVM_BUILD_TIME={:02}:{:02}:{:02}", rem / 3600, rem % 3600 / 60, rem % 60);
}

/// Days since 1970-01-01 to (year, month, day) in the proleptic Gregorian
/// calendar.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + if month <= 2 { 1 } else { 0 };
    (year, month, day)
}
