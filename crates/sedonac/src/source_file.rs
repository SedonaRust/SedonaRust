//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   15 Feb 07  Brian Frank  Creation
//

//! Port of `sedonac.SourceFile`.

use std::fmt;
use std::path::PathBuf;

/// SourceFile models one input source file.
#[derive(Debug, Clone)]
pub struct SourceFile {
    pub file: PathBuf,
    pub test_only: bool,
}

impl fmt::Display for SourceFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.file.display())
    }
}
