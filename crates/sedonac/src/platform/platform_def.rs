//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   03 June 09  Matthew Giannini  Creation
//

//! Port of `sedonac.platform.PlatformDef`.

use sedona::xml::XElem;
use sedona::Depend;

/// The platform definition parsed by `InitStagePlatform`.
#[derive(Debug, Clone, Default)]
pub struct PlatformDef {
    /// platform vendor
    pub vendor: Option<String>,
    /// platform id pattern before resolution
    pub id_pattern: Option<String>,
    /// "big" or "little"
    pub endian: Option<String>,
    /// 64-bit double layout of ARM using byte little endian, word big endian
    pub arm_double: bool,
    /// reference/pointer size of platform
    pub ref_size: i32,
    /// block size to use for scode
    pub block_size: i32,
    /// include debug meta-data
    pub debug: bool,
    /// include tests
    pub test: bool,
    /// generate platformManifest.c
    pub embed_manifest: bool,
    /// kits which supply native implementations
    pub native_kits: Vec<Depend>,
    /// source files for staging native code
    pub native_files: Vec<String>,
    /// `nativeFiles != null`: false until `InitStagePlatform` assigns the list (it returns
    /// early, leaving it null, when a `<nativeSource>` path does not exist)
    pub native_files_set: bool,
    /// list of native method qnames to patch
    pub native_patches: Vec<String>,
    /// resolved manifest include elements
    pub manifest_includes: Vec<XElem>,
}
