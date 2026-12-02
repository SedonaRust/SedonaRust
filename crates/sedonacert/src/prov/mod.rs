//! Port of package `sedonacert.prov`: the provisioning tests.  [`prov`] is the bundle
//! (`Prov.java`), [`prov_test`] the tests' base class (`ProvTest.java`); every other module
//! is one test class.

#[allow(clippy::module_inception)]
pub mod prov;
pub mod prov_add_kit;
pub mod prov_init;
pub mod prov_restore;
pub mod prov_test;
