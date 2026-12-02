//
// Copyright (c) 2008 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   29 May 08  Brian Frank  Creation
//

//! Port of `sedonac.steps.CheckHtmlLinks`.

use crate::compiler::Compiler;
use crate::compiler_exception::{CResult, CompilerError};
use crate::compiler_step::{CompilerStep, StepState};
use crate::location::Location;
use sedona::xml::{XElem, XParser};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// CheckHtmlLinks reads in all the HTML files of the target
/// directory and verifies that hrefs all point to something.
pub struct CheckHtmlLinks<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
    dir: PathBuf,
    /// file name -> index into `htmls` (only looked up)
    by_name: HashMap<String, usize>,
    htmls: Vec<Html>,
}

/// `CheckHtmlLinks.Html`
struct Html {
    file: PathBuf,
    xml: XElem,
    /// String -> line of the XElem (only looked up)
    ids: HashMap<String, i32>,
}

impl<'a> CheckHtmlLinks<'a> {
    pub fn new(c: &'a mut Compiler) -> CheckHtmlLinks<'a> {
        CheckHtmlLinks { c, step: StepState::default(), dir: PathBuf::new(), by_name: HashMap::new(), htmls: Vec::new() }
    }

    ////////////////////////////////////////////////////////////////
    // Parse XML
    ////////////////////////////////////////////////////////////////

    fn parse_files(&mut self) -> CResult<()> {
        let files = super::init_stage_platform::list_files(&self.dir).map_err(|_| CompilerError::Java(sedona::util::Exception::bare("java.lang.NullPointerException")))?;
        for f in files {
            let fname = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let name = fname.to_lowercase();
            if !name.ends_with(".html") {
                continue;
            }
            if name == "api.html" {
                continue;
            }

            self.c.log.debug(&format!("    Parse [{}]", f.display()));

            let Some(xml) = self.parse_file(&f)? else { continue };

            self.by_name.insert(fname, self.htmls.len());
            self.htmls.push(Html { file: f, xml, ids: HashMap::new() });
        }
        Ok(())
    }

    fn parse_file(&mut self, f: &Path) -> CResult<Option<XElem>> {
        match XParser::from_file(f).and_then(|mut p| p.parse()) {
            Ok(x) => Ok(Some(x)),
            Err(e) if e.class == "sedona.xml.XException" => {
                // err(e) (an XException without location throws NullPointerException)
                if let CompilerError::Java(npe) = self.c.err_x(&e) {
                    return Err(CompilerError::Java(npe));
                }
                Ok(None)
            }
            Err(e) => {
                self.c.err_loc_cause("Cannot parse HTML", Some(Location::from_file(Some(f))), &e.to_java_string());
                Ok(None)
            }
        }
    }

    ////////////////////////////////////////////////////////////////
    // Map Ids
    ////////////////////////////////////////////////////////////////

    fn map_ids(&mut self) {
        for i in 0..self.htmls.len() {
            let xml = self.htmls[i].xml.clone();
            self.map_ids_elem(i, &xml);
        }
    }

    fn map_ids_elem(&mut self, html: usize, elem: &XElem) {
        // check for id attribute
        if let Some(id) = elem.get_opt("id") {
            let dup = self.htmls[html].ids.insert(id.to_string(), elem.line());
            if let Some(dup_line) = dup {
                self.c.err_loc(&format!("Duplicate id '{}' (line {})", id, dup_line), Some(Location::from_xelem(elem)));
            }
        }

        // recurse
        for kid in elem.elems() {
            self.map_ids_elem(html, kid);
        }
    }

    ////////////////////////////////////////////////////////////////
    // Check Links
    ////////////////////////////////////////////////////////////////

    fn check_links(&mut self) {
        for i in 0..self.htmls.len() {
            let xml = self.htmls[i].xml.clone();
            self.check_links_elem(i, &xml);
        }
    }

    fn check_links_elem(&mut self, html: usize, elem: &XElem) {
        if let Some(href) = elem.get_opt("href") {
            self.check_link(html, elem, href);
        }

        // recurse
        for kid in elem.elems() {
            self.check_links_elem(html, kid);
        }
    }

    fn check_link(&mut self, html: usize, elem: &XElem, href: &str) {
        let mut filename = href.to_string();
        let mut frag: Option<String> = None;

        if href.starts_with("http:") {
            return;
        }

        if let Some(pound) = href.find('#') {
            filename = href[..pound].to_string();
            frag = Some(href[pound + 1..].to_string());
        }

        if filename.is_empty() {
            filename = self.htmls[html].file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        }

        let target_html = self.by_name.get(&filename).copied();
        if target_html.is_none() {
            let f = sedona::util::file_util::child(&self.dir, &filename);
            if !f.exists() {
                // Check if target exists when resolved against output directory
                let f = match &self.c.out_dir {
                    Some(d) => sedona::util::file_util::child(d, &filename),
                    None => PathBuf::from(&filename),
                };
                if !f.exists() {
                    if filename.starts_with("../") {
                        self.c.warn_loc(&format!("Cannot resolve relateive href target '{}'", href), Some(&Location::from_xelem(elem)));
                    } else {
                        self.c.err_loc(&format!("Unknown href target '{}'", href), Some(Location::from_xelem(elem)));
                    }
                }
                return;
            }

            match std::fs::canonicalize(&f) {
                Ok(canon) => {
                    let canon_name = canon.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    if !filename.ends_with(&canon_name) {
                        self.c.err_loc(&format!("Invalid case for href target '{}'", href), Some(Location::from_xelem(elem)));
                        return;
                    }
                }
                Err(e) => {
                    self.c.err_loc(&format!("Internal error '{}'", href), Some(Location::from_xelem(elem)));
                    // e.printStackTrace()
                    eprintln!("{}", sedona::util::Exception::from(e).to_java_string());
                }
            }
        }

        if let (Some(frag), Some(target)) = (frag, target_html) {
            if !self.htmls[target].ids.contains_key(&frag) {
                self.c.err_loc(&format!("Unknown href target '{}'", href), Some(Location::from_xelem(elem)));
            }
        }
    }
}

impl CompilerStep for CheckHtmlLinks<'_> {
    fn run(&mut self) -> CResult<()> {
        self.dir = self.c.input.as_ref().and_then(|i| i.parent()).map(Path::to_path_buf).unwrap_or_default();
        self.c.log.info(&format!("  CheckHtmlLinks [{}]", self.dir.display()));

        let r = self.parse_files().and_then(|_| {
            self.map_ids();
            self.check_links();
            self.c.quit_if_errors()
        });
        match r {
            Ok(()) => Ok(()),
            Err(CompilerError::Compiler(e)) => Err(CompilerError::Compiler(e)),
            Err(CompilerError::Java(e)) => {
                let loc = Location::from_file(Some(&self.dir));
                Err(self.c.err_loc_cause("Cannot check html links", Some(loc), &e.to_java_string()).into())
            }
        }
    }
}
