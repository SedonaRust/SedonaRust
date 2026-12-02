//! Port of package `sedona.platform`.
//!
//! | Java                                   | Rust                                        |
//! |----------------------------------------|---------------------------------------------|
//! | `sedona.platform.PlatformManifest`     | [`platform_manifest::PlatformManifest`]     |
//! | `sedona.platform.NativeManifest`       | [`native_manifest::NativeManifest`]         |
//! | `sedona.platform.ParFile`              | [`par_file::ParFile`]                       |
//! | `sedona.platform.PlatformDb`           | [`platform_db::PlatformDb`]                 |
//! | `sedona.platform.PlatformDbException`  | an [`Exception`](crate::util::Exception) of class `sedona.platform.PlatformDbException` |

pub mod native_manifest;
pub mod par_file;
pub mod platform_db;
pub mod platform_manifest;

pub use native_manifest::NativeManifest;
pub use par_file::ParFile;
pub use platform_db::{DbVm, PlatformDb};
pub use platform_manifest::PlatformManifest;
