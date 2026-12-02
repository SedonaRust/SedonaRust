//! Rust port of the core of `sedona.jar`: packages `sedona`, `sedona.util`, `sedona.xml`,
//! `sedona.manifest`, `sedona.kit`, `sedona.platform` and `sedona.offline`.
//!
//! # Layout
//!
//! One module per Java package, one file per Java class (snake case), except where noted.
//!
//! | Java                         | Rust                                                     |
//! |------------------------------|----------------------------------------------------------|
//! | package `sedona.util`        | [`util`] (plus the JDK semantics the port must reproduce: [`util::java`], [`util::java_hash_map`], [`util::zip`], ...) |
//! | package `sedona.xml`         | [`xml`]                                                  |
//! | package `sedona.manifest`    | [`manifest`]                                             |
//! | package `sedona.kit`         | [`kit`]                                                  |
//! | package `sedona.platform`    | [`platform`]                                             |
//! | package `sedona.offline`     | [`offline`]                                              |
//! | `sedona.Buf`                 | [`buf`]                                                  |
//! | `sedona.Env`                 | [`env`]                                                  |
//! | `sedona.Constants`           | [`constants`]                                            |
//! | `sedona.Obj`, `sedona.Value`, `Bool`, `Byte`, `Short`, `Int`, `Long`, `Float`, `Double`, `Str` | [`value`]: one enum, [`Value`] (`Obj` has no members and no counterpart) |
//! | `sedona.Facets`              | [`facets`]                                               |
//! | `sedona.Depend`              | [`depend`]                                               |
//! | `sedona.KitPart`             | [`kit_part`]                                             |
//! | `sedona.Schema`, `Kit`, `Type`, `Slot` | [`schema`]: one module, because the four share one block of data |
//! | `sedona.Component`           | [`component`]                                            |
//! | `sedona.Link`                | [`link`]                                                 |
//!
//! The types of the root package are re-exported here, so `sedona::Value`,
//! `sedona::Schema`, `sedona::Type`, `sedona::Depend`, ... read as `sedona.Value`, ... do.
//!
//! # Object graphs
//!
//! The original's `Schema` / `Kit` / `Type` / `Slot` objects point at each other in every
//! direction.  Here a loaded schema is one immutable block behind an `Arc` in which kits,
//! types and slots refer to each other by index, and [`Schema`], [`Kit`], [`Type`] and
//! [`Slot`] are cheap, clonable, `Send + Sync` handles into it (see [`schema`]).  Nothing
//! is mutated after loading, so handles can be shared freely between threads (the sox
//! client) and stored in other structures (components) without lifetimes.
//!
//! Manifests ([`manifest::KitManifest`] and its types and slots) are plain owned trees;
//! the databases hand them out as `Arc<KitManifest>`.
//!
//! # Statics
//!
//! The original keeps its databases in statics rooted at `Env.home`.  Here each database
//! is a value rooted at a Sedona home ([`manifest::ManifestDb`], [`kit::KitDb`],
//! [`platform::PlatformDb`]) with a `global()` / `db()` instance for the process-wide home
//! ([`env::home`]).  Functions that take no database in the original (`Schema.load`,
//! `KitPart.forLocalKit`) use the global one and have a `_from` variant taking a database.
//!
//! # Errors
//!
//! Java exceptions become `Result`s.  The error is [`util::Exception`] (the Java class
//! name plus the message, so both `getMessage()` and `toString()` can be reproduced) or,
//! in XML decoding, [`xml::XException`] (the same plus a location).  Loading a schema
//! fails with [`schema::SchemaError`], which keeps the missing kit parts of the original's
//! `MissingKitManifestException` for callers that fetch them from a device.

pub mod buf;
pub mod component;
pub mod constants;
pub mod depend;
pub mod env;
pub mod facets;
pub mod kit;
pub mod kit_part;
pub mod link;
pub mod manifest;
pub mod offline;
pub mod platform;
pub mod schema;
pub mod util;
pub mod value;
pub mod xml;

pub use buf::Buf;
pub use component::{Component, ComponentBase};
pub use depend::Depend;
pub use env::Env;
pub use facets::Facets;
pub use kit_part::KitPart;
pub use link::Link;
pub use schema::{Kit, Schema, SchemaError, Slot, Type};
pub use value::{Bool, Value};
