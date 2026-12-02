//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   7 Jun 07 (its my b-day!)  Brian Frank  Creation
//

//! Port of `sedonac.steps.WriteDoc`.

use crate::ast::{KitDefId, SlotDefId, SlotDefKind, TypeDefId};
use crate::compiler::Compiler;
use crate::compiler_exception::CResult;
use crate::compiler_step::{CompilerStep, StepState};
use crate::location::Location;
use crate::namespace::slot::INSTANCE_INIT;
use crate::namespace::{throw, type_util, Namespace, SlotRef, TypeRef};
use crate::steps::init_stage_platform::{delete, mkdir};
use crate::util::{DocNode, DocParser};
use sedona::util::java;
use sedona::xml::XWriter;
use std::cmp::Ordering;
use std::path::PathBuf;

/// WriteDoc generates the HTML Sedona docs for the APIs
/// if the Compiler.doc flag is set to true.
pub struct WriteDoc<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
    kit: Option<KitDefId>,
    dir: PathBuf,
    types: Vec<TypeDefId>,
    www: bool,
}

impl<'a> WriteDoc<'a> {
    pub fn new(c: &'a mut Compiler) -> WriteDoc<'a> {
        WriteDoc { c, step: StepState::default(), kit: None, dir: PathBuf::new(), types: Vec::new(), www: false }
    }
}

impl CompilerStep for WriteDoc<'_> {
    fn run(&mut self) -> CResult<()> {
        if !self.c.doc {
            return Ok(());
        }

        let out_dir = match &self.c.out_dir {
            None => sedona::env::home().join("api"),
            Some(d) => d.join("api"),
        };

        self.www = self.c.www;
        let kit = self.c.ast.unwrap_or_else(|| throw("java.lang.NullPointerException", "compiler.ast"));
        self.kit = Some(kit);
        self.dir = out_dir.join(&self.c.ns.ast.kit(kit).name);

        if !self.c.ns.ast.kit(kit).doc {
            return Ok(());
        }

        self.c.log.info(&format!("  WriteDoc [{}]", self.dir.display()));

        self.mkdir()?;
        self.filter_types()?;
        self.index()?;
        self.generate()
    }
}

impl WriteDoc<'_> {
    fn kit(&self) -> KitDefId {
        self.kit.unwrap_or_else(|| throw("java.lang.NullPointerException", "kit"))
    }

    fn kit_name(&self) -> &str {
        &self.c.ns.ast.kit(self.kit()).name
    }

    ////////////////////////////////////////////////////////////////
    // Makedir
    ////////////////////////////////////////////////////////////////

    fn mkdir(&mut self) -> CResult<()> {
        // start with fresh dir
        let r = delete(&self.dir, &self.c.log).and_then(|_| mkdir(&self.dir, &self.c.log));
        if let Err(e) = r {
            let loc = Location::from_file(Some(&self.dir));
            return Err(self.c.err_loc_cause("Cannot make dir", Some(loc), &e.to_java_string()).into());
        }
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // Filter Types
    ////////////////////////////////////////////////////////////////

    fn filter_types(&mut self) -> CResult<()> {
        // filter types to doc - we only doc public non-test types
        let mut acc = Vec::new();
        for t in self.c.ns.ast.kit(self.kit()).types.clone() {
            if is_doc_type(&self.c.ns, t)? {
                acc.push(t);
            }
        }
        let ns = &self.c.ns;
        acc.sort_by(|a, b| type_compare(ns, *a, *b));
        self.types = acc;
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // Header/Footer
    ////////////////////////////////////////////////////////////////

    fn header(&self, out: &mut String, title: &str) {
        let home = "../../index.html";

        out.push_str("<!DOCTYPE html PUBLIC \"-//W3C//DTD XHTML 1.0 Strict//EN\"\n");
        out.push_str(" \"http://www.w3.org/TR/xhtml1/DTD/xhtml1-strict.dtd\">\n");
        out.push_str("<html xmlns=\"http://www.w3.org/1999/xhtml\">\n");
        out.push_str("<head>\n");
        out.push_str("  <title>");
        out.push_str(title);
        out.push_str("</title>\n");
        out.push_str("  <meta http-equiv='Content-type' content='text/html;charset=UTF-8' />\n");
        out.push_str("  <link rel='stylesheet' type='text/css' href='../../style.css'/>\n");
        out.push_str("</head>\n");
        out.push_str("<body>\n");

        out.push_str("<p>\n");
        out.push_str("  <a href='");
        out.push_str(home);
        out.push_str("'>\n");
        out.push_str("    <img src='../../logo.png' alt='Sedona'/>\n");
        out.push_str("  </a>\n");
        out.push_str("</p>\n");

        if self.www {
            out.push_str("<ul class='tabs'>\n");
            out.push_str("  <li><a href='");
            out.push_str(home);
            out.push_str("'>Home</a></li>\n");
            out.push_str("  <li><a class='active' href='../index.html'>Documentation</a></li>\n");
            out.push_str("  <li><a href='../../community.html'>Community</a></li>\n");
            out.push_str("  <li><a href='/download/'>Downloads</a></li>\n");
            out.push_str("  <li><a href='../../forum.html'>Forum</a></li>\n");
            out.push_str("</ul>\n");
        }

        self.nav(out);
    }

    fn footer(&self, out: &mut String) {
        self.nav(out);
        write_copyright(out);
        out.push_str("</body>\n");
        out.push_str("</html>\n");
    }

    fn nav(&self, out: &mut String) {
        if self.www {
            self.www_nav(out)
        } else {
            self.norm_nav(out)
        }
    }

    fn norm_nav(&self, out: &mut String) {
        out.push_str("<div class='nav'>\n");
        out.push_str("  <a href='../../index.html'>Index</a> |\n");
        out.push_str("  <a href='../api.html'>Kits</a> |\n");
        out.push_str("  <a href='index.html'>");
        out.push_str(self.kit_name());
        out.push_str("</a>\n");
        out.push_str("</div>\n");
    }

    fn www_nav(&self, out: &mut String) {
        out.push_str("<div class='nav'>\n");
        out.push_str("  <a href='../index.html'>Index</a> |\n");
        out.push_str("  <a href='../api.html'>Kits</a> |\n");
        out.push_str("  <a href='index.html'>");
        out.push_str(self.kit_name());
        out.push_str("</a>\n");
        out.push_str("</div>\n");
    }

    ////////////////////////////////////////////////////////////////
    // Index
    ////////////////////////////////////////////////////////////////

    fn index(&mut self) -> CResult<()> {
        let f = self.dir.join("index.html");
        let mut out = String::new();
        self.index_to(&mut out);
        self.write_file(f, out)
    }

    fn write_file(&mut self, f: PathBuf, out: String) -> CResult<()> {
        if let Err(e) = std::fs::write(&f, out.as_bytes()) {
            let cause = sedona::util::file_not_found(&f, &e).to_java_string();
            let loc = Location::from_file(Some(&f));
            return Err(self.c.err_loc_cause("Cannot write file", Some(loc), &cause).into());
        }
        Ok(())
    }

    fn index_to(&self, out: &mut String) {
        let ns = &self.c.ns;
        let kit = ns.ast.kit(self.kit());
        self.header(out, &kit.name);
        out.push_str("<h1 class='title'>");
        out.push_str(&kit.name);
        out.push_str("</h1>\n");
        out.push_str("<ul>\n");
        out.push_str("<p>\n");
        out.push_str(&kit.description);
        out.push_str("</p>\n");

        for t in &self.types {
            let name = &ns.ast.type_def(*t).name;
            out.push_str("  <li><a href='");
            out.push_str(name);
            out.push_str(".html'>");
            out.push_str(name);
            out.push_str("</a></li>\n");
        }
        out.push_str("</ul>\n");
        self.footer(out);
    }

    ////////////////////////////////////////////////////////////////
    // Generate
    ////////////////////////////////////////////////////////////////

    fn generate(&mut self) -> CResult<()> {
        for t in self.types.clone() {
            let f = self.dir.join(format!("{}.html", self.c.ns.ast.type_def(t).name));
            let mut out = String::new();
            self.generate_type(t, &mut out);
            self.write_file(f, out)?;
        }
        Ok(())
    }

    /// Generate the documentation for this TypeDef.
    fn generate_type(&self, t: TypeDefId, out: &mut String) {
        let ns = &self.c.ns;
        let td = ns.ast.type_def(t);
        self.header(out, &td.qname);

        // type details
        out.push_str("<h1 class='title'>");
        out.push_str(&td.qname);
        out.push_str("</h1>\n");

        // inheritance
        out.push_str("<hr/>\n");
        out.push_str("<pre class='inheritance'>");
        let mut list = Vec::new();
        let mut base = td.base;
        while let Some(b) = base {
            list.insert(0, b);
            base = ns.t(b).base();
        }
        let mut spaces = 0;
        for b in &list {
            if spaces > 0 {
                out.push_str(&" ".repeat(spaces));
            }
            type_link(ns, *b, out, false);
            out.push('\n');
            spaces += 2;
        }
        if spaces > 0 {
            out.push_str(&" ".repeat(spaces));
        }
        out.push_str(&td.qname);
        out.push('\n');
        out.push_str("</pre>\n");

        out.push_str("<br>\n");

        // Print modifiers
        out.push_str("<code style='color:darkgreen;font-weight:bold;font-size:120%'>");
        type_modifiers(ns, t, out, "em");
        out.push_str(&format!(" class <b style='font-weight:bolder'>{}</b>  ", td.name));
        out.push_str("</code>");

        // Print facets
        let facets = td.node.facets();
        if !facets.is_empty() {
            out.push_str("<code style='color:darkblue;font-weight:bold'>\n");
            out.push_str(&XWriter::safe_string(&facets.to_string(), true));
            out.push_str("</code>\n");
        }
        out.push_str("<br>\n");

        out.push_str("<hr/>\n");

        // type doc
        if let Some(doc) = &td.doc {
            write_doc(doc, out);
        }

        // slot details
        out.push_str("<hr/>\n");
        let mut slots = ns.ast.slot_defs(t);
        slots.sort_by(|a, b| slot_compare(ns, *a, *b));
        let mut dl = false;
        for slot in slots {
            if !is_doc_slot(ns, slot) {
                continue;
            }
            if !dl {
                out.push_str("<dl>\n");
                dl = true;
            }

            // Print name of method - except if cstr, print type name instead of _iInit
            let s = ns.ast.slot(slot);
            let mut sname = s.name.clone();
            if is_instance_init(ns, slot) {
                sname = ns.ast.type_def(s.parent).name.clone();
            }
            out.push_str("<dt>");
            out.push_str(&sname);
            out.push_str("</dt>\n");

            out.push_str("<dd>");

            out.push_str("<p class='sig'><code>");
            self.slot_def(slot, out);
            out.push_str("</code></p>\n");

            if let Some(doc) = &s.doc {
                write_doc(doc, out);
            }

            out.push_str("</dd>\n");
        }
        if dl {
            out.push_str("</dl>\n");
        }

        self.footer(out);
    }

    /// Generate the documentation for this SlotDef.
    fn slot_def(&self, slot: SlotDefId, out: &mut String) {
        let ns = &self.c.ns;
        let s = ns.ast.slot(slot);
        match &s.kind {
            SlotDefKind::Field(f) => {
                slot_modifiers(ns, slot, out, "em");
                out.push_str("<b>");
                type_link(ns, f.ty, out, true);
                out.push(' ');
                out.push_str(&s.name);
                out.push_str("</b>");
            }
            SlotDefKind::Method(m) => {
                slot_modifiers(ns, slot, out, "em");
                out.push_str("<b>");
                type_link(ns, m.ret, out, true);

                // Print name of method - if cstr, print type name instead of _iInit
                let mut mname = s.name.clone();
                if is_instance_init(ns, slot) {
                    mname = ns.ast.type_def(s.parent).name.clone();
                }
                out.push(' ');
                out.push_str(&mname);
                out.push('(');

                for (i, p) in m.params.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    let p = ns.ast.param(*p);
                    type_link(ns, p.ty, out, true);
                    out.push(' ');
                    out.push_str(&p.name);
                }
                out.push(')');
                out.push_str("</b>");
            }
        }

        // If any facets, print them last
        let facets = s.node.facets();
        if !facets.is_empty() {
            out.push_str(&XWriter::safe_string(&format!(" {}", facets), true));
        }

        out.push_str("\n\n");
    }
}

/// `writeCopyright(out)`
pub fn write_copyright(out: &mut String) {
    out.push_str("<div class='copyright'><script type='text/javascript'>document.write(\"Copyright &#169; \" + new Date().getFullYear() + \" Tridium, Inc.\")</script></div>\n");
}

/// Print all modifiers associated with this type
fn type_modifiers(ns: &Namespace, t: TypeDefId, out: &mut String, htag: &str) {
    let v = ns.t(TypeRef::Def(t));
    if !htag.is_empty() {
        out.push_str(&format!("<{}>", htag));
    }
    if v.is_public() {
        out.push_str("public ");
    }
    if v.is_internal() {
        out.push_str("internal ");
    }
    if v.is_abstract() {
        out.push_str("abstract ");
    }
    if v.is_const() {
        out.push_str("const ");
    }
    if v.is_final() {
        out.push_str("final ");
    }
    if !htag.is_empty() {
        out.push_str(&format!("</{}>", htag));
    }
}

/// Print all modifiers associated with this slot
fn slot_modifiers(ns: &Namespace, slot: SlotDefId, out: &mut String, htag: &str) {
    let s = ns.s(SlotRef::Def(slot));
    if !htag.is_empty() {
        out.push_str(&format!("<{}>", htag));
    }
    if s.is_public() {
        out.push_str("<em>public</em> ");
    }
    if s.is_protected() {
        out.push_str("<em>protected</em> ");
    }
    if s.is_private() {
        out.push_str("<em>private</em> ");
    }
    if s.is_internal() {
        out.push_str("<em>internal</em> ");
    }
    if s.is_static() {
        out.push_str("<em>static</em> ");
    }
    if s.is_abstract() {
        out.push_str("<em>abstract</em> "); // abstract implies virtual
    } else if s.is_action() {
        out.push_str("<em>action</em> "); // action implies virtual
    } else if s.is_virtual() {
        out.push_str("<em>virtual</em> ");
    }
    if s.is_native() {
        out.push_str("<em>native</em> ");
    }
    if s.is_override() {
        out.push_str("<em>override</em> ");
    }
    if s.is_const() {
        out.push_str("<em>const</em> ");
    }
    if s.is_define() {
        out.push_str("<em>define</em> ");
    }
    if s.is_inline() {
        out.push_str("<em>inline</em> ");
    }
    if s.is_property() {
        out.push_str("<em>property</em> ");
    }
    if !htag.is_empty() {
        out.push_str(&format!("</{}>", htag));
    }
}

/// Parse the text into a DocNode array and write out
/// as HTMl markup.
fn write_doc(doc: &str, out: &mut String) {
    for node in DocParser::new(doc).parse() {
        match node {
            DocNode::Para { text } => {
                out.push_str("<p>");
                out.push_str(&XWriter::safe_string(&text, true));
                out.push_str("</p>\n");
            }
            DocNode::Pre { text } => {
                out.push_str("<pre class='doc'>");
                out.push_str(&XWriter::safe_string(&text, true));
                out.push_str("</pre>\n");
            }
        }
    }
}

/// Write out a Type as a hyperlink.
fn type_link(ns: &Namespace, t: TypeRef, out: &mut String, shorten: bool) {
    let v = ns.t(t);
    if v.is_primitive() {
        out.push_str(&v.to_string());
    } else if v.is_array() {
        type_link(ns, v.array_of(), out, shorten);
        out.push_str("[]");
    } else if !v.is_public() {
        let base = v.base().unwrap_or_else(|| throw("java.lang.NullPointerException", "t.base()"));
        type_link(ns, base, out, shorten);
    } else {
        let name = if shorten { v.name().to_string() } else { v.qname() };
        let kit = v.kit().unwrap_or_else(|| throw("java.lang.NullPointerException", "t.kit()"));
        let href = format!("../{}/{}.html", ns.k(kit).name(), v.name());
        out.push_str("<a href='");
        out.push_str(&href);
        out.push_str("'>");
        out.push_str(&name);
        out.push_str("</a>");
    }
}

////////////////////////////////////////////////////////////////
// Utils (shared with WriteMd)
////////////////////////////////////////////////////////////////

pub(crate) fn is_doc_type(ns: &Namespace, t: TypeDefId) -> CResult<bool> {
    if !ns.t(TypeRef::Def(t)).is_public() {
        return Ok(false);
    }
    if type_util::is_test_only(ns, TypeRef::Def(t))? {
        return Ok(false);
    }
    Ok(true)
}

pub(crate) fn is_doc_slot(ns: &Namespace, slot: SlotDefId) -> bool {
    let s = ns.s(SlotRef::Def(slot));
    if s.is_private() {
        return false;
    }
    if s.is_internal() {
        return false;
    }
    if ns.ast.slot(slot).synthetic {
        return false;
    }
    true
}

/// `m.isInstanceInit()` for a `MethodDef`
pub(crate) fn is_instance_init(ns: &Namespace, slot: SlotDefId) -> bool {
    let s = ns.ast.slot(slot);
    matches!(s.kind, SlotDefKind::Method(_)) && s.name == INSTANCE_INIT
}

/// `TypeComparator`: by name.
pub(crate) fn type_compare(ns: &Namespace, a: TypeDefId, b: TypeDefId) -> Ordering {
    java::compare_to(&ns.ast.type_def(a).name, &ns.ast.type_def(b).name)
}

/// `SlotComparator`: fields first, then by name.
pub(crate) fn slot_compare(ns: &Namespace, a: SlotDefId, b: SlotDefId) -> Ordering {
    let (a, b) = (ns.ast.slot(a), ns.ast.slot(b));
    let a_field = matches!(a.kind, SlotDefKind::Field(_));
    let b_field = matches!(b.kind, SlotDefKind::Field(_));
    // If types are the same, order by name string as usual
    if a_field == b_field {
        return java::compare_to(&a.name, &b.name);
    }
    // If types are different, FieldDef comes first
    if a_field {
        Ordering::Less
    } else {
        Ordering::Greater
    }
}

