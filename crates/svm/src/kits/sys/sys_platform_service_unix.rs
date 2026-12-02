//
// Copyright 2012 Tridium, Inc. All Rights Reserved.
// Licensed under the Academic Free License version 3.0
//
// History:
//    2012 Apr 10   Elizabeth McKenney   Adapted from win32
//
// Port of src/kits/sys/native/unix/sys_PlatformService_unix.c
//

use crate::sedona::*;

/// `PLATFORM_ID` of the generated sedonaPlatform.h: the id of the platform
/// manifest (platforms/src/generic/unix/generic-unix.xml),
/// `tridium-generic-unix-${sedona.env.version}`.
pub const PLATFORM_ID: &str = concat!("tridium-generic-unix-", env!("CARGO_PKG_VERSION"));

/// `PLAT_BUILD_VERSION`, which the build passes on the compiler command
/// line: the Sedona version.
pub const PLAT_BUILD_VERSION: &str = env!("CARGO_PKG_VERSION");

// Str PlatformService.doPlatformId()
pub fn sys_platform_service_do_platform_id(vm: &mut SedonaVm, _params: usize) -> NativeResult {
    aval_cell(vm.literal(PLATFORM_ID))
}

// Str PlatformService.getPlatVersion()
pub fn sys_platform_service_get_plat_version(vm: &mut SedonaVm, _params: usize) -> NativeResult {
    aval_cell(vm.literal(PLAT_BUILD_VERSION))
}

// long PlatformService.getNativeMemAvailable()
pub fn sys_platform_service_get_native_mem_available(_vm: &mut SedonaVm, _params: usize) -> NativeResult {
    wrap_unsigned_long(native_mem_available())
}

/// `info.freeram * (long)info.mem_unit` is computed in the 32-bit
/// `unsigned long` of the i386 build and then widened to int64_t: the
/// byte count wraps modulo 2^32.
fn wrap_unsigned_long(bytes: i64) -> i64 {
    bytes & 0xffff_ffff
}

/// Free physical memory in bytes, or 0 if it cannot be determined.
///
/// The C code asks the kernel (`sysinfo()`: freeram * mem_unit on Linux,
/// `host_statistics()`: free_count * pagesize on Darwin).  Those calls need
/// FFI; the port reads the same numbers from where the system publishes
/// them.
pub fn native_mem_available() -> i64 {
    if let Ok(meminfo) = std::fs::read_to_string("/proc/meminfo") {
        return parse_meminfo(&meminfo).unwrap_or(0);
    }
    if cfg!(target_os = "macos") {
        if let Ok(out) = std::process::Command::new("/usr/bin/vm_stat").output() {
            return parse_vm_stat(&String::from_utf8_lossy(&out.stdout)).unwrap_or(0);
        }
    }
    0
}

/// `MemFree:` of /proc/meminfo (in kB), as bytes.
fn parse_meminfo(meminfo: &str) -> Option<i64> {
    let line = meminfo.lines().find(|l| l.starts_with("MemFree:"))?;
    let kb: i64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kb * 1024)
}

/// `Pages free` of vm_stat times the page size from its header line.
fn parse_vm_stat(vm_stat: &str) -> Option<i64> {
    let header = vm_stat.lines().next()?;
    let page_size: i64 = header.split("page size of ").nth(1)?.split_whitespace().next()?.parse().ok()?;
    let line = vm_stat.lines().find(|l| l.starts_with("Pages free:"))?;
    let pages: i64 = line.split(':').nth(1)?.trim().trim_end_matches('.').parse().ok()?;
    Some(pages * page_size)
}

#[cfg(test)]
mod tests {
    #[test]
    fn mem_available_wraps_like_a_32_bit_unsigned_long() {
        assert_eq!(super::wrap_unsigned_long(6 << 30), 2 << 30);
        assert_eq!(super::wrap_unsigned_long(3 << 30), 3 << 30);
        assert_eq!(super::wrap_unsigned_long(0), 0);
    }

    use super::*;

    #[test]
    fn platform_strings() {
        assert_eq!(PLATFORM_ID, "tridium-generic-unix-1.2.29");
        assert_eq!(PLAT_BUILD_VERSION, "1.2.29");
    }

    #[test]
    fn meminfo() {
        let s = "MemTotal:       16303428 kB\nMemFree:         1234 kB\nMemAvailable:   999 kB\n";
        assert_eq!(parse_meminfo(s), Some(1234 * 1024));
        assert_eq!(parse_meminfo("nothing"), None);
    }

    #[test]
    fn vm_stat() {
        let s = "Mach Virtual Memory Statistics: (page size of 16384 bytes)\nPages free:                                3651.\nPages active:  1.\n";
        assert_eq!(parse_vm_stat(s), Some(3651 * 16384));
        assert_eq!(parse_vm_stat(""), None);
    }
}
