//! Port of package `sedonac.util`.
//!
//! [`var_resolver`] (kit and platform versions / ids) and [`doc_parser`] (docs) are used by
//! the pipelines.  [`c_str_gen`], [`scode_gen`], [`scode_parser`] and [`scode_validator`]
//! are standalone developer tools with their own `main`, reachable from the original
//! command line only through its `sedonac.util.X` class-name dispatch.

pub mod c_str_gen;
pub mod doc_parser;
pub mod java_map;
pub mod java_sort;
pub mod scode_gen;
pub mod scode_parser;
pub mod scode_validator;
pub mod var_resolver;

pub use doc_parser::{DocNode, DocParser};
pub use var_resolver::VarResolver;
