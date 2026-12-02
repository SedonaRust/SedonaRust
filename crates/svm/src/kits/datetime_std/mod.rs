//! Natives of the `datetimeStd` kit (kitId=9): port of
//! `src/kits/datetimeStd/native` with the `std` and `unix` variants, i.e.
//! what the generic unix platform compiles in.

pub mod datetime_std_date_time_service_std;
pub mod datetime_std_date_time_service_std_unix;

use crate::sedona::NativeMethod;

/// `NativeMethod kitNatives9[]` of nativetable.c
pub fn kit_natives() -> Vec<Option<NativeMethod>> {
    vec![
        Some(datetime_std_date_time_service_std::datetime_std_date_time_service_std_do_now), // 9::0
        Some(datetime_std_date_time_service_std_unix::datetime_std_date_time_service_std_do_set_clock), // 9::1
        Some(datetime_std_date_time_service_std::datetime_std_date_time_service_std_do_get_utc_offset), // 9::2
    ]
}
