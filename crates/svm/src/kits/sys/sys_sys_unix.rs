//
// Copyright (c) 2008Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
// 	5 Dec 08  Matthew Giannini Creation
//
// Port of src/kits/sys/native/unix/sys_Sys_unix.c
//

use std::time::{Duration, Instant};

use crate::sedona::*;

// static Str sys_Sys_platformType()
pub fn sys_sys_platform_type(vm: &mut SedonaVm, _params: usize) -> NativeResult {
    // PLATFORM_TYPE is not defined for the generic unix platform
    aval_cell(vm.literal("sys::PlatformService"))
}

// static void Sys.sleep(Time t)
pub fn sys_sys_sleep(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let ns = vm.param_wide(params, 0);
    if !vm.sys.ticks.advance_virtual(ns) {
        sleep(ns);
    }
    NULL_CELL
}

/// The body of `sys_Sys_sleep`, which main.c also calls directly:
/// `nanosleep` for `ns` nanoseconds.
///
/// How late the sleep returns is up to the host, and the tests which count
/// cycles on the 10ms `Sys.ticks` clock are sensitive to it (measured with
/// this VM on macOS: with a sleep which is never late timing::TimerTest
/// counts 257 verifies and pricomp::PrioBoolTest 164; with this plain
/// sleep on a quiet machine 238..242 and 156; the original under qemu in
/// Docker 247..249 and 156; on the same machine while it was busy and its
/// sleeps returned several ms late, 230 and 152).  The port sleeps the way
/// the C code does and does not try to correct the host.
pub fn sleep(ns: i64) {
    if ns <= 0 {
        return;
    }
    std::thread::sleep(Duration::from_nanos(ns as u64));
}

/// The C code derives the time from `times()`, the process clock which
/// advances in units of `1/sysconf(_SC_CLK_TCK)` seconds: it accumulates
/// the clock ticks elapsed between calls in `cycles_total`, starting from
/// the absolute value of the first reading, and scales them to nanoseconds.
/// Sedona code therefore sees a monotonic clock with a resolution of 10ms
/// which starts at some arbitrary non-zero value.
///
/// The port keeps the resolution, the arithmetic and its overflow
/// behaviour, but reads the host's monotonic clock: the first reading is
/// the machine's uptime where that is available (what `times()` returns on
/// Linux) and an arbitrary constant elsewhere.
///
/// Not in the original: when the environment variable `SVM_VIRTUAL_CLOCK` is
/// set (to anything) when the VM starts, the clock is virtual instead, for
/// deterministic tests of time-dependent Sedona code.  `Sys.ticks` then starts
/// at [`VIRTUAL_START`] and only moves when Sedona code calls `Sys.sleep`,
/// which advances it by the requested time and returns at once.  The sleeps of
/// main.c's yield and hibernate loops are not affected.  Without the variable
/// nothing changes.
pub struct Ticks {
    start: Option<Instant>,
    /// clock ticks at `start` (the first `times()` reading)
    first_cycles: u64,
    /// the virtual clock in nanoseconds, if `SVM_VIRTUAL_CLOCK` is set
    virtual_ns: Option<i64>,
}

/// The first `Sys.ticks` value of the virtual clock: 1000 s, a multiple of the
/// real clock's 10ms resolution.
pub const VIRTUAL_START: i64 = 1_000_000_000_000;

/// `sysconf(_SC_CLK_TCK)`
const CYCLES_PER_SEC: u64 = 100;

impl Default for Ticks {
    fn default() -> Ticks {
        let virtual_ns = std::env::var_os("SVM_VIRTUAL_CLOCK").map(|_| VIRTUAL_START);
        Ticks { start: None, first_cycles: 0, virtual_ns }
    }
}

impl Ticks {
    fn uptime_cycles() -> u64 {
        // seconds since boot, e.g. "12345.67 54321.00"
        std::fs::read_to_string("/proc/uptime")
            .ok()
            .and_then(|s| s.split_whitespace().next().and_then(|up| up.parse::<f64>().ok()))
            .map(|secs| (secs * CYCLES_PER_SEC as f64) as u64)
            .filter(|&cycles| cycles > 0)
            // one hour
            .unwrap_or(3600 * CYCLES_PER_SEC)
    }

    /// `cycles_total` now
    fn cycles_total(&mut self) -> u64 {
        match self.start {
            None => {
                // first time only
                self.first_cycles = Self::uptime_cycles();
                self.start = Some(Instant::now());
                self.first_cycles
            }
            Some(start) => {
                let elapsed = start.elapsed().as_nanos() / (1_000_000_000 / CYCLES_PER_SEC as u128);
                self.first_cycles.wrapping_add(elapsed as u64)
            }
        }
    }

    pub fn ticks(&mut self) -> i64 {
        if let Some(ns) = self.virtual_ns {
            return ns;
        }
        ticks_of_cycles(self.cycles_total())
    }

    /// A virtual clock with this start value (see [`Ticks`]).
    pub fn new_virtual(start: i64) -> Ticks {
        Ticks { start: None, first_cycles: 0, virtual_ns: Some(start) }
    }

    /// With a virtual clock: advance it by `ns` (if positive) and return true.
    /// With the real clock: return false (the caller sleeps).
    pub fn advance_virtual(&mut self, ns: i64) -> bool {
        match self.virtual_ns.as_mut() {
            Some(t) => {
                if ns > 0 {
                    *t = t.wrapping_add(ns);
                }
                true
            }
            None => false,
        }
    }
}

/// `ticks = (((int64_t)(1000L*1000L*1000L*cycles_total)) / cycles_per_sec)`
/// where cycles_total and cycles_per_sec are uint64_t: the product wraps
/// at 64 bits and the division is unsigned.
pub fn ticks_of_cycles(cycles_total: u64) -> i64 {
    (1_000_000_000u64.wrapping_mul(cycles_total) / CYCLES_PER_SEC) as i64
}

// static long Sys.ticks()
pub fn sys_sys_ticks(vm: &mut SedonaVm, _params: usize) -> NativeResult {
    vm.sys_ticks()
}

impl SedonaVm {
    /// `sys_Sys_ticks(NULL, NULL)` as main.c calls it
    pub fn sys_ticks(&mut self) -> i64 {
        self.sys.ticks.ticks()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ticks_scale_and_wrap_like_the_c_expression() {
        assert_eq!(ticks_of_cycles(0), 0);
        assert_eq!(ticks_of_cycles(1), 10_000_000);
        assert_eq!(ticks_of_cycles(100), 1_000_000_000);
        // 2^64 / 10^9 clock ticks is where the product wraps
        assert_eq!(ticks_of_cycles(18_446_744_073), 184_467_440_730_000_000);
        assert_eq!(ticks_of_cycles(18_446_744_074), ((18_446_744_074u128 * 1_000_000_000) % (1 << 64)) as i64 / 100);
    }

    #[test]
    fn sleep_is_not_shorter_than_asked() {
        let t = Instant::now();
        sleep(20_000_000);
        assert!(t.elapsed() >= Duration::from_millis(20));
        let t = Instant::now();
        sleep(0);
        sleep(-5);
        assert!(t.elapsed() < Duration::from_millis(5));
    }

    #[test]
    fn virtual_clock_moves_only_on_sleep() {
        let mut t = Ticks::new_virtual(VIRTUAL_START);
        assert_eq!(t.ticks(), VIRTUAL_START);
        std::thread::sleep(Duration::from_millis(15));
        assert_eq!(t.ticks(), VIRTUAL_START);
        let w = Instant::now();
        assert!(t.advance_virtual(3_600_000_000_000));
        assert!(w.elapsed() < Duration::from_millis(5));
        assert_eq!(t.ticks(), VIRTUAL_START + 3_600_000_000_000);
        assert!(t.advance_virtual(-7));
        assert!(t.advance_virtual(0));
        assert_eq!(t.ticks(), VIRTUAL_START + 3_600_000_000_000);
        let mut real = Ticks { start: None, first_cycles: 0, virtual_ns: None };
        assert!(!real.advance_virtual(1));
    }

    #[test]
    fn ticks_are_monotonic_non_zero_and_in_10ms_steps() {
        let mut t = Ticks { start: None, first_cycles: 0, virtual_ns: None };
        let a = t.ticks();
        assert!(a > 0);
        assert_eq!(a % 10_000_000, 0);
        std::thread::sleep(Duration::from_millis(25));
        let b = t.ticks();
        assert_eq!(b % 10_000_000, 0);
        assert!(b - a >= 20_000_000, "{a} {b}");
    }
}
