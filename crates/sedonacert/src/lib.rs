//! Rust port of the Sedona certification test harness `sedonacert.jar` (Java:
//! `reference/sedona/src/sedonacert/src/sedonacert`).
//!
//! `sedonacert [options] <host[:port]> <user> <pass>` connects to a device over SOX, runs the
//! certification tests against it and prints a report.  It works in `./sedona-cert` of the
//! current directory (deleted and re-created on every run).
//!
//! # Layout
//!
//! One module per Java class, as in the original:
//!
//! | Java                         | Rust |
//! |------------------------------|------|
//! | `sedonacert.Main`            | [`cli`] (the binary is `src/main.rs`, as in `sedonac`) |
//! | `sedonacert.Runner`          | [`runner`] |
//! | `sedonacert.Test` (+ `sedonac.test.Verifies`, `TestException`) | [`test`] |
//! | `sedonacert.Bundle`          | [`bundle`] |
//! | `sedonacert.sox.*`           | [`sox`]: `sox::sox` (the bundle) and one module per test |
//! | `sedonacert.prov.*`          | [`prov`]: `prov::prov` (the bundle), `prov::prov_test` (the base class) and one module per test |
//!
//! [`throwable`] is the stand-in for a thrown Java exception (no Java counterpart).
//!
//! # Differences from the original
//!
//! * Stack traces are printed as `Throwable.toString()` only, without the `\tat ...` frames,
//!   as everywhere in the port (see `crates/sedona-sox/DESIGN.md`).
//! * `Env.checkJavaVersion()` has no counterpart, `-ver` prints `Env.printVersion` without
//!   the `java.home` / `java.version` lines (as `crates/sedona`'s `env::print_version`), and
//!   for the same reason the report's `===Setup===` section has no `java.version:` line:
//!   there is no JVM whose version could be reported, and printing some other version under
//!   that label would be misleading.
//! * Output errors are swallowed, as by `java.io.PrintStream` (a closed pipe does not abort
//!   the harness).
//!
//! The timestamps of the log and the report are `Abstime.toString()` from `crates/sedona`,
//! with the JDK's zone names for the default zone and format locale (`BRT`, not TZif's
//! `-03`; see `sedona::util::time_zone`).  Their offsets come from the system's tzdata,
//! which can differ from the JDK's own copy for zones whose rules changed in between.
//!
//! # Oracle and gates
//!
//! `tests/java/run-oracle.sh` runs the ORIGINAL `sedonacert.jar` against a device running
//! the Rust VM (`svm --plat` on `platUnix.scode` / `platUnix.sab`, `TZ=UTC`) and records
//! its output, exit code, the device's output and the files it writes under
//! `./sedona-cert` in `tests/data/oracle`, plus the command line edge cases in
//! `tests/data/oracle/cli`.  `SERVER=svm32` does the same against the original 32-bit C VM
//! (docker image `sedona-svm32`): `tests/data/oracle/svm32` is identical apart from the VM's
//! build date.  The device runs with `TZ=UTC` because the app's `DateTimeServiceStd` saves
//! the host's UTC offset in `app.sab` (which the tool fetches into `sedona-cert/`).
//!
//! `tests/cert_gate.rs` runs this port the same way and requires the same output (only the
//! clock of the timestamps and the scratch path normalized; the zone name is compared, both
//! tools running with `TZ=America/Panama` (UTC-5 all year, so the recorded name holds in
//! every season and on every machine's local zone; Java and the port both call it `EST` in
//! the `en_US` / `en_CA` locales the oracle was recorded in, `GMT-05:00` in `en_GB`); the
//! lines listed above are dropped from the oracle only, as known deviations), the same exit code,
//! byte-identical `sedona-cert/` files and the same device output; `tests/cli.rs` does the
//! same for the edge cases.  Both hold the machine-wide VM lock (`$TMPDIR/sedona-vm.lock`).

pub mod bundle;
pub mod cli;
pub mod prov;
pub mod runner;
pub mod sox;
pub mod test;
pub mod throwable;

pub use bundle::{AnyBundle, Bundle, TestBody};
pub use runner::Runner;
pub use test::Test;
pub use throwable::Throwable;
