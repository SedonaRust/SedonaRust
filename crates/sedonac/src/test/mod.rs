//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   12 Feb 07  Brian Frank  Creation
//

//! Port of package `sedonac.test`: the test suite `sedonac -test [name]` runs.
//!
//! [`Test`] is the original's `Test` + `Verifies` (the verify counters and helpers); a
//! failed verify panics with the `TestException`, which [`run_method`] catches like the
//! original's `InvocationTargetException`.  Each test class is a module with a
//! `pub fn methods() -> Vec<TestMethod>` listing its `test*` methods in the order the
//! original's reflection returned them (see `testdata/golden/sedonac-test.out`).
//!
//! `DaspTest` and the SOX tests (`SoxTest`, `SecurityTest`, `PstoreTest`, based on
//! [`abstract_sox_test`]) use the `sedona-sox` port; the SOX tests run the VM of
//! `{home}/bin` (see [`abstract_sox_test`]).  `compile_test::compile` is the `CompileTest`
//! base.

pub mod abstract_sox_test;
pub mod app_test;
pub mod compile_test;
pub mod dasp_test;
pub mod dead_code_test;
pub mod definite_assignment_test;
pub mod doc_parser_test;
pub mod kit_db_test;
pub mod manifest_test;
pub mod parser_test;
pub mod primitive_decode_test;
pub mod pstore_test;
pub mod security_test;
pub mod sox_test;
pub mod tokenizer_test;

use std::fmt::Debug;
use std::io::Write;

/// A test method: its name and body.
pub type TestMethod = (&'static str, fn(&mut Test));

/// The suite in the original's order: class name and its methods.
pub const TESTS: &[(&str, fn() -> Vec<TestMethod>)] = &[
    ("sedonac.test.TokenizerTest", tokenizer_test::methods),
    ("sedonac.test.ParserTest", parser_test::methods),
    ("sedonac.test.DefiniteAssignmentTest", definite_assignment_test::methods),
    ("sedonac.test.DeadCodeTest", dead_code_test::methods),
    ("sedonac.test.ManifestTest", manifest_test::methods),
    ("sedonac.test.KitDbTest", kit_db_test::methods),
    ("sedonac.test.AppTest", app_test::methods),
    ("sedonac.test.DocParserTest", doc_parser_test::methods),
    ("sedonac.test.DaspTest", dasp_test::methods),
    ("sedonac.test.SoxTest", sox_test::methods),
    ("sedonac.test.SecurityTest", security_test::methods),
    ("sedonac.test.PrimitiveDecodeTest", primitive_decode_test::methods),
    ("sedonac.test.PstoreTest", pstore_test::methods),
];

/// `Test` (with `Verifies`): one instance per test class.
#[derive(Debug, Default)]
pub struct Test {
    pub verified: i32,
    pub failed: i32,
}

/// `Test.run(testName)`: run every test (or only the class whose simple name is
/// `test_name`) and return the number of failures.
pub fn run(test_name: Option<&str>) -> i32 {
    let t1 = sedona::env::ticks();
    let mut total_verified = 0;
    let mut total_failed = 0;

    for (class, methods) in TESTS {
        if let Some(name) = test_name {
            if sedona::util::text_util::get_class_name(class) != name {
                continue;
            }
        }
        let mut test = Test::default();
        for (name, m) in methods() {
            test.run_method(class, name, m);
        }
        total_verified += test.verified;
        total_failed += test.failed;
    }

    let t2 = sedona::env::ticks();
    out_println!();
    if total_failed == 0 {
        out_println!("ALL TESTS PASSED {} total verifies [{}ms]", total_verified, t2 - t1);
    } else {
        out_println!("SOME TESTS FAILED {} total failures [{}ms]", total_failed, t2 - t1);
    }
    total_failed
}

impl Test {
    /// `run(Method m)`
    pub fn run_method(&mut self, class: &str, name: &str, m: fn(&mut Test)) {
        out_print!("-- {}.{}", class, name);
        let _ = std::io::stdout().flush();
        let start_verified = self.verified;

        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| m(self)));
        std::panic::set_hook(prev);

        match r {
            Ok(()) => out_println!(" [{} verifies]", self.verified - start_verified),
            Err(payload) => {
                self.failed += 1;
                out_println!("\nFAILED");
                let msg = payload
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| payload.downcast_ref::<&str>().map(|s| s.to_string()))
                    .unwrap_or_else(|| "java.lang.Error".to_string());
                // e.getTargetException().printStackTrace()
                eprintln!("{}", msg);
            }
        }
        let _ = std::io::stdout().flush();
    }

    ////////////////////////////////////////////////////////////////
    // Verify
    ////////////////////////////////////////////////////////////////

    /// `verify(cond, msg)`: count it, or throw `TestException(msg)`.
    #[track_caller]
    pub fn verify_msg(&mut self, cond: bool, msg: &str) {
        if cond {
            self.verified += 1;
        } else {
            fail_msg(msg);
        }
    }

    #[track_caller]
    pub fn verify(&mut self, cond: bool) {
        self.verify_msg(cond, "failed");
    }

    /// `verifyEq(a, b)` (all the overloads; the message uses `Debug` instead of Java's
    /// `toString`).
    #[track_caller]
    pub fn verify_eq<T: PartialEq + Debug>(&mut self, a: T, b: T) {
        if a == b {
            self.verify(true);
        } else {
            fail_msg(&format!("{:?} != {:?}", a, b));
        }
    }

    /// `verifyNotEq(int a, int b)`
    #[track_caller]
    pub fn verify_not_eq<T: PartialEq + Debug>(&mut self, a: T, b: T) {
        if a != b {
            self.verify(true);
        } else {
            fail_msg(&format!("{:?} == {:?}", a, b));
        }
    }

    /// `verifyEq(float, float)`: `sedona.Float.equals`, which is `isNaN(a) ? isNaN(b) : a == b`
    /// (NaN equals NaN; otherwise numeric `==`, so `-0.0f == 0.0f`).
    #[track_caller]
    pub fn verify_eq_f32(&mut self, a: f32, b: f32) {
        if float_equals(a, b) {
            self.verify(true);
        } else {
            fail_msg(&format!("{} != {}", sedona::util::java::float_to_string(a), sedona::util::java::float_to_string(b)));
        }
    }

    /// `verifyEq(double, double)`: `sedona.Double.equals`, which is
    /// `isNaN(a) ? isNaN(b) : a == b` (NaN equals NaN; otherwise numeric `==`).
    #[track_caller]
    pub fn verify_eq_f64(&mut self, a: f64, b: f64) {
        if double_equals(a, b) {
            self.verify(true);
        } else {
            fail_msg(&format!("{} != {}", sedona::util::java::double_to_string(a), sedona::util::java::double_to_string(b)));
        }
    }

    /// `testDir()`: `{home}/test`, created.
    pub fn test_dir(&mut self) -> std::path::PathBuf {
        let dir = sedona::env::home().join("test");
        let _ = std::fs::create_dir_all(&dir);
        self.verify(dir.exists());
        dir
    }
}

/// `sedona.Float.equals(float, float)`
fn float_equals(a: f32, b: f32) -> bool {
    if a.is_nan() { b.is_nan() } else { a == b }
}

/// `sedona.Double.equals(double, double)`
fn double_equals(a: f64, b: f64) -> bool {
    if a.is_nan() { b.is_nan() } else { a == b }
}

/// `fail()`
pub fn fail() -> ! {
    fail_msg("failed")
}

/// `fail(msg)`: throw a `TestException`.
pub fn fail_msg(msg: &str) -> ! {
    std::panic::panic_any(format!("sedonac.test.TestException: {}", msg))
}

#[cfg(test)]
mod tests {
    use super::Test;

    fn fails(f: impl FnOnce(&mut Test) + std::panic::UnwindSafe) -> bool {
        std::panic::catch_unwind(move || {
            let mut t = Test::default();
            f(&mut t);
        })
        .is_err()
    }

    /// `sedona.Float.equals` / `sedona.Double.equals`: NaN equals NaN, otherwise numeric `==`.
    #[test]
    fn verify_eq_float_double_follow_sedona_equals() {
        let mut t = Test::default();
        t.verify_eq_f32(-0.0, 0.0);
        t.verify_eq_f32(f32::NAN, f32::NAN);
        t.verify_eq_f32(2.04, 2.04);
        t.verify_eq_f64(-0.0, 0.0);
        t.verify_eq_f64(f64::NAN, f64::NAN);
        t.verify_eq_f64(256.0, 256.0);
        assert_eq!(t.verified, 6);
        assert!(fails(|t| t.verify_eq_f32(f32::NAN, 0.0)));
        assert!(fails(|t| t.verify_eq_f32(1.0, 2.0)));
        assert!(fails(|t| t.verify_eq_f64(0.0, f64::NAN)));
        assert!(fails(|t| t.verify_eq_f64(1.0, 2.0)));
    }
}
