//
// Copyright (c) 2009 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   16 Jun 09  Brian Frank  Creation
//

//! Port of `sedonacert.Bundle`: the base class for a group of Tests.
//!
//! In Java each test holds references to its runner and bundle, and the concrete bundle
//! classes (`Sox`, `Prov`) carry fields the tests share (`soxCertId`, the backup files).
//! Here a [`Bundle`] owns its tests' state ([`Test`]), their bodies ([`TestBody`]) and the
//! shared fields (`S`); a body gets the runner and the bundle's fields passed in.  The
//! runner keeps its bundles as [`AnyBundle`] trait objects.

use crate::runner::Runner;
use crate::test::Test;
use crate::throwable::Result;

/// `Test.run()`: the body of a certification test whose bundle has the fields `S`.
pub trait TestBody<S> {
    /// The simple name the Java test passes to `super(name)`.
    fn name(&self) -> &'static str;

    /// Run the test, return an exception on failure; if no exception is returned we
    /// consider the test successful.
    fn run(&mut self, t: &mut Test, runner: &mut Runner, bundle: &mut S) -> Result<()>;
}

/// A group of tests sharing the fields `S`.
pub struct Bundle<S> {
    /// Name of this bundle.
    pub name: String,

    /// Children tests for this bundle.
    pub tests: Vec<Test>,

    bodies: Vec<Box<dyn TestBody<S>>>,

    /// The fields of the concrete bundle class.
    pub state: S,
}

impl<S> Bundle<S> {
    /// Construct with runner (here: the fields the bundle class adds).
    pub fn new(name: &str, bodies: Vec<Box<dyn TestBody<S>>>, state: S) -> Bundle<S> {
        let tests = bodies
            .iter()
            .map(|b| {
                let mut test = Test::new(b.name());
                test.qname = format!("{}.{}", name, test.name);
                test
            })
            .collect();
        Bundle { name: name.to_string(), tests, bodies, state }
    }
}

/// What the runner needs from a bundle, whatever its fields.
pub trait AnyBundle {
    /// Name of this bundle.
    fn name(&self) -> &str;

    /// Children tests for this bundle.
    fn tests(&self) -> &[Test];

    /// Children tests for this bundle.
    fn tests_mut(&mut self) -> &mut [Test];

    /// `tests[index].run()`
    fn run_test(&mut self, index: usize, runner: &mut Runner) -> Result<()>;
}

impl<S> AnyBundle for Bundle<S> {
    fn name(&self) -> &str {
        &self.name
    }

    fn tests(&self) -> &[Test] {
        &self.tests
    }

    fn tests_mut(&mut self) -> &mut [Test] {
        &mut self.tests
    }

    fn run_test(&mut self, index: usize, runner: &mut Runner) -> Result<()> {
        self.bodies[index].run(&mut self.tests[index], runner, &mut self.state)
    }
}
