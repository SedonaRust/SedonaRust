//! Port of package `sedonacert.sox`: the sox protocol tests.  [`sox`] is the bundle
//! (`Sox.java`, with the helpers the tests inherit from `sedona.Component`); every other
//! module is one test class.

#[allow(clippy::module_inception)]
pub mod sox;
pub mod sox_add;
pub mod sox_delete;
pub mod sox_invoke;
pub mod sox_links;
pub mod sox_login;
pub mod sox_query;
pub mod sox_read_write;
pub mod sox_rename;
pub mod sox_reorder;
pub mod sox_subscribe;
pub mod sox_update;
