//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   15 Feb 07  Brian Frank  Creation
//

//! Port of `sedonac.scode.SCodeImage`.

/// SCodeImage models a Sedona bytecode image in memory.
#[derive(Debug, Clone, Default)]
pub struct SCodeImage {
    /// 'B' or 'L'
    pub endian: i32,
    /// block size in bytes
    pub block_size: i32,
    /// address pointer width in bytes
    pub ref_size: i32,
    /// 64-bit double layout of ARM using byte little endian, word big endian
    pub arm_double: bool,
    /// main method qname
    pub main: Option<String>,
    /// resume method qname
    pub resume: Option<String>,
    /// include debug meta-data
    pub debug: bool,
    /// include tests
    pub test: bool,
    /// image file
    pub code: Option<Vec<u8>>,
}
