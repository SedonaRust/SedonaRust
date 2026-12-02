//! Natives of the serial and datetimeStd kits, called from small
//! hand-assembled scode images (the test image has no tests for them), and
//! compared with what the original 32-bit C VM prints and returns for the
//! very same image files.  The inet natives are covered by the inet tests
//! of the golden suite.
//!
//! The expectations are in `tests/golden/kit_natives.txt`, produced by the
//! original (`bin/svm32` under qemu in the sedona-svm32 container, see
//! README.md), with TZ=UTC and stdout and stderr captured separately:
//!
//! ```sh
//! SVM_DUMP_IMAGES=/some/dir cargo test -p sedona-vm --test kit_natives dump_images -- --ignored
//! # in /some/dir, for each <name> of names.txt:
//! #   echo "### <name>"; TZ=UTC qemu-i386 svm32 <name>.scode 2>err; echo "exit=$?"; sed 's/^/stderr: /' err
//! ```

mod common;

use std::process::Command;

use common::*;
use sedona_vm::scode::*;

/// `x; ReturnPop` as main: the VM exits with x.
fn ret(name: &'static str, body: &[u8]) -> (&'static str, Vec<u8>) {
    (name, main_image(&[body, &[ReturnPop]].concat()))
}

/// `SerialPortNative.doInitNative(port, 9600, 8, 1, 0, 0, false)`
fn serial_init(port: u8) -> Vec<u8> {
    [
        &[LoadNull, LoadIntU1, port, LoadIntU2][..],
        &u2(9600),
        &[LoadIntU1, 8, LoadI1, LoadI0, LoadI0, LoadI0],
        &call_native(3, 0, 8),
    ]
    .concat()
}

fn cases() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        // serial: nothing is open
        ret("serialClose", &[&[LoadNull, LoadI1][..], &call_native(3, 1, 2)].concat()),
        ret("serialRead", &[&[LoadNull, LoadI1][..], &call_native(3, 2, 2)].concat()),
        ret("serialWrite", &[&[LoadNull, LoadI1, LoadIntU1, 65][..], &call_native(3, 3, 3)].concat()),
        ret("serialReadBytes", &[&[LoadNull, LoadI1, LoadNull, LoadI0, LoadI4][..], &call_native(3, 4, 5)].concat()),
        ret("serialWriteBytes", &[&[LoadNull, LoadI1, LoadNull, LoadI0, LoadI4][..], &call_native(3, 5, 5)].concat()),
        // serial: port numbers out of range
        ret("serialInitPort0", &serial_init(0)),
        ret("serialInitPort33", &serial_init(33)),
        ret("serialClosePort33", &[&[LoadNull, LoadIntU1, 33][..], &call_native(3, 1, 2)].concat()),
        ret("serialClosePortM1", &[&[LoadNull, LoadIM1][..], &call_native(3, 1, 2)].concat()),
        // serial: a device which does not exist
        ret("serialInitNoDevice", &serial_init(31)),
        // datetimeStd: now is after 2000, and with TZ=UTC the offset is 0
        ret("datetimeNow", &[CallNativeWide, 9, 0, 0, LoadL0, LongGt]),
        ret("datetimeUtcOffset", &call_native(9, 2, 0)),
        // inet: finishConnect of a closed socket (-1) is "still pending",
        // that of another bad descriptor is "finished"
        ret("tcpFinishConnectClosed", &[&[LoadDataAddr, LoadIM1, Store32BitFieldU1, 4, LoadDataAddr][..], &call_native(2, 1, 1)].concat()),
        ret("tcpFinishConnectM5", &[&[LoadDataAddr, LoadIntU1, 5, IntNeg, Store32BitFieldU1, 4, LoadDataAddr][..], &call_native(2, 1, 1)].concat()),
        // sys: zero length transfers never look at the (null) buffer;
        // FileStore.remove/rename of a null name: stat/rename get EFAULT
        ret(
            "sysNullZeroLength",
            &[
                &[LoadIntU1, 0x5a, LoadNull, LoadI0, LoadI0, CallNativeVoid, 0, 17, 4][..], // setBytes
                &[LoadIntU1, 0xff, LoadNull, LoadI0, LoadI0, CallNativeVoid, 0, 18, 4], // andBytes
                &[LoadNull, LoadI0, LoadNull, LoadI0, LoadI0, CallNativeVoid, 0, 1, 5], // copy
                &[LoadNull, LoadI0, LoadI0],
                &call_native(0, 42, 3), // StdOutStream.doWriteBytes: 1
                &[LoadNull],
                &call_native(0, 61, 1), // FileStore.remove(null): 1
                &[LoadI1, IntShiftL, IntAdd, LoadNull, LoadNull],
                &call_native(0, 54, 2), // FileStore.rename(null, null): 0
                &[LoadI2, IntShiftL, IntAdd],
            ]
            .concat(),
        ),
    ]
}

/// Write the images for a run of the original VM.
#[test]
#[ignore = "only to (re)generate tests/golden/kit_natives.txt with the original VM"]
fn dump_images() {
    let dir = std::path::PathBuf::from(std::env::var("SVM_DUMP_IMAGES").expect("SVM_DUMP_IMAGES"));
    let mut names = String::new();
    for (name, image) in cases() {
        std::fs::write(dir.join(format!("{name}.scode")), image).unwrap();
        names.push_str(&format!("{name}\n"));
    }
    std::fs::write(dir.join("names.txt"), names).unwrap();
}

struct Golden {
    name: String,
    stdout: String,
    stderr: String,
    exit: i32,
}

/// Parse the golden file: "### name", stdout lines, "exit=N",
/// "stderr: ..." lines.
fn golden() -> Vec<Golden> {
    let text = include_str!("golden/kit_natives.txt");
    let mut result: Vec<Golden> = Vec::new();
    let mut in_stdout = false;
    for line in text.lines() {
        if let Some(name) = line.strip_prefix("### ") {
            result.push(Golden { name: name.to_string(), stdout: String::new(), stderr: String::new(), exit: -1 });
            in_stdout = true;
        } else if let Some(code) = line.strip_prefix("exit=") {
            result.last_mut().expect("exit without case").exit = code.parse().unwrap();
            in_stdout = false;
        } else if let Some(err) = line.strip_prefix("stderr: ") {
            let g = result.last_mut().expect("stderr without case");
            g.stderr.push_str(err);
            g.stderr.push('\n');
        } else if in_stdout {
            let g = result.last_mut().expect("output without case");
            g.stdout.push_str(line);
            g.stdout.push('\n');
        }
    }
    result
}

/// Strip the banner from a golden section.
fn golden_body(out: &str) -> String {
    let tail = "refSize:   4\n\n";
    let at = out.find(tail).expect("banner in golden") + tail.len();
    normalize(&out[at..])
}

#[test]
fn same_as_the_original_vm() {
    let dir = scratch_dir("kit-natives");
    let golden = golden();
    let cases = cases();
    assert_eq!(
        golden.iter().map(|g| g.name.as_str()).collect::<Vec<_>>(),
        cases.iter().map(|c| c.0).collect::<Vec<_>>(),
        "golden file out of date"
    );
    let mut failures = Vec::new();
    for ((name, image), g) in cases.iter().zip(&golden) {
        if *name == "serialInitNoDevice" && std::path::Path::new("/dev/ttyS31").exists() {
            continue; // this host has the device
        }
        let file = format!("{name}.scode");
        std::fs::write(dir.join(&file), image).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_svm")).current_dir(&dir).env("TZ", "UTC").arg(&file).output().expect("run svm");
        let run = Run { stdout: out.stdout, exit: out.status.code().expect("exit code") };
        let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
        let expected = golden_body(&g.stdout);
        if run.body() != expected || run.exit != g.exit || stderr != g.stderr {
            failures.push(format!(
                "{}: exit {} (original {})\n--- svm\n{}--- original\n{}--- svm stderr\n{}--- original stderr\n{}",
                name,
                run.exit,
                g.exit,
                run.body(),
                expected,
                stderr,
                g.stderr
            ));
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(failures.is_empty(), "{} of {} images differ:\n{}", failures.len(), cases.len(), failures.join("\n"));
}
