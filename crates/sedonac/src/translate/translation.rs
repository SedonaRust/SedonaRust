//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   15 Mar 07  Brian Frank  Creation
//

//! Port of `sedonac.translate.Translation` ("this code is in a vegetative state").

use crate::ast::KitDefId;
use std::path::PathBuf;

/// Translation stores information about a Sedona to C translation.
#[derive(Debug, Clone, Default)]
pub struct Translation {
    /// "c", maybe "cpp"?
    pub target: Option<String>,
    /// main method qualified name
    pub main: Option<String>,
    /// where to generate output
    pub out_dir: Option<PathBuf>,
    /// list of kit AST trees
    pub kits: Vec<KitDefId>,
}
