//
// Copyright (c) 2018 Sedona Community.
// Licensed under the Academic Free License version 3.0
//
// History:
//   27 Dec 18 divisuals  Creation
//

//! Port of `sedonac.steps.WriteMd`.

use crate::ast::{KitDefId, SlotDefId, SlotDefKind, TypeDefId};
use crate::compiler::Compiler;
use crate::compiler_exception::CResult;
use crate::compiler_step::{CompilerStep, StepState};
use crate::location::Location;
use crate::namespace::{throw, Namespace, SlotRef, TypeRef};
use crate::steps::init_stage_platform::{delete, mkdir};
use crate::steps::write_doc::{is_doc_slot, is_doc_type, is_instance_init, slot_compare, type_compare};
use crate::util::{DocNode, DocParser};
use sedona::xml::XWriter;
use std::path::PathBuf;

/// WriteMd generates the Markdown Sedona docs for the APIs
/// if the Compiler.md flag is set to true.
pub struct WriteMd<'a> {
    pub c: &'a mut Compiler,
    pub step: StepState,
    kit: Option<KitDefId>,
    dir: PathBuf,
    types: Vec<TypeDefId>,
    www: bool,
}

impl<'a> WriteMd<'a> {
    pub fn new(c: &'a mut Compiler) -> WriteMd<'a> {
        WriteMd { c, step: StepState::default(), kit: None, dir: PathBuf::new(), types: Vec::new(), www: false }
    }
}

impl CompilerStep for WriteMd<'_> {
    fn run(&mut self) -> CResult<()> {
        if !self.c.md {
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

        self.c.log.info(&format!("  WriteMd [{}]", self.dir.display()));

        self.mkdir()?;
        self.filter_types()?;
        self.index()?;
        self.generate()
    }
}

impl WriteMd<'_> {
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
        out.push_str("[![Sedona](../../logo.png)](/)\n");
        out.push_str("# ");
        out.push_str(title);
        out.push('\n');
        self.nav(out, title);
        out.push_str("\n---\n");
    }

    fn footer(&self, out: &mut String, title: &str) {
        out.push_str("\n---\n");
        self.nav(out, title);
    }

    fn nav(&self, out: &mut String, title: &str) {
        if self.www {
            // wwwNav: everything is commented out in the original
        } else {
            self.norm_nav(out, title)
        }
    }

    fn norm_nav(&self, out: &mut String, title: &str) {
        let kit = self.kit_name();
        out.push_str("[Doc Home](/) > ");
        out.push_str("[API Index](/api/api) > ");
        out.push_str(&format!("[{}](/api/{})", kit, kit));
        if !equals_ignore_case(title, kit) {
            out.push_str(" > ");
            out.push_str(title);
        }
        out.push('\n');
    }

    ////////////////////////////////////////////////////////////////
    // Index
    ////////////////////////////////////////////////////////////////

    fn index(&mut self) -> CResult<()> {
        let f = self.dir.join("index.md");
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
        out.push_str(&kit.description);
        out.push_str("\n\n");

        for t in &self.types {
            let name = &ns.ast.type_def(*t).name;
            out.push_str(&format!("#### [{}]({})\n", name, name));
        }
        out.push('\n');
        self.footer(out, &kit.name);
    }

    ////////////////////////////////////////////////////////////////
    // Generate
    ////////////////////////////////////////////////////////////////

    fn generate(&mut self) -> CResult<()> {
        for t in self.types.clone() {
            let f = self.dir.join(format!("{}.md", self.c.ns.ast.type_def(t).name));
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
        self.header(out, &td.name);

        // inheritance
        out.push_str("## Inheritance\n");
        // can't eliminate this HTML tag; MD doesn't allow hyperlinks within code
        out.push_str("<pre class='inheritance'>\n");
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

        // Print modifiers
        // can't eliminate this HTML tag; MD doesn't allow styling within code
        out.push_str("<code style='color:darkgreen;font-weight:bold;font-size:120%'>");
        type_modifiers(ns, t, out);
        out.push_str(&format!(" class <b style='font-weight:bolder'>{}</b>  ", td.name));
        out.push_str("</code>");

        // Print facets
        let facets = td.node.facets();
        if !facets.is_empty() {
            out.push_str("<code style='color:darkblue;font-weight:bold'>\n");
            out.push_str(&XWriter::safe_string(&facets.to_string(), true));
            out.push_str("</code>\n");
        }
        // type doc
        if let Some(doc) = &td.doc {
            out.push('\n');
            write_md(doc, out);
        }
        // slot details
        let mut slots = ns.ast.slot_defs(t);
        slots.sort_by(|a, b| slot_compare(ns, *a, *b));
        let mut dl = false;
        let mut method_start = false;
        for slot in slots {
            if !is_doc_slot(ns, slot) {
                continue;
            }
            if !dl {
                out.push_str("\n---\n");
                out.push_str("## Fields\n");
                out.push_str("<dl>\n");
                dl = true;
            }

            // Print name of method - except if cstr, print type name instead of _iInit
            let s = ns.ast.slot(slot);
            let mut sname = s.name.clone();
            if matches!(s.kind, SlotDefKind::Method(_)) {
                if !method_start {
                    // add method title first time
                    out.push_str("\n---\n");
                    out.push_str("## Methods\n");
                    method_start = true;
                }
                if is_instance_init(ns, slot) {
                    sname = ns.ast.type_def(s.parent).name.clone();
                }
            }
            out.push_str("### ");
            out.push_str(&sname);
            out.push('\n');

            // can't eliminate HTML tag; MD doesn't allow styling/ links within code
            out.push_str("<code>");
            slot_def(ns, slot, out);
            out.push_str("</code>\n");

            if let Some(doc) = &s.doc {
                write_md(doc, out);
            }
        }
        if dl {
            out.push_str("</dl>\n");
        }

        self.footer(out, &td.name);
    }
}

/// Generate the documentation for this SlotDef.
fn slot_def(ns: &Namespace, slot: SlotDefId, out: &mut String) {
    let s = ns.ast.slot(slot);
    match &s.kind {
        SlotDefKind::Field(f) => {
            slot_modifiers(ns, slot, out);
            out.push_str("**");
            type_link(ns, f.ty, out, true);
            out.push(' ');
            out.push_str(&s.name);
            out.push_str("**");
        }
        SlotDefKind::Method(m) => {
            slot_modifiers(ns, slot, out);
            out.push_str("**");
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
            out.push_str("**");
        }
    }

    // If any facets, print them last
    let facets = s.node.facets();
    if !facets.is_empty() {
        out.push_str(&XWriter::safe_string(&format!(" {}", facets), true));
    }
}

/// `writeCopyright(out)`: its body is commented out in the original.
pub fn write_copyright(_out: &mut String) {}

/// Print all modifiers associated with this type
fn type_modifiers(ns: &Namespace, t: TypeDefId, out: &mut String) {
    let v = ns.t(TypeRef::Def(t));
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
}

/// Print all modifiers associated with this slot
fn slot_modifiers(ns: &Namespace, slot: SlotDefId, out: &mut String) {
    let s = ns.s(SlotRef::Def(slot));
    if s.is_public() {
        out.push_str("_public_ ");
    }
    if s.is_protected() {
        out.push_str("_protected_ ");
    }
    if s.is_private() {
        out.push_str("_private_ ");
    }
    if s.is_internal() {
        out.push_str("_internal_ ");
    }
    if s.is_static() {
        out.push_str("_static_ ");
    }
    if s.is_abstract() {
        out.push_str("_abstract_ "); // abstract implies virtual
    } else if s.is_action() {
        out.push_str("_action_ "); // action implies virtual
    } else if s.is_virtual() {
        out.push_str("_virtual_ ");
    }
    if s.is_native() {
        out.push_str("_native_ ");
    }
    if s.is_override() {
        out.push_str("_override_ ");
    }
    if s.is_const() {
        out.push_str("_const_ ");
    }
    if s.is_define() {
        out.push_str("_define_ ");
    }
    if s.is_inline() {
        out.push_str("_inline_ ");
    }
    if s.is_property() {
        out.push_str("_property_ ");
    }
}

/// Parse the text into a DocNode array and write out
/// as Markdown markup.
fn write_md(doc: &str, out: &mut String) {
    for node in DocParser::new(doc).parse() {
        match node {
            DocNode::Para { text } => {
                out.push('\n');
                out.push_str(&text);
                out.push('\n');
            }
            DocNode::Pre { text } => {
                out.push_str("\n```\n");
                out.push_str(&text);
                out.push_str("\n```\n");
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
        let href = format!("/api/{}/{}", ns.k(kit).name(), v.name());
        out.push_str(&format!("[{}]({})", name, href));
    }
}

/// `String.equalsIgnoreCase`: UTF-16 units compared after `toUpperCase` / `toLowerCase`.
fn equals_ignore_case(a: &str, b: &str) -> bool {
    let a: Vec<u16> = a.encode_utf16().collect();
    let b: Vec<u16> = b.encode_utf16().collect();
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b.iter()).all(|(x, y)| {
        if x == y {
            return true;
        }
        let (cx, cy) = (char::from_u32(*x as u32), char::from_u32(*y as u32));
        match (cx, cy) {
            (Some(cx), Some(cy)) => {
                let ux = cx.to_uppercase().next().unwrap_or(cx);
                let uy = cy.to_uppercase().next().unwrap_or(cy);
                ux == uy || ux.to_lowercase().next() == uy.to_lowercase().next()
            }
            _ => false,
        }
    })
}

