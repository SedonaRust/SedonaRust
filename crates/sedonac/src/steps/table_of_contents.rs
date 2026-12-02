//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   23 Mar 07  Brian Frank  Creation
//

//! Port of `sedonac.steps.TableOfContents`.

use crate::compiler::Compiler;
use crate::compiler_exception::{CResult, CompilerError};
use crate::compiler_log::CompilerLog;
use crate::compiler_step::{CompilerStep, StepState};
use crate::location::Location;
use sedona::kit::KitDb;
use sedona::manifest::{KitManifest, ManifestDb};
use sedona::util::{file_util, java, Exception};
use sedona::xml::{XElem, XException, XWriter};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// TableOfContents reads a toc.xml file and generates an index.html
/// with the contents and updates the navigation bars of the .html
/// documentation files in the same directory.
pub struct TableOfContents<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
    www: bool,
    doc: bool,
    md: bool,
    toc_file: PathBuf,
    dir: PathBuf,
    out_dir: PathBuf,
    xml: Option<XElem>,
    sections: Vec<Section>,
    /// the flattened chapters; `Section.chapters` index into it
    chapters: Vec<Chapter>,
    /// href -> index into `chapters` (only looked up)
    chapters_by_href: HashMap<String, usize>,
}

/// `TableOfContents.Section`
struct Section {
    name: String,
    chapters: Vec<usize>,
}

/// `TableOfContents.Chapter`
#[derive(Clone)]
struct Chapter {
    name: String,
    href: String,
    blurb: String,
    prev: Option<usize>,
    next: Option<usize>,
    used: bool,
}

/// How the `try` block of `run` ends abnormally.
enum Thrown {
    /// `XException`: `throw err(e)`
    X(XException),
    /// `CompilerException`: rethrown as is
    C(CompilerError),
    /// any other exception: `throw err("Cannot generate docs", new Location(tocFile), e)`
    Other(Exception),
}

impl From<XException> for Thrown {
    fn from(e: XException) -> Self {
        Thrown::X(e)
    }
}

impl From<CompilerError> for Thrown {
    fn from(e: CompilerError) -> Self {
        match e {
            CompilerError::Compiler(_) => Thrown::C(e),
            CompilerError::Java(e) => Thrown::Other(e),
        }
    }
}

impl From<Exception> for Thrown {
    fn from(e: Exception) -> Self {
        Thrown::Other(e)
    }
}

impl<'a> TableOfContents<'a> {
    pub fn new(c: &'a mut Compiler) -> TableOfContents<'a> {
        TableOfContents {
            c,
            step: StepState::default(),
            www: false,
            doc: false,
            md: false,
            toc_file: PathBuf::new(),
            dir: PathBuf::new(),
            out_dir: PathBuf::new(),
            xml: None,
            sections: Vec::new(),
            chapters: Vec::new(),
            chapters_by_href: HashMap::new(),
        }
    }

    fn run_inner(&mut self) -> Result<(), Thrown> {
        self.www = self.c.www;
        self.xml = self.c.xml.clone();
        self.toc_file = self.c.input.clone().unwrap_or_default();
        self.doc = self.c.doc;
        self.md = self.c.md;
        self.dir = self.toc_file.parent().map(Path::to_path_buf).unwrap_or_default();

        self.out_dir = match &self.c.out_dir {
            Some(d) => d.clone(),
            None => self.dir.clone(),
        };
        if !self.out_dir.exists() {
            let _ = std::fs::create_dir_all(&self.out_dir);
        }

        if self.doc {
            let _ = std::fs::remove_file(self.out_dir.join("api.html"));
        }
        if self.md {
            let _ = std::fs::remove_file(self.out_dir.join("api.md"));
        }

        self.c.log.info(&format!("  TableOfContents [{} -> {}]", self.dir.display(), self.out_dir.display()));

        if self.doc {
            self.parse_xml()?;
            self.flatten_chapters();
            self.process_html()?;
            self.write_doc_index()?;
        }
        self.write_api_index()?;
        if self.www {
            self.copy_resources()?;
        }

        self.c.quit_if_errors()?;
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // Parse XML
    ////////////////////////////////////////////////////////////////

    fn parse_xml(&mut self) -> Result<(), XException> {
        let xml = self.xml.clone().unwrap_or_else(|| crate::namespace::throw("java.lang.NullPointerException", "compiler.xml"));
        let mut sections = Vec::new();
        for xsection in xml.elems_named("section") {
            let mut s = Section { name: String::new(), chapters: Vec::new() };
            s.name = xsection.get("name")?.to_string();
            for xchapter in xsection.elems_named("chapter") {
                let c = Chapter {
                    name: xchapter.get("name")?.to_string(),
                    href: xchapter.get("href")?.to_string(),
                    blurb: xchapter.get("blurb")?.to_string(),
                    prev: None,
                    next: None,
                    used: false,
                };
                s.chapters.push(self.chapters.len());
                self.chapters.push(c);
            }
            sections.push(s);
        }
        self.sections = sections;
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // Flatten Chapters
    ////////////////////////////////////////////////////////////////

    fn flatten_chapters(&mut self) {
        // the chapters were allocated in section order, so `chapters` is the flattened list
        let n = self.chapters.len();
        self.chapters_by_href = HashMap::new();
        for i in 0..n {
            if i > 0 {
                self.chapters[i].prev = Some(i - 1);
            }
            if i + 1 < n {
                self.chapters[i].next = Some(i + 1);
            }
            self.chapters_by_href.insert(self.chapters[i].href.clone(), i);
        }
    }

    ////////////////////////////////////////////////////////////////
    // Process HTML
    ////////////////////////////////////////////////////////////////

    fn process_html(&mut self) -> Result<(), Thrown> {
        // listFiles() returns null: NPE on files.length (`files` is local 1), caught by run()
        let files = super::init_stage_platform::list_files(&self.dir)
            .map_err(|_| Exception::new("java.lang.NullPointerException", "Cannot read the array length because \"<local1>\" is null"))?;
        for f in files {
            let name = file_name(&f);
            if !name.ends_with(".html") {
                continue;
            }
            if name == "index.html" {
                continue;
            }
            if let Err(e) = self.process_html_file(&f) {
                // e.printStackTrace()
                eprintln!("{}", e.to_java_string());
                let e = self.c.err_loc_cause("Cannot process file", Some(Location::from_file(Some(&f))), &e.to_java_string());
                return Err(Thrown::C(e.into()));
            }
        }
        Ok(())
    }

    fn process_html_file(&mut self, f: &Path) -> Result<(), Exception> {
        self.c.log.debug(&format!("    {}", f.display()));

        // map file to chapter
        let name = file_name(f);
        let chapter = match self.chapters_by_href.get(&name) {
            Some(c) => *c,
            None => {
                if name != "api.html" {
                    self.c.err_loc("Chapter not mapped in toc.xml", Some(Location::from_file(Some(f))));
                }
                return Ok(());
            }
        };
        self.chapters[chapter].used = true;

        // read file into memory
        let lines = file_util::read_lines(f)?;

        // rewrite the HTML file but replace the header
        // and footer
        let mut out = XWriter::to_file(&self.out_dir.join(&name)).map_err(Exception::from)?;
        let mut skip = false;
        let mut did_header = false;
        let mut did_footer = false;
        for line in &lines {
            if line.contains("TOC-HEADER-START") {
                self.write_header(&mut out, chapter);
                skip = true;
            } else if line.contains("TOC-HEADER-END") {
                skip = false;
                did_header = true;
            } else if line.contains("TOC-FOOTER-START") {
                self.write_footer(&mut out, chapter);
                skip = true;
            } else if line.contains("TOC-FOOTER-END") {
                skip = false;
                did_footer = true;
            } else if !skip {
                out.w(line.as_str());
                out.w("\n");
            }
        }

        if !did_header || !did_footer {
            self.c.err_loc("Missing header/footer comments", Some(Location::from_file(Some(f))));
        }
        out.close().map_err(Exception::from)?;
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // Doc Index
    ////////////////////////////////////////////////////////////////

    fn write_doc_index(&mut self) -> Result<(), Thrown> {
        let f = self.out_dir.join("index.html");
        let r = XWriter::to_file(&f).and_then(|mut out| {
            self.write_doc_index_to(&mut out);
            out.close()
        });
        if r.is_err() {
            let e = self.c.err_loc("Cannot write doc index", Some(Location::from_file(Some(&f))));
            return Err(Thrown::C(e.into()));
        }
        Ok(())
    }

    fn write_doc_index_to(&self, out: &mut XWriter<'_>) {
        out.w("<!DOCTYPE html PUBLIC \"-//W3C//DTD XHTML 1.0 Strict//EN\"\n");
        out.w("  \"http://www.w3.org/TR/xhtml1/DTD/xhtml1-strict.dtd\">\n");
        out.w("\n");
        out.w("<html xmlns=\"http://www.w3.org/1999/xhtml\">\n");
        out.w("<!-- Auto-generated by sedonac -->\n");
        out.w("<head>\n");
        out.w("  <title>Documentation</title>\n");
        out.w("  <meta http-equiv='Content-type' content='text/html;charset=UTF-8' />\n");
        out.w("  <link rel='stylesheet' type='text/css' href='style.css'/>\n");
        out.w("</head>\n");
        out.w("<body>\n");

        self.header(out, true);
        //nav(out, null, null);

        out.w("  <h1>API</h1>\n");
        out.w("  <ul>\n");
        out.w("    <li><b><a href='./api/api.html'>API Index</a></b>: API for each kit</li>\n");
        out.w("  </ul>\n");

        for section in &self.sections {
            out.w("\n");
            out.w(format!("  <h1>{}</h1>\n", section.name));
            out.w("  <ul>\n");
            for c in &section.chapters {
                let chapter = &self.chapters[*c];
                out.w(format!("  <li><b><a href='{}'>{}</a></b>: {}</li>\n", chapter.href, chapter.name, chapter.blurb)); // should check XML escape
            }
            out.w("  </ul>\n");
        }

        //nav(out, null, null);
        write_copyright(out);
        out.w("</body>\n");
        out.w("</html>\n");
    }

    ////////////////////////////////////////////////////////////////
    // API Index
    ////////////////////////////////////////////////////////////////

    fn write_api_index(&mut self) -> Result<(), Thrown> {
        let f = self.out_dir.join("api.html");
        let mdf = self.out_dir.join("api.md");
        let r: Result<(), Thrown> = (|| {
            let mut out = XWriter::to_file(&f)?;
            if self.doc {
                self.write_api_index_to(&mut out)?;
            }
            let _ = out.close();
            let mut md_out = XWriter::to_file(&mdf)?;
            if self.md {
                self.write_api_index_md(&mut md_out)?;
            }
            let _ = md_out.close();
            Ok(())
        })();
        match r {
            Ok(()) => Ok(()),
            // (a CompilerException thrown inside is caught too)
            Err(_) => {
                let e = self.c.err_loc("Cannot write api index", Some(Location::from_file(Some(&f))));
                Err(Thrown::C(e.into()))
            }
        }
    }

    fn write_api_index_to(&self, out: &mut XWriter<'_>) -> Result<(), Thrown> {
        out.w("<!DOCTYPE html PUBLIC \"-//W3C//DTD XHTML 1.0 Strict//EN\"\n");
        out.w("  \"http://www.w3.org/TR/xhtml1/DTD/xhtml1-strict.dtd\">\n");
        out.w("\n");
        out.w("<html xmlns=\"http://www.w3.org/1999/xhtml\">\n");
        out.w("<!-- Auto-generated by sedonac -->\n");
        out.w("<head>\n");
        out.w("  <title>API Index</title>\n");
        out.w("  <meta http-equiv='Content-type' content='text/html;charset=UTF-8' />\n");
        out.w("  <link rel='stylesheet' type='text/css' href='../style.css'/>\n");
        out.w("</head>\n");
        out.w("<body>\n");

        self.header(out, false);
        self.nav(out, None, None);

        out.w("<h1>Kits</h1>\n");
        out.w("<ul>\n");
        let kits = KitDb::global().kits()?;
        for kit in &kits {
            match load_for_local_kit(kit) {
                Ok(km) => {
                    if km.doc {
                        out.w(format!("  <li><b><a href='{}/index.html'>{}</a></b></li>\n", km.name, km.name));
                    }
                }
                Err(e) => out_println!("ERROR: {}", e.to_java_string()),
            }
        }
        out.w("</ul>\n");

        self.nav(out, None, None);
        write_copyright(out);
        out.w("</body>\n");
        out.w("</html>\n");
        Ok(())
    }

    fn write_api_index_md(&self, out: &mut XWriter<'_>) -> Result<(), Thrown> {
        out.w("[![Sedona](../logo.png)](/)\n");
        out.w("# API\n");
        out.w("[//]: # (---Auto-generated by sedonac---)\n");
        out.w("[Doc Home](/) > ");
        out.w("[API Index](/api/api)\n\n");
        out.w("---\n");
        out.w("| Kits | Description |\n");
        out.w("|------|-------------|\n");

        let kits = KitDb::global().kits()?;
        let mut kms: Vec<Option<Arc<KitManifest>>> = Vec::with_capacity(kits.len());
        // Get the kits
        for kit in &kits {
            match sedona::manifest::ManifestDb::global().load_for_local_kit(kit) {
                Ok(km) => kms.push(km),
                Err(e) => {
                    out_println!("ERROR: {}", e.to_java_string());
                    kms.push(None);
                }
            }
        }
        // Sort by alphabetical order (a null manifest makes the comparator throw a
        // NullPointerException out of the step)
        if kms.len() > 1 && kms.iter().any(|k| k.is_none()) {
            return Err(Thrown::Other(Exception::bare("java.lang.NullPointerException")));
        }
        let mut kms: Vec<Arc<KitManifest>> = kms.into_iter().flatten().collect();
        kms.sort_by(|a, b| java::compare_to(&a.name, &b.name));
        // Write the index
        for km in &kms {
            if km.doc {
                out.w(format!("| [{}](/api/{}) | ", km.name, km.name));
                out.w(km.description.as_deref().unwrap_or("null")).w(" |\n");
            }
        }

        out.w("\n---\n");
        out.w("[Doc Home](/) > ");
        out.w("[API Index](/api/api)\n");
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // Copy Resources
    ////////////////////////////////////////////////////////////////

    fn copy_resources(&mut self) -> Result<(), Thrown> {
        self.copy_resources_ext(".css")?;
        self.copy_resources_ext(".png")
    }

    fn copy_resources_ext(&mut self, ext: &str) -> Result<(), Thrown> {
        // listFiles() returns null: NPE on files.length (`files` is local 2), caught by run()
        let files = super::init_stage_platform::list_files(&self.dir)
            .map_err(|_| Exception::new("java.lang.NullPointerException", "Cannot read the array length because \"<local2>\" is null"))?;
        for f in files {
            let name = file_name(&f);
            if name.ends_with(ext) && copy(&f, &self.out_dir.join(&name), &self.c.log).is_err() {
                let e = self.c.err_loc("Cannot copy file", Some(Location::from_file(Some(&f))));
                return Err(Thrown::C(e.into()));
            }
        }
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // HTML
    ////////////////////////////////////////////////////////////////

    fn write_header(&self, out: &mut XWriter<'_>, chapter: usize) {
        let c = &self.chapters[chapter];
        out.w("<!-- TOC-HEADER-START -->\n");
        out.w("<!-- Auto-generated by sedonac -->\n");
        out.w("<head>\n");
        out.w(format!("  <title>{}</title>\n", c.name));
        out.w("  <meta http-equiv='Content-type' content='text/html;charset=UTF-8' />\n");
        out.w("  <link rel='stylesheet' type='text/css' href='style.css'/>\n");
        out.w("</head>\n");
        out.w("<body>\n");

        self.header(out, false);
        self.nav_chapter(out, chapter);

        out.w(format!("<h1 class='title'>{}</h1>\n", c.name));
        out.w("<div class='content'>\n");
        out.w("<!-- TOC-HEADER-END -->\n");
    }

    fn write_footer(&self, out: &mut XWriter<'_>, chapter: usize) {
        out.w("<!-- TOC-FOOTER-START -->\n");
        out.w("<!-- Auto-generated by sedonac -->\n");
        out.w("</div>\n");
        self.nav_chapter(out, chapter);
        write_copyright(out);
        out.w("</body>\n");
        out.w("<!-- TOC-FOOTER-END -->\n");
    }

    ////////////////////////////////////////////////////////////////
    // Header
    ////////////////////////////////////////////////////////////////

    fn header(&self, out: &mut XWriter<'_>, is_index: bool) {
        let home = if self.www { "../index.html" } else { "index.html" };

        out.w("<p>\n");
        out.w("  <a href='").w(home).w("'>\n");
        if is_index {
            out.w("    <img src='logo.png' alt='Sedona'/>\n");
        } else {
            out.w("    <img src='../logo.png' alt='Sedona'/>\n");
        }
        out.w("  </a>\n");
        out.w("</p>\n");

        if self.www {
            out.w("<ul class='tabs'>\n");
            out.w("  <li><a href='").w(home).w("'>Home</a></li>\n");
            out.w("  <li><a class='active' href='index.html'>Documentation</a></li>\n");
            out.w("  <li><a href='../community.html'>Community</a></li>\n");
            out.w("  <li><a href='/download/'>Downloads</a></li>\n");
            out.w("  <li><a href='../forum.html'>Forum</a></li>\n");
            out.w("</ul>\n");
        }
    }

    ////////////////////////////////////////////////////////////////
    // Navigation
    ////////////////////////////////////////////////////////////////

    fn nav_chapter(&self, out: &mut XWriter<'_>, chapter: usize) {
        let c = &self.chapters[chapter];
        let prev = c.prev.map(|p| self.chapters[p].href.clone());
        let next = c.next.map(|n| self.chapters[n].href.clone());
        self.nav(out, prev.as_deref(), next.as_deref());
    }

    fn nav(&self, out: &mut XWriter<'_>, prev: Option<&str>, next: Option<&str>) {
        out.w("<div class='nav'>\n");
        if self.www {
            out.w("  <a href='index.html'>Index</a>\n");
        } else {
            out.w("  <a href='../index.html'>Index</a>\n");
        }
        if let Some(prev) = prev {
            out.w(format!(" | <a href='{}'>Prev</a>\n", prev));
        }
        if let Some(next) = next {
            out.w(format!(" | <a href='{}'>Next</a>\n", next));
        }
        out.w("</div>\n");
    }
}

/// `ManifestDb.loadForLocalKit(name)` followed by a field access: a missing manifest is the
/// `NullPointerException` the original catches and prints.
fn load_for_local_kit(name: &str) -> Result<Arc<KitManifest>, Exception> {
    match ManifestDb::global().load_for_local_kit(name)? {
        Some(km) => Ok(km),
        None => Err(Exception::bare("java.lang.NullPointerException")),
    }
}

/// `WriteDoc.writeCopyright(out)`
pub(crate) fn write_copyright(out: &mut XWriter<'_>) {
    out.w("<div class='copyright'><script type='text/javascript'>document.write(\"Copyright &#169; \" + new Date().getFullYear() + \" Tridium, Inc.\")</script></div>\n");
}

fn file_name(f: &Path) -> String {
    f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// `FileUtil.copy(oldFile, newFile, compiler.log)`
fn copy(old_file: &Path, new_file: &Path, log: &CompilerLog) -> Result<(), Exception> {
    log.debug(&format!("    Copy [{} -> {}]", old_file.display(), new_file.display()));
    if new_file.exists() {
        return Err(Exception::io(format!("Cannot copy to existing file: {}", new_file.display())));
    }
    if old_file.is_dir() {
        if !new_file.exists() && std::fs::create_dir_all(new_file).is_err() {
            return Err(Exception::io(format!("Cannot make dir: {}", new_file.display())));
        }
        for kid in super::init_stage_platform::list_files(old_file)? {
            copy(&kid, &new_file.join(file_name(&kid)), log)?;
        }
        Ok(())
    } else {
        file_util::copy_file(old_file, new_file)
    }
}

impl CompilerStep for TableOfContents<'_> {
    fn run(&mut self) -> CResult<()> {
        match self.run_inner() {
            Ok(()) => Ok(()),
            Err(Thrown::X(e)) => Err(self.c.err_x(&e)),
            Err(Thrown::C(e)) => Err(e),
            Err(Thrown::Other(e)) => {
                let loc = Location::from_file(Some(&self.toc_file));
                Err(self.c.err_loc_cause("Cannot generate docs", Some(loc), &e.to_java_string()).into())
            }
        }
    }
}
