//! Port of package `sedona.manifest`.
//!
//! | Java                             | Rust                                  |
//! |----------------------------------|---------------------------------------|
//! | `sedona.manifest.KitManifest`    | [`kit_manifest::KitManifest`]         |
//! | `sedona.manifest.TypeManifest`   | [`type_manifest::TypeManifest`]       |
//! | `sedona.manifest.SlotManifest`   | [`slot_manifest::SlotManifest`]       |
//! | `sedona.manifest.KitChecksum`    | [`kit_checksum::KitChecksum`]         |
//! | `sedona.manifest.ManifestDb`     | [`manifest_db::ManifestDb`]           |
//! | `sedona.manifest.ManifestZipUtil`| [`manifest_zip_util`]                 |
//!
//! A manifest is a plain owned tree: a `KitManifest` owns its `TypeManifest`s, which own
//! their `SlotManifest`s.  The original's parent pointers (`TypeManifest.kit`,
//! `SlotManifest.parent`) are only ever used for the parent's name, so the children carry
//! that name instead (`TypeManifest::kit_name`, `SlotManifest::parent_qname`).
//!
//! Encoding can fail where the original throws (a `Str` value with control characters has
//! no string encoding), so the `encode_xml` functions return a `Result`.  Decoding returns
//! an [`XException`](crate::xml::XException); exceptions of other classes raised while
//! decoding (`NumberFormatException` for a bad checksum, `IllegalArgumentException` for a
//! bad dependency or value) keep their class and message in it.

pub mod kit_checksum;
pub mod kit_manifest;
pub mod manifest_db;
pub mod manifest_zip_util;
pub mod slot_manifest;
pub mod type_manifest;

pub use kit_checksum::KitChecksum;
pub use kit_manifest::KitManifest;
pub use manifest_db::ManifestDb;
pub use slot_manifest::SlotManifest;
pub use type_manifest::TypeManifest;
