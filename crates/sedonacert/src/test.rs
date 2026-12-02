//
// Copyright (c) 2009 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   16 Jun 09  Brian Frank  Creation
//

//! Port of `sedonacert.Test`, with the helpers it inherits from `sedonac.test.Verifies`
//! and the `sedonac.test.TestException` a failed verify throws.
//!
//! The Java class is the abstract base of every test: its state (name, status, verify
//! count, failure) is [`Test`] and its abstract `run()` is [`crate::bundle::TestBody`].
//! A failed verify returns `Err(TestException)`, which the test body propagates with `?`.

use crate::throwable::{Result, Throwable};
use sedona::util::java::{double_to_string, float_to_string};
use sedona::{Link, Value};

/// The test has not run.
pub const NOTRUN: i32 = 0;
/// The test ran without throwing.
pub const PASS: i32 = 1;
/// The test threw.
pub const FAIL: i32 = 2;

/// The state of a certification test.
#[derive(Debug, Clone)]
pub struct Test {
    /// Name of the test.
    pub name: &'static str,

    /// Qualified name of the test (`<bundle>.<name>`, set by the bundle).
    pub qname: String,

    /// State of the test: [`NOTRUN`], [`PASS`], [`FAIL`].
    pub status: i32,

    /// If test failed, then this is the offending exception.
    pub failure: Option<Throwable>,

    /// Number of success verifies.
    pub verifies: i32,
}

impl Test {
    /// Construct with simple name of test.
    pub fn new(name: &'static str) -> Test {
        Test { name, qname: String::new(), status: NOTRUN, failure: None, verifies: 0 }
    }

    /// `verify(cond, msg)`: throw test exception.
    pub fn verify_msg(&mut self, cond: bool, msg: &str) -> Result<()> {
        if !cond {
            return Err(Throwable::test_exception(msg));
        }
        self.verifies += 1;
        Ok(())
    }

    /// `verify(cond)`
    pub fn verify(&mut self, cond: bool) -> Result<()> {
        self.verify_msg(cond, "failed")
    }

    /// `fail()`: the exception to throw.
    pub fn fail() -> Throwable {
        Throwable::test_exception("failed")
    }

    /// `fail(msg)`: the exception to throw.
    pub fn fail_msg(msg: &str) -> Throwable {
        Throwable::test_exception(msg)
    }

    /// `verifyEq(a, b)`, every overload: `a + " != " + b` on failure.
    pub fn verify_eq<T: JavaEq + ?Sized>(&mut self, a: &T, b: &T) -> Result<()> {
        if a.java_equals(b) {
            self.verify(true)
        } else {
            Err(Throwable::test_exception(&format!("{} != {}", a.java_to_string(), b.java_to_string())))
        }
    }
}

/// The equality and `toString()` a `verifyEq` overload uses.
pub trait JavaEq {
    fn java_equals(&self, other: &Self) -> bool;
    fn java_to_string(&self) -> String;
}

macro_rules! java_eq_by_value {
    ($($t:ty),*) => {$(
        impl JavaEq for $t {
            fn java_equals(&self, other: &Self) -> bool {
                self == other
            }
            fn java_to_string(&self) -> String {
                self.to_string()
            }
        }
    )*};
}

// verifyEq(int, int), verifyEq(long, long), verifyEq(boolean, boolean); array lengths are
// ints; Object overload: String, Value (Value.equals / toString), Link
java_eq_by_value!(i32, i64, usize, bool, str, String, Value, Link);

/// `verifyEq(float, float)`: `sedona.Float.equals` (NaN equals NaN).
impl JavaEq for f32 {
    fn java_equals(&self, other: &Self) -> bool {
        if self.is_nan() {
            other.is_nan()
        } else {
            self == other
        }
    }
    fn java_to_string(&self) -> String {
        float_to_string(*self)
    }
}

/// `verifyEq(double, double)`: `sedona.Double.equals` (NaN equals NaN).
impl JavaEq for f64 {
    fn java_equals(&self, other: &Self) -> bool {
        if self.is_nan() {
            other.is_nan()
        } else {
            self == other
        }
    }
    fn java_to_string(&self) -> String {
        double_to_string(*self)
    }
}

/// `verifyEq(Object, Object)` with a possibly `null` String or Value: `a == b` or
/// `a.equals(b)`, else `a + " != " + b` (`null` printed as `null`).
impl<T: JavaEq + Clone> JavaEq for Option<T> {
    fn java_equals(&self, other: &Self) -> bool {
        match (self, other) {
            (None, None) => true,
            (Some(a), Some(b)) => a.java_equals(b),
            _ => false,
        }
    }
    fn java_to_string(&self) -> String {
        match self {
            Some(v) => v.java_to_string(),
            None => "null".to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verifies_count_and_messages() {
        let mut t = Test::new("x");
        assert_eq!(t.status, NOTRUN);
        t.verify(true).unwrap();
        t.verify_eq(&3, &3).unwrap();
        t.verify_eq(&f32::NAN, &f32::NAN).unwrap();
        assert_eq!(t.verifies, 3);
        assert_eq!(t.verify_eq(&1, &2).unwrap_err().to_java_string(), "sedonac.test.TestException: 1 != 2");
        assert_eq!(t.verify_eq(&2.04f32, &1f32).unwrap_err().to_java_string(), "sedonac.test.TestException: 2.04 != 1.0");
        assert_eq!(t.verify_eq(&256f64, &0.5).unwrap_err().to_java_string(), "sedonac.test.TestException: 256.0 != 0.5");
        assert_eq!(t.verify(false).unwrap_err().to_java_string(), "sedonac.test.TestException: failed");
        assert_eq!(
            t.verify_eq(&None, &Some("soxcert".to_string())).unwrap_err().to_java_string(),
            "sedonac.test.TestException: null != soxcert"
        );
        assert_eq!(
            t.verify_eq(&Value::int(-37), &Value::int(0)).unwrap_err().to_java_string(),
            "sedonac.test.TestException: -37 != 0"
        );
        assert_eq!(
            t.verify_eq(&None, &Some(Value::float(1066.0))).unwrap_err().to_java_string(),
            "sedonac.test.TestException: null != 1066.0"
        );
        assert_eq!(Test::fail().to_java_string(), "sedonac.test.TestException: failed");
        assert_eq!(t.verifies, 3);
    }
}
