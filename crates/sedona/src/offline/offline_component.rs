//! Port of `sedona.offline.OfflineComponent`.
//!
//! The struct [`OfflineComponent`] is the component's own state.  The original's methods
//! that reach into the tree (`parent()`, `children()`, `path()`, the XML and binary
//! encoders and decoders) are methods of [`OfflineApp`] taking a [`CompRef`]; they are
//! in this file, next to the code they were ported from.

use super::offline_app::OfflineApp;
use super::{null_pointer_msg, out_of_memory, OfflineError, Result};
use crate::buf::Buf;
use crate::component::{self, Component, ComponentBase};
use crate::link::Link;
use crate::schema::Type;
use crate::util::Exception;
use crate::value::Value;
use crate::xml::{XElem, XException, XWriter};
use std::collections::HashMap;

/// A handle to a component mounted in an [`OfflineApp`].  It is only meaningful for the
/// app that handed it out, and becomes stale when the component is removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CompRef(pub(crate) usize);

/// OfflineComponent models a Sedona component within an OfflineApp when working with sax
/// and sab application files.
#[derive(Debug, Clone)]
pub struct OfflineComponent {
    base: ComponentBase,
    pub(crate) id: i32,
    /// `null` until the component is named.
    pub(crate) name: Option<String>,
    /// The original's `app != null`.
    pub(crate) mounted: bool,
    pub(crate) parent: Option<CompRef>,
    /// Lazily created, as in the original (a component that never had a child has none).
    pub(crate) kids: Option<Vec<CompRef>>,
    pub(crate) kids_by_name: Option<HashMap<Option<String>, CompRef>>,
    /// The links into and out of this component; kept up to date by the app.
    pub(crate) links: Vec<Link>,
}

impl OfflineComponent {
    ////////////////////////////////////////////////////////////////
    // Constructor
    ////////////////////////////////////////////////////////////////

    /// `new OfflineComponent(type)`: no name, no id (-1).
    pub fn new(type_: Type) -> OfflineComponent {
        OfflineComponent {
            base: ComponentBase::new(type_),
            id: -1,
            name: None,
            mounted: false,
            parent: None,
            kids: None,
            kids_by_name: None,
            links: Vec::new(),
        }
    }

    /// `new OfflineComponent(type, name)`; the name must be valid
    /// ([`component::assert_name`]).
    pub fn with_name(type_: Type, name: &str) -> crate::util::Result<OfflineComponent> {
        let mut c = OfflineComponent::new(type_);
        c.rename(name)?;
        Ok(c)
    }

    /// `new OfflineComponent(type, name, id)`
    pub fn with_name_id(type_: Type, name: Option<&str>, id: i32) -> crate::util::Result<OfflineComponent> {
        let mut c = OfflineComponent::new(type_);
        c.id = id;
        if let Some(name) = name {
            c.rename(name)?;
        }
        Ok(c)
    }

    ////////////////////////////////////////////////////////////////
    // Identity
    ////////////////////////////////////////////////////////////////

    /// Is this component mounted in an app (the original's `app() != null`).
    pub fn is_mounted(&self) -> bool {
        self.mounted
    }

    /// The component name which is unique with its parent; `None` is the original's null.
    pub fn name_opt(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// Rename this component, which must not be mounted: a mounted component is renamed
    /// with [`OfflineApp::rename`], because its parent indexes its children by name.
    pub fn rename(&mut self, new_name: &str) -> crate::util::Result<()> {
        component::assert_name(new_name)?;
        if self.mounted && self.parent.is_some() {
            return Err(Exception::illegal_state("Mounted component must be renamed with OfflineApp::rename"));
        }
        self.name = Some(new_name.to_string());
        Ok(())
    }

    /// Set the id of a component that is not mounted (the original's package private `id`
    /// field).  Has no effect on a mounted component, whose id the app has indexed.
    pub fn set_id(&mut self, id: i32) {
        if !self.mounted {
            self.id = id;
        }
    }

    fn name_str(&self) -> &str {
        self.name.as_deref().unwrap_or("null")
    }

    ////////////////////////////////////////////////////////////////
    // Binary Encode
    ////////////////////////////////////////////////////////////////

    pub(crate) fn encode_binary_props(&self, out: &mut Buf) -> Result<()> {
        for slot in self.base.type_.slots() {
            if slot.is_prop() && slot.is_config() {
                self.base.get(&slot).ok_or_else(|| null_return("encodeBinary(sedona.Buf)"))?.encode_binary(out);
            }
        }
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // Binary Decode
    ////////////////////////////////////////////////////////////////

    pub(crate) fn decode_binary_props(&mut self, input: &mut Buf) -> Result<()> {
        for slot in self.base.type_.slots() {
            if slot.is_prop() && slot.is_config() {
                let val = self.base.get(&slot).ok_or_else(|| null_return("decodeBinary(sedona.Buf)"))?.decode_binary(input)?;
                self.base.set(&slot, Some(val))?;
            }
        }
        Ok(())
    }
}

impl Component for OfflineComponent {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn base_mut(&mut self) -> &mut ComponentBase {
        &mut self.base
    }

    /// Get the id which identifies this component in its app.
    fn id(&self) -> i32 {
        self.id
    }

    /// Get the component name which is unique with its parent (`"null"` if it has none).
    fn name(&self) -> String {
        self.name_str().to_string()
    }

    /// Get the list of links into and out of this component (none if it is not mounted).
    fn links(&self) -> Vec<Link> {
        self.links.clone()
    }
}

/// `value.getClass().getName()`
fn class_name(v: &Value) -> &'static str {
    match v {
        Value::Bool(_) => "sedona.Bool",
        Value::Byte(_) => "sedona.Byte",
        Value::Short(_) => "sedona.Short",
        Value::Int(_) => "sedona.Int",
        Value::Long(_) => "sedona.Long",
        Value::Float(_) => "sedona.Float",
        Value::Double(_) => "sedona.Double",
        Value::Buf(_) => "sedona.Buf",
        Value::Str(_) => "sedona.Str",
    }
}

/// What a component of the binary format says about its place in the tree.
pub(crate) struct Decoded {
    pub(crate) comp: CompRef,
    pub(crate) parent_id: i32,
    pub(crate) children_id: i32,
    pub(crate) next_sibling_id: i32,
}

impl OfflineApp {
    ////////////////////////////////////////////////////////////////
    // Identity
    ////////////////////////////////////////////////////////////////

    /// Rename a component.
    pub fn rename(&mut self, c: CompRef, new_name: &str) -> crate::util::Result<()> {
        component::assert_name(new_name)?;
        let (parent, old) = {
            let comp = self.comp(c);
            (comp.parent, comp.name.clone())
        };
        if let Some(p) = parent {
            if let Some(by_name) = self.comp_mut(p).kids_by_name.as_mut() {
                by_name.remove(&old);
                by_name.insert(Some(new_name.to_string()), c);
            }
        }
        self.comp_mut(c).name = Some(new_name.to_string());
        Ok(())
    }

    /// Get the parent component (`None` for the app itself).
    pub fn parent(&self, c: CompRef) -> Option<CompRef> {
        self.comp(c).parent
    }

    /// Get list of the component's children.
    pub fn children(&self, c: CompRef) -> Vec<CompRef> {
        self.comp(c).kids.clone().unwrap_or_default()
    }

    /// Lookup a child by its simple name.
    pub fn child(&self, c: CompRef, name: &str) -> Option<CompRef> {
        self.comp(c).kids_by_name.as_ref()?.get(&Some(name.to_string())).copied()
    }

    /// Get the path string of a component as a series of names separated by a forward
    /// slash (`/` for the app).  It can only fail on a tree with a cycle, which a corrupt
    /// binary file can describe.
    pub fn path(&self, c: CompRef) -> Result<String> {
        let mut names: Vec<&str> = Vec::new();
        let mut p = Some(c);
        while let Some(x) = p {
            if names.len() > self.arena_len() {
                return Err(out_of_memory().into());
            }
            let comp = self.comp(x);
            names.push(comp.name_str());
            p = comp.parent;
        }
        Ok(component::path(&names))
    }

    /// Get the list of links into and out of the component.
    pub fn links_of(&self, c: CompRef) -> Vec<Link> {
        self.comp(c).links.clone()
    }

    /// Check that a component of this app and a component of that app, and all their
    /// descendants, are exactly the same.
    ///
    /// The original recurses into the children; this walks them in the same order on an
    /// explicit stack.  Where the JVM throws `StackOverflowError` (a cyclic tree), the port,
    /// which cannot throw from a `bool`, returns false once the depth exceeds the number of
    /// components.
    pub fn comp_equivalent(&self, this: CompRef, that_app: &OfflineApp, that: CompRef) -> bool {
        // pairs still to compare, with their depth; the last one is compared next
        let mut stack = vec![(this, that, 0usize)];
        while let Some((x, y, depth)) = stack.pop() {
            if depth > self.arena_len().max(that_app.arena_len()) {
                return false;
            }
            match self.comp_equivalent_one(x, that_app, y) {
                Some((this_kids, that_kids)) => {
                    stack.extend(this_kids.into_iter().zip(that_kids).rev().map(|(a, b)| (a, b, depth + 1)))
                }
                None => return false,
            }
        }
        true
    }

    /// One step of `equivalent`: compare two components without their children; returns
    /// the children to compare (of equal length) or `None` if they differ.
    fn comp_equivalent_one(&self, this: CompRef, that_app: &OfflineApp, that: CompRef) -> Option<(Vec<CompRef>, Vec<CompRef>)> {
        // this.getClass() != that.getClass()
        if (this == self.root()) != (that == that_app.root()) {
            return None;
        }
        let a = self.comp(this);
        let b = that_app.comp(that);

        // meta-data
        if a.type_().qname != b.type_().qname || a.id != b.id || a.name != b.name {
            return None;
        }

        // properties
        let this_slots = a.type_().slots();
        let that_slots = b.type_().slots();
        if this_slots.len() != that_slots.len() {
            return None;
        }
        for (this_slot, that_slot) in this_slots.iter().zip(&that_slots) {
            if this_slot.is_prop() {
                if !that_slot.is_prop() {
                    return None;
                }
                if a.get(this_slot) != b.get(that_slot) {
                    return None;
                }
            }
        }

        // children
        let this_kids = self.children(this);
        let that_kids = that_app.children(that);
        if this_kids.len() != that_kids.len() {
            return None;
        }
        Some((this_kids, that_kids))
    }

    ////////////////////////////////////////////////////////////////
    // XML Encode
    ////////////////////////////////////////////////////////////////

    /// Encode a component and its descendants as a `<comp>` element.
    pub fn encode_xml(&self, c: CompRef, out: &mut XWriter<'_>, indent: i32) -> Result<()> {
        self.encode_xml_depth(c, out, indent, 0)
    }

    /// The original's recursive `encodeXml` / `encodeXmlChildren`, run on an explicit stack
    /// so a deep tree cannot overflow the native stack.  The JVM throws
    /// `StackOverflowError` on a cyclic tree (and on a very deep one, at a depth that
    /// depends on its stack size); the port does once the depth exceeds the number of
    /// components, which only a cycle reaches.
    fn encode_xml_depth(&self, c: CompRef, out: &mut XWriter<'_>, indent: i32, depth: usize) -> Result<()> {
        let mut stack = Vec::new();
        self.encode_xml_start(c, out, indent, depth, &mut stack)?;
        while let Some(top) = stack.last_mut() {
            if top.next < top.kids.len() {
                // encodeXmlChildren: the next child, indented 2 more
                let kid = top.kids[top.next];
                top.next += 1;
                let (indent, depth) = (top.indent + 2, top.depth + 1);
                self.encode_xml_start(kid, out, indent, depth, &mut stack)?;
            } else if let Some(done) = stack.pop() {
                // close tag
                if !done.start_closed {
                    out.w("/>\n");
                } else {
                    out.indent(done.indent).w("</comp>\n");
                }
            }
        }
        Ok(())
    }

    /// The start of `encodeXml`: start tag, props and the `>` before the children; pushes
    /// the frame that encodes the children and closes the element.
    fn encode_xml_start(
        &self,
        c: CompRef,
        out: &mut XWriter<'_>,
        indent: i32,
        depth: usize,
        stack: &mut Vec<XmlFrame>,
    ) -> Result<()> {
        // a tree deeper than there are components has a cycle
        if depth > self.arena_len() {
            return Err(Exception::bare("java.lang.StackOverflowError").into());
        }
        let comp = self.comp(c);

        // start tag
        out.indent(indent).w("<!-- ").w(self.path(c)?).w(" -->\n");
        out.indent(indent).w("<comp");
        out.attr(" name", comp.name_str()).attr(" id", comp.id.to_string()).attr(" type", &comp.type_().qname);

        // child elements
        let mut start_closed = false;
        start_closed = self.encode_xml_props(c, out, indent + 2, start_closed)?;
        let kids = self.children(c);
        if !kids.is_empty() && !start_closed {
            out.w(">\n");
            start_closed = true;
        }
        stack.push(XmlFrame { indent, depth, start_closed, kids, next: 0 });
        Ok(())
    }

    pub(crate) fn encode_xml_props(&self, c: CompRef, out: &mut XWriter<'_>, indent: i32, mut start_closed: bool) -> Result<bool> {
        let comp = self.comp(c);
        for slot in comp.type_().slots() {
            if !slot.is_prop() {
                continue;
            }
            let value = comp
                .get(&slot)
                .ok_or_else(|| null_pointer_msg("Cannot invoke \"sedona.Value.equals(Object)\" because \"<local7>\" is null"))?;
            if Some(value) == slot.def() {
                continue;
            }

            if !start_closed {
                out.w(">\n");
                start_closed = true;
            }
            out.indent(indent).w("<prop").attr(" name", &slot.name).attr(" val", value.encode_string()?).w("/>\n");
        }
        Ok(start_closed)
    }

    /// `encodeXmlChildren`
    pub(crate) fn encode_xml_children(&self, c: CompRef, out: &mut XWriter<'_>, indent: i32, mut start_closed: bool) -> Result<bool> {
        let kids = self.children(c);
        if kids.is_empty() {
            return Ok(start_closed);
        }

        if !start_closed {
            out.w(">\n");
            start_closed = true;
        }

        for kid in kids {
            self.encode_xml_depth(kid, out, indent, 1)?;
        }

        Ok(start_closed)
    }

    ////////////////////////////////////////////////////////////////
    // XML Decode
    ////////////////////////////////////////////////////////////////

    /// The original's `xml.elem(i)`, which casts the content to `XElem`.
    fn elem_cast(xml: &XElem, i: usize) -> Result<&XElem> {
        xml.elem_at(i).ok_or_else(|| {
            Exception::new(
                "java.lang.ClassCastException",
                "class sedona.xml.XText cannot be cast to class sedona.xml.XElem \
                 (sedona.xml.XText and sedona.xml.XElem are in unnamed module of loader 'app')",
            )
            .into()
        })
    }

    pub(crate) fn decode_xml_props(&mut self, c: CompRef, xml: &XElem) -> Result<()> {
        for i in 0..xml.content_size() {
            let e = Self::elem_cast(xml, i)?;
            if e.name() == "prop" {
                self.decode_xml_prop(c, e)?;
            }
        }
        Ok(())
    }

    fn decode_xml_prop(&mut self, c: CompRef, xml: &XElem) -> Result<()> {
        let name = xml.get("name")?;
        let comp = self.comp_mut(c);
        let slot = match comp.type_().slot_named(name) {
            Some(slot) => slot,
            None => {
                println!("WARNING: Unknown slot {}.{} [{}]", comp.type_(), name, xml.location());
                return Ok(());
            }
        };

        // parse the value
        let val_str = xml.get("val")?;
        let val = match comp.get(&slot) {
            Some(val) => val,
            // the slot is an action: the original fails building its error message (helpful
            // NPE; sedona.jar has no LocalVariableTable, so the JVM names val by its slot)
            None => {
                return Err(null_pointer_msg("Cannot invoke \"Object.getClass()\" because \"<local5>\" is null").into());
            }
        };
        let val = match val.decode_string(val_str) {
            Ok(val) => val,
            Err(_) => {
                return Err(XException::new(
                    format!("Invalid {} format: {}", class_name(val), val_str),
                    Some(xml.location()),
                )
                .into())
            }
        };

        // set the value
        comp.base_mut().set(&slot, Some(val)).map_err(|e| {
            // new XException(e.getMessage(), xml)
            OfflineError::Xml(XException::new(e.message(), Some(xml.location())))
        })
    }

    pub(crate) fn decode_xml_children(&mut self, c: CompRef, xml: &XElem) -> Result<()> {
        for i in 0..xml.content_size() {
            let kid_elem = Self::elem_cast(xml, i)?;
            if kid_elem.name() == "comp" {
                match self.decode_xml_child(c, kid_elem) {
                    Ok(()) => {}
                    Err(OfflineError::Xml(e)) => return Err(OfflineError::Xml(e)),
                    Err(OfflineError::Other(e)) => {
                        return Err(XException::new(
                            format!("Cannot decode component: {}", e.to_java_string()),
                            Some(kid_elem.location()),
                        )
                        .into())
                    }
                }
            }
        }
        Ok(())
    }

    fn decode_xml_child(&mut self, c: CompRef, xml: &XElem) -> Result<()> {
        let err = |msg: String| XException::new(msg, Some(xml.location()));

        // create instance from type
        let qname = xml.get("type")?;
        let type_ = match self.schema.type_named(qname)? {
            Some(t) => t,
            None => return Err(err(format!("Unknown type in schema: {}", qname)).into()),
        };
        let mut kid = OfflineComponent::new(type_);

        // decode id
        kid.id = xml.geti_or("id", -1)?;

        // decode name
        let name = xml.get("name")?;
        if let Some(e) = component::check_name(name) {
            return Err(err(format!("Invalid name \"{}\" ({})", name, e)).into());
        }
        kid.rename(name)?;

        // add it to the application
        let kid = self.add(c, kid)?;

        // decode props and children
        self.decode_xml_props(kid, xml)?;
        self.decode_xml_children(kid, xml)
    }

    ////////////////////////////////////////////////////////////////
    // Binary Encode
    ////////////////////////////////////////////////////////////////

    /// Encode one component in the binary app format.
    pub fn encode_binary(&self, c: CompRef, out: &mut Buf) -> Result<()> {
        let comp = self.comp(c);
        out.u2(comp.id);
        out.u1(comp.type_().kit().id);
        out.u1(comp.type_().id);
        self.encode_binary_meta(c, out)?;
        comp.encode_binary_props(out)?;
        out.u1(b';' as i32);
        Ok(())
    }

    fn encode_binary_meta(&self, c: CompRef, out: &mut Buf) -> Result<()> {
        // Java model uses arrays, but binary format
        // is based on linked list id pointers
        let comp = self.comp(c);
        let mut parent_id = -1;
        let mut children_id = -1;
        let mut next_sibling_id = -1;

        if let Some(p) = comp.parent {
            let parent = self.comp(p);
            parent_id = parent.id;
            let kids = parent.kids.as_ref().ok_or_else(|| {
                null_pointer_msg("Cannot invoke \"java.util.ArrayList.indexOf(Object)\" because \"this.parent.kids\" is null")
            })?;
            // indexOf is -1 if a corrupt file put this component under another parent
            let next = kids.iter().position(|&k| k == c).map_or(0, |i| i + 1);
            if next < kids.len() {
                next_sibling_id = self.comp(kids[next]).id;
            }
        }

        if let Some(&first) = comp.kids.as_ref().and_then(|kids| kids.first()) {
            children_id = self.comp(first).id;
        }

        // Buf.str(null) fails on s.length()
        let name = comp
            .name
            .as_deref()
            .ok_or_else(|| null_pointer_msg("Cannot invoke \"String.length()\" because \"<local1>\" is null"))?;
        out.str(name)?;
        out.u2(parent_id);
        out.u2(children_id);
        out.u2(next_sibling_id);
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // Binary Decode
    ////////////////////////////////////////////////////////////////

    pub(crate) fn decode_binary_comp(&mut self, input: &mut Buf, id: i32) -> Result<Decoded> {
        // identity
        let kit_id = input.read_u1()?;
        let type_id = input.read_u1()?;
        let index_err = |i: i32, len: usize| {
            Exception::new("java.lang.ArrayIndexOutOfBoundsException", format!("Index {} out of bounds for length {}", i, len))
        };
        let kit = self.schema.kit_at(kit_id).ok_or_else(|| index_err(kit_id, self.schema.kit_count()))?;
        let type_ = kit.type_at(type_id).ok_or_else(|| index_err(type_id, kit.type_count()))?;

        // create component
        let c = if id == 0 {
            self.root()
        } else {
            let mut comp = OfflineComponent::new(type_);
            comp.mounted = true;
            self.alloc(comp)
        };
        self.comp_mut(c).id = id;

        // meta-data
        let name = input.read_str()?;
        self.comp_mut(c).name = Some(name);
        let parent_id = input.read_u2()?;
        let children_id = input.read_u2()?;
        let next_sibling_id = input.read_u2()?;

        // props
        self.comp_mut(c).decode_binary_props(input)?;

        // end of component magic
        if input.read_u1()? != b';' as i32 {
            return Err(Exception::io(format!("Corrupted component {} {}", id, self.comp(c).name_str())).into());
        }

        Ok(Decoded { comp: c, parent_id, children_id, next_sibling_id })
    }
}

/// The helpful NPE of `get(slot).<method>` when `get` returns null.
fn null_return(method: &str) -> Exception {
    null_pointer_msg(&format!(
        "Cannot invoke \"sedona.Value.{}\" because the return value of \"sedona.offline.OfflineComponent.get(sedona.Slot)\" is null",
        method
    ))
}

/// A component of [`OfflineApp::encode_xml`] whose children are being encoded.
struct XmlFrame {
    indent: i32,
    depth: usize,
    start_closed: bool,
    kids: Vec<CompRef>,
    next: usize,
}
