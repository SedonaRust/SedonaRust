//
// Copyright (c) 2019 Andrey Skvortsov <andrej.skvortzov@gmail.com>
// Licensed under the Academic Free License version 3.0
//
// Port of src/kits/datetimeStd/native/unix/datetimeStd_DateTimeServiceStd_unix.c
//

use std::io::Write;

use rustix::time::{clock_settime, ClockId, Timespec};

use super::datetime_std_date_time_service_std::SEDONA_EPOCH_OFFSET_SECS;
use crate::kits::inet::inet_util_std::errno_msg;
use crate::sedona::*;

// void doSetClock
pub fn datetime_std_date_time_service_std_do_set_clock(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let mut nanos = vm.param_wide(params, 0); // param 0+1
    nanos = nanos.wrapping_add(SEDONA_EPOCH_OFFSET_SECS * 1000 * 1000 * 1000);

    // the i386 build's tv_sec is a 32-bit long: after 2038 it wraps
    // (negative, which clock_settime rejects with EINVAL)
    let ts = Timespec { tv_sec: (nanos / (1000 * 1000 * 1000)) as i32 as _, tv_nsec: (nanos % (1000 * 1000 * 1000)) as _ };

    if let Err(err) = clock_settime(ClockId::Realtime, ts) {
        // perror("failed to set time")
        vm.flush();
        // writeln! rather than eprintln!, which panics on a write error
        let _ = writeln!(std::io::stderr(), "failed to set time: {}", errno_msg(err));
        return NULL_CELL;
    }
    // system("hwclock -w")
    vm.flush();
    let _ = std::process::Command::new("/bin/sh").arg("-c").arg("hwclock -w").status();
    NULL_CELL
}
