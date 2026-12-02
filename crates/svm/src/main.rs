//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   3 Mar 07  Brian Frank  Creation
//
// Port of src/native/vm/main.c
//

use std::io::Write;

use sedona_vm::errorcodes::*;
use sedona_vm::kits::sys::sys_platform_service_unix::PLAT_BUILD_VERSION;
use sedona_vm::kits::sys::sys_sys_unix;
use sedona_vm::memory::{REF_SIZE, SCODE_BLOCK_SIZE};
use sedona_vm::nativetable;
use sedona_vm::SedonaVm;

/// `printf`
macro_rules! printf {
    ($($arg:tt)*) => {{
        let _ = write!(std::io::stdout(), $($arg)*);
    }};
}

////////////////////////////////////////////////////////////////
// Main
////////////////////////////////////////////////////////////////

fn main() {
    restore_sigpipe();
    let argv: Vec<Vec<u8>> = std::env::args_os().map(os_bytes).collect();
    let result = real_main(&argv);
    let _ = std::io::stdout().flush();
    std::process::exit(result);
}

/// The Rust runtime sets SIGPIPE to SIG_IGN before `main`; the C process
/// keeps the default disposition, so a write to a closed stdout (`svm ... |
/// head`) kills it with SIGPIPE.  Restore that, as the port's writes ignore
/// their errors and would otherwise keep the VM running into a dead pipe.
fn restore_sigpipe() {
    #[cfg(unix)]
    // SAFETY: signal() with SIG_DFL installs no handler, so there is no
    // async-signal-safety concern; it runs first thing in main, before any
    // other thread exists.  std has no API to set a signal disposition.
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
}

/// A command line argument as the bytes of the C string in `argv`.
fn os_bytes(arg: std::ffi::OsString) -> Vec<u8> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        arg.into_vec()
    }
    #[cfg(not(unix))]
    {
        arg.to_string_lossy().into_owned().into_bytes()
    }
}

/// A C file name as a host path.
fn path(name: &[u8]) -> std::path::PathBuf {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        std::path::PathBuf::from(std::ffi::OsStr::from_bytes(name))
    }
    #[cfg(not(unix))]
    {
        std::path::PathBuf::from(String::from_utf8_lossy(name).into_owned())
    }
}

fn real_main(argv: &[Vec<u8>]) -> i32 {
    let argc = argv.len();
    let exe: &[u8] = argv.first().map_or(b"svm", |a| a.as_slice());
    let mut run_as_platform = false;
    let mut filename: Option<&[u8]> = None;
    let mut opt_count = 0;

    // parse arguments
    for arg in argv.iter().skip(1) {
        if arg.first() == Some(&b'-') {
            if arg == b"--?" {
                return print_usage(exe);
            }
            if arg == b"--ver" {
                return print_version();
            }

            if arg == b"--plat" {
                run_as_platform = true;
            } else if arg.starts_with(b"--home=") {
                let home = &arg[7..];
                if arg.len() < 8 {
                    return print_usage(exe);
                }
                if std::env::set_current_dir(path(home)).is_err() {
                    return print_usage(exe);
                }
                opt_count += 1;
            }
        } else if filename.is_none() {
            filename = Some(arg);
        }
    }

    print_version();
    if run_as_platform {
        run_in_platform_mode()
    } else {
        let Some(filename) = filename else {
            print_usage(exe);
            return ERR_INPUT_FILE_NOT_FOUND;
        };
        // argc - (2 + optCount), argv + (2+optCount): the main args are
        // whatever follows the scode file, provided the options precede it
        let vm_argv = argv.get(2 + opt_count..argc).unwrap_or(&[]);
        run_in_standalone_mode(filename, vm_argv)
    }
}

////////////////////////////////////////////////////////////////
// Platform VM
////////////////////////////////////////////////////////////////

fn run_in_platform_mode() -> i32 {
    let mut result;
    let scode: &[u8] = b"kits.scode";
    let app: &[u8] = b"app.sab";
    let mut quit = false;

    // the VM of the previous run, whose native state lives on
    let mut prev: Option<SedonaVm> = None;

    printf!("Running SVM in Platform Mode\n");
    loop {
        check_staged(scode);
        check_staged(app);

        let mut vm = match common_vm_setup(scode) {
            Ok(vm) => vm,
            Err(result) => return result,
        };
        if let Some(old) = prev.take() {
            vm.inherit_native_state(old);
        }
        vm.set_args(&[app]);

        result = vm.vm_run();
        while result == ERR_HIBERNATE || result == ERR_YIELD {
            //  Simulate hibernate and yield
            if result == ERR_HIBERNATE {
                printf!("-- Simulated hibernate --\n");
            } else {
                sys_sys_unix::sleep(vm.yield_ns);
                vm.yield_ns = 0;
            }

            result = vm.vm_resume();
        }

        if result != 0 {
            if result == ERR_RESTART {
                printf!("Restarting VM\n\n");
            } else {
                printf!("Cannot run VM ({})\n", result);
                quit = true;
            }
        } else {
            printf!("Quitting\n");
            quit = true;
        }
        if quit {
            break;
        }
        prev = Some(vm);
    }

    result
}

////////////////////////////////////////////////////////////////
// Standalone VM
////////////////////////////////////////////////////////////////

fn run_in_standalone_mode(filename: &[u8], vm_argv: &[Vec<u8>]) -> i32 {
    let mut vm = match common_vm_setup(filename) {
        Ok(vm) => vm,
        Err(result) => return result,
    };

    // setup arguments
    vm.set_args(vm_argv);

    // run the VM
    let t1 = vm.sys_ticks();
    let mut result = vm.vm_run();

    while result == ERR_HIBERNATE || result == ERR_YIELD {
        //  Simulate hibernate and yield
        if result == ERR_HIBERNATE {
            printf!("-- Simulated hibernate --\n");
        } else {
            printf!("Simulate yield {} ", vm.yield_ns);
            sys_sys_unix::sleep(vm.yield_ns);
            vm.yield_ns = 0;
        }
        result = vm.vm_resume();
    }

    // done
    if result != 0 {
        printf!("Cannot run VM ({})\n", result);
        return result;
    }
    let t2 = vm.sys_ticks();

    printf!("\n");
    printf!("VM Completed\n");
    printf!("Total Time       = {} ms\n", t2.wrapping_sub(t1) / 1000000);
    printf!("Assert Successes = {}\n", vm.assert_successes as i32);
    printf!("Assert Failures  = {}\n", vm.assert_failures as i32);
    printf!("\n");
    if vm.assert_failures == 0 {
        printf!("--\n");
        printf!("-- All svm tests passed\n");
        printf!("--\n");
        0
    } else {
        printf!("--\n");
        printf!("-- {} TESTS FAILED!!!\n", vm.assert_failures as i32);
        printf!("--\n");
        vm.assert_failures as i32
    }
}

////////////////////////////////////////////////////////////////
// Common VM Setup
////////////////////////////////////////////////////////////////

/// This function initialize the following fields of the VM.
/// 1) stackMaxSize
/// 2) stackBaseAddr
/// 3) onAssertFailure callback
/// 4) nativeTable
/// 5) call function pointer
///
/// The following fields will still need to be initialized before
/// the VM can be run.
/// 1) args
/// 2) argsLen
///
/// (The C code reuses one SedonaVM struct and frees the previous image and
/// stack; here every setup makes a fresh VM, with a fresh address space.)
fn common_vm_setup(scode_file: &[u8]) -> Result<SedonaVm, i32> {
    // load scode
    let code = match load_file(scode_file) {
        Ok(code) => code,
        Err(result) => {
            let mut msg = format!("Cannot load input file ({}): ", result).into_bytes();
            msg.extend_from_slice(scode_file);
            msg.push(b'\n');
            let _ = std::io::stdout().write_all(&msg);
            return Err(result);
        }
    };

    // alloc stack (hardcoded for now), setup native method table
    let mut vm = SedonaVm::new(&code, nativetable::generic_unix(), Box::new(std::io::stdout()));

    // setup callbacks
    vm.on_assert_failure = Some(on_assert_failure);

    Ok(vm)
}

////////////////////////////////////////////////////////////////
// Print Usage
////////////////////////////////////////////////////////////////

/// `printf("%s", s)`: the raw bytes, whatever their encoding
fn print_bytes(parts: &[&[u8]]) {
    let _ = std::io::stdout().write_all(&parts.concat());
}

fn print_usage(exe: &[u8]) -> i32 {
    printf!("usage:\n");
    print_bytes(&[b"  ", exe, b" [options] <scode file> [<sab file>] [<Sedona main args>]\n"]);
    print_bytes(&[b"  ", exe, b" [options] --plat\n"]);
    printf!("options:\n");
    printf!("  --?       dump usage\n");
    printf!("  --ver     dump version\n");
    printf!("  --home=d  set current working directory\n");
    printf!("  --plat    run in platform mode. 'kits.scode[.stage]' and 'app.sab[.stage]'\n");
    printf!("            must be present in the working directory\n");
    printf!("main args:\n");
    printf!("  -ver      list the kits | versions in the image\n");
    printf!("  -test     run all tests\n");
    printf!("  -utest    run unit tests. next argument can be a kit, type or a specific test\n");
    0
}

////////////////////////////////////////////////////////////////
// Print Version
////////////////////////////////////////////////////////////////

fn print_version() -> i32 {
    // the scode images this VM runs are little endian whatever the host
    let endian = "little";
    printf!("\n");
    printf!("Sedona VM {}\n", PLAT_BUILD_VERSION);

    printf!("buildDate: {} {}\n", env!("SVM_BUILD_DATE"), env!("SVM_BUILD_TIME"));
    printf!("endian:    {}\n", endian);
    printf!("blockSize: {}\n", SCODE_BLOCK_SIZE);
    // sizeof(void*) of the original 32-bit build: the size of a Sedona
    // reference, not of a host pointer
    printf!("refSize:   {}\n", REF_SIZE);
    printf!("\n");
    0
}

////////////////////////////////////////////////////////////////
// Load File
////////////////////////////////////////////////////////////////

fn load_file(filename: &[u8]) -> Result<Vec<u8>, i32> {
    use std::io::Read;

    // open file
    let mut file = std::fs::File::open(path(filename)).map_err(|_| ERR_INPUT_FILE_NOT_FOUND)?;

    // read file into memory
    let mut addr = Vec::new();
    file.read_to_end(&mut addr).map_err(|_| ERR_CANNOT_READ_INPUT_FILE)?;

    // success
    Ok(addr)
}

//////////////////////////////////////////////////////////////////////////
// Staged Files
//////////////////////////////////////////////////////////////////////////

/// Checks if <filename>.stage exists. If so it is renamed to <filename>.
fn check_staged(filename: &[u8]) {
    let mut stage_name = filename.to_vec();
    stage_name.extend_from_slice(b".stage");
    if std::fs::File::open(path(&stage_name)).is_ok() {
        print_bytes(&[b"Moving ", &stage_name, b" to ", filename, b"\n"]);
        let _ = std::fs::remove_file(path(filename));
        let _ = std::fs::rename(path(&stage_name), path(filename));
    }
}

//////////////////////////////////////////////////////////////////////////
// VM Callbacks
//////////////////////////////////////////////////////////////////////////

fn on_assert_failure(vm: &mut SedonaVm, location: &[u8], linenum: u16) {
    vm.print(b"ASSERT FAILURE: ");
    vm.print(location);
    sedona_vm::vprintf!(vm, " [Line {}]\n", linenum);
}
