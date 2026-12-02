//! Port of `sedona.xml.XElem`.
//!
//! Java overloads are spelled out: `get(name)` / `get(ns, name)` / `get(name, def)` become
//! [`XElem::get`] / [`XElem::get_ns`] / [`XElem::get_or`] (and [`XElem::get_opt`] for a
//! `null` default); `geti(name, def)` is [`XElem::geti_or`]; `elems()` / `elems(name)` /
//! `elems(ns)` / `elems(ns, name)` are [`XElem::elems`] / [`XElem::elems_named`] /
//! [`XElem::elems_ns`] / [`XElem::elems_ns_named`]; `elem(name, required)` is
//! [`XElem::elem_required`]; `write(out, indent)` is [`XElem::write_indent`].
//!
//! `getDepend(name)` is not here: `sedona.Depend` belongs to the core package, which adds
//! it next to its `Depend` type.

use super::{XContent, XException, XLocation, XNs, XText, XWriter};
use crate::util::java;
use crate::util::{Abstime, Version};
use std::fmt;
use std::path::Path;
use std::sync::Arc;

/// One attribute of an element.  Note that the special prefixes "xml" and "xmlns" have no
/// namespace and are combined into the name (`xmlns:foo`, `xml:lang`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XAttr {
    pub name: String,
    pub ns: Option<Arc<XNs>>,
    pub value: String,
}

/// XElem models a XML Element construct.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XElem {
    pub(crate) filename: Option<Arc<str>>,
    pub(crate) ns: Option<Arc<XNs>>,
    pub(crate) name: String,
    pub(crate) attr: Vec<XAttr>,
    pub(crate) content: Vec<XContent>,
    pub(crate) line: i32,
}

impl Default for XElem {
    /// Convenience for `XElem::new("unnamed")`.
    fn default() -> Self {
        XElem::new("unnamed")
    }
}

impl XElem {
    ////////////////////////////////////////////////////////////////
    // Constructors
    ////////////////////////////////////////////////////////////////

    /// Create a new element with the specified local name and no namespace.
    pub fn new(name: &str) -> XElem {
        XElem::with_ns(None, name)
    }

    /// Create a new element with the specified namespace and local name.
    pub fn with_ns(ns: Option<Arc<XNs>>, name: &str) -> XElem {
        XElem { filename: None, ns, name: name.to_string(), attr: Vec::new(), content: Vec::new(), line: 0 }
    }

    /// Create a new element and define a new namespace attribute for the element using the
    /// specified prefix and uri.
    pub fn with_new_ns(ns_prefix: &str, ns_uri: &str, name: &str) -> XElem {
        let mut e = XElem::new(name);
        e.ns = Some(e.define_ns(ns_prefix, ns_uri));
        e
    }

    ////////////////////////////////////////////////////////////////
    // Name
    ////////////////////////////////////////////////////////////////

    /// Get the namespace for this element.  If no namespace has been defined for this
    /// element then return `None`.
    pub fn ns(&self) -> Option<&Arc<XNs>> {
        self.ns.as_ref()
    }

    /// Return `ns().prefix()` or `None` if no namespace is defined for this element.
    pub fn prefix(&self) -> Option<&str> {
        self.ns.as_ref().map(|ns| ns.prefix.as_str())
    }

    /// Return `ns().uri()` or `None` if no namespace is defined for this element.
    pub fn uri(&self) -> Option<&str> {
        self.ns.as_ref().map(|ns| ns.uri.as_str())
    }

    /// Get the local name of the element (without prefix).
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Get the qualified name of the element.  If this element has a prefix, then this is
    /// `<prefix>:<name>`.  If no prefix is defined then return the local name.
    pub fn qname(&self) -> String {
        match &self.ns {
            Some(ns) if !ns.prefix.is_empty() => format!("{}:{}", ns.prefix, self.name),
            _ => self.name.clone(),
        }
    }

    ////////////////////////////////////////////////////////////////
    // Name Modification
    ////////////////////////////////////////////////////////////////

    /// Check is this element defines a namespace for the specified uri.  If we find one,
    /// then return an XNs instance for it, otherwise return `None`.  An attribute with that
    /// value which is not an `xmlns` declaration is an error, as in the original.
    pub fn find_ns(&self, uri: &str) -> Result<Option<Arc<XNs>>, XException> {
        if let Some(ns) = &self.ns {
            if ns.uri == uri {
                return Ok(Some(ns.clone()));
            }
        }
        for a in &self.attr {
            if a.value == uri {
                let prefix = if a.name == "xmlns" {
                    ""
                } else if let Some(p) = a.name.strip_prefix("xmlns:") {
                    p
                } else {
                    return Err(XException::new(format!("Invalid xmlns: {}", a.name), Some(self.location())));
                };
                return Ok(Some(Arc::new(XNs::new(prefix, uri))));
            }
        }
        Ok(None)
    }

    /// Resolve the specified prefix into a XNs if it is defined by this element.
    ///
    /// The original also searches the ancestors (first); an owned tree has no parent
    /// pointers, so callers walk down from the root and ask each element on the path.
    pub fn resolve_ns_prefix(&self, prefix: &str) -> Option<XNs> {
        for a in &self.attr {
            if let Some(p) = a.name.strip_prefix("xmlns:") {
                if p == prefix {
                    return Some(XNs::new(prefix, &a.value));
                }
            }
        }
        None
    }

    /// Set this element's namespace.
    pub fn set_ns(&mut self, ns: Option<Arc<XNs>>) {
        self.ns = ns;
    }

    /// Set this element's local name.
    pub fn set_name(&mut self, name: &str) {
        self.name = name.to_string();
    }

    /// Define the default namespace for this element and add the "xmlns" attribute.  Return
    /// the XNs instance used to identify the namespace.  Note this does not put this XElem
    /// in the namespace unless set_ns() is called.
    pub fn define_default_ns(&mut self, uri: &str) -> Arc<XNs> {
        self.define_ns("", uri)
    }

    /// Define the a new namespace for this element and add the "xmlns:<prefix>" attribute.
    /// Return the XNs instance used to identify the namespace.  Note this does not put this
    /// XElem in the namespace unless set_ns() is called.
    pub fn define_ns(&mut self, prefix: &str, uri: &str) -> Arc<XNs> {
        self.define_ns_obj(Arc::new(XNs::new(prefix, uri)))
    }

    /// Define a namespace for this element by adding the "xmlns:<prefix>" attribute.
    /// Return the ns instance passed as the parameter.  Note this does not put this XElem
    /// in the namespace unless set_ns() is called.
    pub fn define_ns_obj(&mut self, ns: Arc<XNs>) -> Arc<XNs> {
        let name = if ns.prefix.is_empty() { "xmlns".to_string() } else { format!("xmlns:{}", ns.prefix) };
        self.set_attr(&name, &ns.uri);
        ns
    }

    ////////////////////////////////////////////////////////////////
    // Attribute Access
    ////////////////////////////////////////////////////////////////

    /// Get the number of attributes in this element.
    pub fn attr_size(&self) -> usize {
        self.attr.len()
    }

    /// The attributes, in document order.
    pub fn attrs(&self) -> &[XAttr] {
        &self.attr
    }

    /// Get the attribute namespace for the specified index.  Return `None` if no namespace
    /// is defined for the attribute.  Panics if `index >= attr_size()`.
    pub fn attr_ns(&self, index: usize) -> Option<&Arc<XNs>> {
        self.attr[index].ns.as_ref()
    }

    /// Get the attribute name for the specified index.  Panics if `index >= attr_size()`.
    pub fn attr_name(&self, index: usize) -> &str {
        &self.attr[index].name
    }

    /// Get the attribute value for the specified index.  Panics if `index >= attr_size()`.
    pub fn attr_value(&self, index: usize) -> &str {
        &self.attr[index].value
    }

    /// Get the index of the first attribute with the specified namespace and local name.
    pub fn attr_index_ns(&self, ns: Option<&XNs>, name: &str) -> Option<usize> {
        self.attr.iter().position(|a| a.name == name && XNs::equals(ns, a.ns.as_deref()))
    }

    /// Get the index of the first attribute with the specified name not in an explicit
    /// namespace.
    pub fn attr_index(&self, name: &str) -> Option<usize> {
        self.attr.iter().position(|a| a.name == name && a.ns.is_none())
    }

    fn missing_attr(&self, name: &str) -> XException {
        XException::new(format!("Missing attr '{}'", name), Some(self.location()))
    }

    /// Get an attribute by the specified namespace and local name.  If not found then
    /// return an XException.  Note that the specific prefixes "xml" and "xmlns" are always
    /// combined into the name.
    pub fn get_ns(&self, ns: Option<&XNs>, name: &str) -> Result<&str, XException> {
        self.get_ns_opt(ns, name).ok_or_else(|| self.missing_attr(name))
    }

    /// Get an attribute by the specified namespace and local name, `None` if not found.
    pub fn get_ns_opt(&self, ns: Option<&XNs>, name: &str) -> Option<&str> {
        self.attr_index_ns(ns, name).map(|i| self.attr[i].value.as_str())
    }

    /// Get an attribute by the specified name not in an explicit namespace.  If not found
    /// then return an XException `Missing attr '<name>'`.
    pub fn get(&self, name: &str) -> Result<&str, XException> {
        self.get_opt(name).ok_or_else(|| self.missing_attr(name))
    }

    /// Get an attribute by the specified name, `None` if not found (the original's
    /// `get(name, null)`).
    pub fn get_opt(&self, name: &str) -> Option<&str> {
        self.attr_index(name).map(|i| self.attr[i].value.as_str())
    }

    /// Get an attribute by the specified name.  If not found then return the given def
    /// value.
    pub fn get_or<'a>(&'a self, name: &str, def: &'a str) -> &'a str {
        self.get_opt(name).unwrap_or(def)
    }

    fn invalid(&self, what: &str, name: &str, v: &str) -> XException {
        XException::new(format!("Invalid {} attr {}='{}'", what, name, v), Some(self.location()))
    }

    fn parse_bool(&self, name: &str, v: &str) -> Result<bool, XException> {
        match v {
            "true" => Ok(true),
            "false" => Ok(false),
            _ => Err(self.invalid("boolean", name, v)),
        }
    }

    /// Get a boolean attribute by the specified name.  If not found or if the value is
    /// neither "true" nor "false" then return an XException.
    pub fn getb(&self, name: &str) -> Result<bool, XException> {
        self.parse_bool(name, self.get(name)?)
    }

    /// Get a boolean attribute by the specified name.  If not found then return the given
    /// def value.  If the value cannot be parsed as "true" or "false" then return an
    /// XException.
    pub fn getb_or(&self, name: &str, def: bool) -> Result<bool, XException> {
        match self.get_opt(name) {
            None => Ok(def),
            Some(v) => self.parse_bool(name, v),
        }
    }

    /// Get an int attribute by the specified name.  If not found or not parseable
    /// (`Integer.parseInt`) then return an XException.
    pub fn geti(&self, name: &str) -> Result<i32, XException> {
        let v = self.get(name)?;
        java::parse_int(v).map_err(|_| self.invalid("int", name, v))
    }

    /// Get an int attribute by the specified name.  If not found then return the given def
    /// value.  If the value cannot be parsed then return an XException.
    pub fn geti_or(&self, name: &str, def: i32) -> Result<i32, XException> {
        match self.get_opt(name) {
            None => Ok(def),
            Some(v) => java::parse_int(v).map_err(|_| self.invalid("int", name, v)),
        }
    }

    /// Get a long attribute by the specified name.  If not found or not parseable then
    /// return an XException.
    pub fn getl(&self, name: &str) -> Result<i64, XException> {
        let v = self.get(name)?;
        java::parse_long(v).map_err(|_| self.invalid("long", name, v))
    }

    /// Get a long attribute by the specified name.  If not found then return the given def
    /// value.  If the value cannot be parsed then return an XException.
    pub fn getl_or(&self, name: &str, def: i64) -> Result<i64, XException> {
        match self.get_opt(name) {
            None => Ok(def),
            Some(v) => java::parse_long(v).map_err(|_| self.invalid("long", name, v)),
        }
    }

    /// Get a float attribute by the specified name (`Float.parseFloat`).  If not found or
    /// not parseable then return an XException.
    pub fn getf(&self, name: &str) -> Result<f32, XException> {
        let v = self.get(name)?;
        java::parse_float(v).map_err(|_| self.invalid("float", name, v))
    }

    /// Get a float attribute by the specified name.  If not found then return the given
    /// def value.  If the value cannot be parsed then return an XException.
    pub fn getf_or(&self, name: &str, def: f32) -> Result<f32, XException> {
        match self.get_opt(name) {
            None => Ok(def),
            Some(v) => java::parse_float(v).map_err(|_| self.invalid("float", name, v)),
        }
    }

    /// Get a double attribute by the specified name (`Double.parseDouble`).  If not found
    /// or not parseable then return an XException.
    pub fn getd(&self, name: &str) -> Result<f64, XException> {
        let v = self.get(name)?;
        java::parse_double(v).map_err(|_| self.invalid("double", name, v))
    }

    /// Get a double attribute by the specified name.  If not found then return the given
    /// def value.  If the value cannot be parsed then return an XException.
    pub fn getd_or(&self, name: &str, def: f64) -> Result<f64, XException> {
        match self.get_opt(name) {
            None => Ok(def),
            Some(v) => java::parse_double(v).map_err(|_| self.invalid("double", name, v)),
        }
    }

    /// Get a version attribute by the specified name.  If not found or not parseable then
    /// return an XException.
    pub fn get_version(&self, name: &str) -> Result<Version, XException> {
        let v = self.get(name)?;
        Version::parse(v).map_err(|_| self.invalid("version", name, v))
    }

    /// Get a version attribute by the specified name, `None` if not found (the original's
    /// `getVersion(name, null)`).  If the value cannot be parsed then return an XException.
    pub fn get_version_opt(&self, name: &str) -> Result<Option<Version>, XException> {
        match self.get_opt(name) {
            None => Ok(None),
            Some(v) => Version::parse(v).map(Some).map_err(|_| self.invalid("version", name, v)),
        }
    }

    /// Get a version attribute by the specified name.  If not found then return def.  If
    /// the value cannot be parsed then return an XException.
    pub fn get_version_or(&self, name: &str, def: Version) -> Result<Version, XException> {
        Ok(self.get_version_opt(name)?.unwrap_or(def))
    }

    /// Get a abstime attribute by the specified name.  If not found or not parseable then
    /// return an XException.
    pub fn get_abstime(&self, name: &str) -> Result<Abstime, XException> {
        let v = self.get(name)?;
        Abstime::parse(v).map_err(|_| self.invalid("abstime", name, v))
    }

    /// Get a abstime attribute by the specified name, `None` if not found (the original's
    /// `getAbstime(name, null)`).  If the value cannot be parsed then return an XException.
    pub fn get_abstime_opt(&self, name: &str) -> Result<Option<Abstime>, XException> {
        match self.get_opt(name) {
            None => Ok(None),
            Some(v) => Abstime::parse(v).map(Some).map_err(|_| self.invalid("abstime", name, v)),
        }
    }

    /// Get a abstime attribute by the specified name.  If not found then return def.  If
    /// the value cannot be parsed then return an XException.
    pub fn get_abstime_or(&self, name: &str, def: Abstime) -> Result<Abstime, XException> {
        Ok(self.get_abstime_opt(name)?.unwrap_or(def))
    }

    ////////////////////////////////////////////////////////////////
    // Attribute Modification
    ////////////////////////////////////////////////////////////////

    /// Set the attribute value for the first attribute found with the specified namespace
    /// and local name.  If no attribute is found with the name then add it.
    pub fn set_attr_ns(&mut self, ns: Option<Arc<XNs>>, name: &str, value: &str) {
        match self.attr_index_ns(ns.as_deref(), name) {
            Some(i) => self.attr[i].value = value.to_string(),
            None => {
                self.add_attr_ns(ns, name, value);
            }
        }
    }

    /// Set the attribute value for the first attribute found with the specified name.  If
    /// no attribute is found with the name then add it.
    pub fn set_attr(&mut self, name: &str, value: &str) {
        match self.attr_index(name) {
            Some(i) => self.attr[i].value = value.to_string(),
            None => {
                self.add_attr(name, value);
            }
        }
    }

    /// Set the attribute value at the specified index.  Panics if `index >= attr_size()`.
    pub fn set_attr_at(&mut self, index: usize, value: &str) {
        self.attr[index].value = value.to_string();
    }

    /// Add the specified attribute name value pair using the null namespace (no check for
    /// an existing attribute of that name).  Returns this.
    pub fn add_attr(&mut self, name: &str, value: &str) -> &mut Self {
        self.add_attr_ns(None, name, value)
    }

    /// Add the specified attribute name value pair.  Returns this.
    pub fn add_attr_ns(&mut self, ns: Option<Arc<XNs>>, name: &str, value: &str) -> &mut Self {
        self.attr.push(XAttr { name: name.to_string(), ns, value: value.to_string() });
        self
    }

    /// Remove the first attribute with the specified namespace and local name.
    pub fn remove_attr_ns(&mut self, ns: Option<&XNs>, name: &str) {
        if let Some(i) = self.attr_index_ns(ns, name) {
            self.attr.remove(i);
        }
    }

    /// Remove the first attribute with the specified name in the null namespace.
    pub fn remove_attr(&mut self, name: &str) {
        if let Some(i) = self.attr_index(name) {
            self.attr.remove(i);
        }
    }

    /// Remove the attribute at the specified index.  Panics if `index >= attr_size()`.
    pub fn remove_attr_at(&mut self, index: usize) {
        self.attr.remove(index);
    }

    /// Clear the attribute list to a count of 0.
    pub fn clear_attr(&mut self) {
        self.attr.clear();
    }

    ////////////////////////////////////////////////////////////////
    // Content
    ////////////////////////////////////////////////////////////////

    /// Get the number of XContent children of this element.
    pub fn content_size(&self) -> usize {
        self.content.len()
    }

    /// Get the XContent child at the specified index.  Panics if
    /// `index >= content_size()`.
    pub fn content(&self, index: usize) -> &XContent {
        &self.content[index]
    }

    /// Get the XContent child at the specified index, mutably.
    pub fn content_mut(&mut self, index: usize) -> &mut XContent {
        &mut self.content[index]
    }

    /// Get the XContent children of this element.
    pub fn contents(&self) -> &[XContent] {
        &self.content
    }

    /// Get the index of the specified content instance (the very same object, not an equal
    /// one), `None` if it is not a child of this element.
    pub fn content_index(&self, child: &XContent) -> Option<usize> {
        self.content.iter().position(|c| std::ptr::eq(c, child))
    }

    ////////////////////////////////////////////////////////////////
    // Elem Content
    ////////////////////////////////////////////////////////////////

    /// Get the XContent at the specified index as a XElem, `None` if it is text.  Panics
    /// if `index >= content_size()`.
    pub fn elem_at(&self, index: usize) -> Option<&XElem> {
        self.content[index].as_elem()
    }

    /// Get the XElem children of this element.
    pub fn elems(&self) -> Vec<&XElem> {
        self.content.iter().filter_map(|c| c.as_elem()).collect()
    }

    /// Get the XElem children of this element, mutably.
    pub fn elems_mut(&mut self) -> Vec<&mut XElem> {
        self.content.iter_mut().filter_map(|c| c.as_elem_mut()).collect()
    }

    /// Get all the children elements in the specified namespace and with the specified
    /// local name.
    pub fn elems_ns_named(&self, ns: Option<&XNs>, name: &str) -> Vec<&XElem> {
        self.content.iter().filter_map(|c| c.as_elem()).filter(|kid| XNs::equals(ns, kid.ns.as_deref()) && kid.name == name).collect()
    }

    /// Get all the children elements in the specified namespace.
    pub fn elems_ns(&self, ns: Option<&XNs>) -> Vec<&XElem> {
        self.content.iter().filter_map(|c| c.as_elem()).filter(|kid| XNs::equals(ns, kid.ns.as_deref())).collect()
    }

    /// Get all the children elements with the specified local name regardless of namespace.
    pub fn elems_named(&self, name: &str) -> Vec<&XElem> {
        self.content.iter().filter_map(|c| c.as_elem()).filter(|kid| kid.name == name).collect()
    }

    /// Get the first child element in the specified namespace and with the specified local
    /// name.
    pub fn elem_ns(&self, ns: Option<&XNs>, name: &str) -> Option<&XElem> {
        self.content.iter().filter_map(|c| c.as_elem()).find(|kid| XNs::equals(ns, kid.ns.as_deref()) && kid.name == name)
    }

    /// Get the first child element the specified local name regardless of namespace.
    pub fn elem(&self, name: &str) -> Option<&XElem> {
        self.content.iter().filter_map(|c| c.as_elem()).find(|kid| kid.name == name)
    }

    /// Get the first child element the specified local name regardless of namespace,
    /// mutably.
    pub fn elem_mut(&mut self, name: &str) -> Option<&mut XElem> {
        self.content.iter_mut().filter_map(|c| c.as_elem_mut()).find(|kid| kid.name == name)
    }

    /// Get the first child element the specified local name regardless of namespace.  If
    /// not found return an XException `Missing element <name>`.
    pub fn elem_required(&self, name: &str) -> Result<&XElem, XException> {
        self.elem(name).ok_or_else(|| XException::new(format!("Missing element <{}>", name), Some(self.location())))
    }

    ////////////////////////////////////////////////////////////////
    // Text Content
    ////////////////////////////////////////////////////////////////

    /// Creates and adds a text descendent.  Returns this.
    pub fn add_text(&mut self, txt: &str) -> &mut Self {
        self.add_content(XText::new(txt))
    }

    /// If the first content child is a XText instance, then return it.
    pub fn text(&self) -> Option<&XText> {
        self.content.first().and_then(|c| c.as_text())
    }

    /// Get the XContent at the specified index as a XText, `None` if it is an element.
    /// Panics if `index >= content_size()`.
    pub fn text_at(&self, index: usize) -> Option<&XText> {
        self.content[index].as_text()
    }

    /// If the first content child is a XText instance, then return its string.
    pub fn string(&self) -> Option<&str> {
        self.text().map(|t| t.string())
    }

    ////////////////////////////////////////////////////////////////
    // Content Modification
    ////////////////////////////////////////////////////////////////

    /// Add the specified content to the end of the content list.  Returns this.
    pub fn add_content(&mut self, child: impl Into<XContent>) -> &mut Self {
        self.content.push(child.into());
        self
    }

    /// Insert the content instance as a child of this element at the specified index.
    /// Returns this.  Panics if `index > content_size()`.
    pub fn add_content_at(&mut self, index: usize, child: impl Into<XContent>) -> &mut Self {
        self.content.insert(index, child.into());
        self
    }

    /// Replace the content instance at the specified index with the new content child and
    /// return the old one.  Panics if `index >= content_size()`.
    pub fn replace_content(&mut self, index: usize, child: impl Into<XContent>) -> XContent {
        std::mem::replace(&mut self.content[index], child.into())
    }

    /// Remove and return the content child at the specified index.  Panics if
    /// `index >= content_size()`.
    pub fn remove_content_at(&mut self, index: usize) -> XContent {
        self.content.remove(index)
    }

    /// Set content count to 0.
    pub fn clear_content(&mut self) {
        self.content.clear();
    }

    ////////////////////////////////////////////////////////////////
    // Formatting
    ////////////////////////////////////////////////////////////////

    /// Dump to standard out.
    pub fn dump(&self) {
        let stdout = std::io::stdout();
        let mut out = XWriter::new(stdout.lock());
        self.write_indent(&mut out, 0);
        let _ = out.flush();
    }

    /// Write to the specified File.
    pub fn write_file(&self, file: &Path) -> Result<(), XException> {
        let mut out = XWriter::to_file(file)?;
        self.write(&mut out);
        out.close()
    }

    /// The text [`XElem::write`] produces.
    pub fn write_to_string(&self) -> String {
        let mut bytes = Vec::new();
        {
            let mut out = XWriter::new(&mut bytes);
            self.write(&mut out);
            // writing into a Vec cannot fail
            let _ = out.close();
        }
        String::from_utf8_lossy(&bytes).into_owned()
    }

    /// Write to the specified XWriter stream with indent of 0.
    pub fn write(&self, out: &mut XWriter<'_>) {
        self.write_indent(out, 0);
    }

    /// Write to the specified XWriter stream.
    pub fn write_indent(&self, out: &mut XWriter<'_>, indent: i32) {
        out.indent(indent);
        out.w('<');
        if let Some(ns) = &self.ns {
            if !ns.prefix.is_empty() {
                out.w(ns.prefix.as_str()).w(':');
            }
        }
        out.w(self.name.as_str());

        for a in &self.attr {
            out.w(' ');
            if let Some(ns) = &a.ns {
                out.w(ns.prefix.as_str()).w(':');
            }
            out.w(a.name.as_str()).w('=').w('"').safe(&a.value, true).w('"');
        }

        if self.content.is_empty() {
            out.w('/').w('>').nl();
            return;
        }

        if let [XContent::Text(t)] = self.content.as_slice() {
            out.w('>');
            t.write(out);
        } else {
            out.w('>').nl();
            for c in &self.content {
                match c {
                    XContent::Elem(e) => e.write_indent(out, indent + 1),
                    XContent::Text(t) => t.write(out),
                }
            }
            out.indent(indent);
        }

        out.w('<').w('/');
        if let Some(ns) = &self.ns {
            if !ns.prefix.is_empty() {
                out.w(ns.prefix.as_str()).w(':');
            }
        }
        out.w(self.name.as_str());
        out.w('>').nl();
    }

    ////////////////////////////////////////////////////////////////
    // Misc
    ////////////////////////////////////////////////////////////////

    /// Get the location (file name and line) this element was parsed from.
    pub fn location(&self) -> XLocation {
        XLocation::with_line(self.filename.as_deref(), self.line)
    }

    /// The name of the file this element was parsed from, if any.
    pub fn filename(&self) -> Option<&str> {
        self.filename.as_deref()
    }

    /// Get the line number of this element in the document or 0 if unknown.
    pub fn line(&self) -> i32 {
        self.line
    }

    /// Make a new cloned copy of this XElem instance (a deep copy).
    pub fn copy(&self) -> XElem {
        self.clone()
    }
}

impl fmt::Display for XElem {
    /// To string returns the start tag, attribute values in single quotes and unescaped.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<")?;
        if let Some(ns) = &self.ns {
            if !ns.prefix.is_empty() {
                write!(f, "{}:", ns.prefix)?;
            }
        }
        f.write_str(&self.name)?;
        for a in &self.attr {
            f.write_str(" ")?;
            if let Some(ns) = &a.ns {
                write!(f, "{}:", ns.prefix)?;
            }
            write!(f, "{}='{}'", a.name, a.value)?;
        }
        f.write_str(">")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_namespaces() {
        let mut e = XElem::with_new_ns("s", "http://sedona/", "app");
        assert_eq!(e.name(), "app");
        assert_eq!(e.prefix(), Some("s"));
        assert_eq!(e.uri(), Some("http://sedona/"));
        assert_eq!(e.qname(), "s:app");
        assert_eq!(e.get("xmlns:s").unwrap(), "http://sedona/");
        assert_eq!(e.to_string(), "<s:app xmlns:s='http://sedona/'>");
        let d = e.define_default_ns("http://default/");
        assert!(d.is_default());
        assert_eq!(e.find_ns("http://default/").unwrap().unwrap().prefix(), "");
        assert_eq!(e.find_ns("http://sedona/").unwrap().unwrap().prefix(), "s");
        assert!(e.find_ns("http://nope/").unwrap().is_none());
        assert_eq!(e.resolve_ns_prefix("s").unwrap().uri(), "http://sedona/");
        assert!(e.resolve_ns_prefix("t").is_none());
        e.add_attr("other", "http://other/");
        assert_eq!(e.find_ns("http://other/").unwrap_err().msg, "Invalid xmlns: other");
        e.set_ns(Some(d));
        assert_eq!(e.qname(), "app");
        e.set_name("x");
        e.set_ns(None);
        assert_eq!((e.qname().as_str(), e.prefix(), e.uri()), ("x", None, None));
        assert_eq!(XElem::default().name(), "unnamed");
    }

    #[test]
    fn attributes() {
        let mut e = XElem::new("e");
        e.add_attr("a", "1").add_attr("b", "true").add_attr("c", "x");
        assert_eq!(e.attr_size(), 3);
        assert_eq!((e.attr_name(1), e.attr_value(1)), ("b", "true"));
        assert!(e.attr_ns(1).is_none());
        assert_eq!(e.attr_index("c"), Some(2));
        assert_eq!(e.attr_index("z"), None);
        assert_eq!(e.get("a").unwrap(), "1");
        assert_eq!(e.get_opt("z"), None);
        assert_eq!(e.get_or("z", "def"), "def");
        let err = e.get("z").unwrap_err();
        assert_eq!((err.msg.as_str(), err.location.unwrap().to_string().as_str()), ("Missing attr 'z'", "Unknown"));
        e.set_attr("a", "2");
        e.set_attr("d", "4");
        e.set_attr_at(2, "y");
        assert_eq!(e.to_string(), "<e a='2' b='true' c='y' d='4'>");
        e.remove_attr("b");
        e.remove_attr("nope");
        e.remove_attr_at(0);
        assert_eq!(e.to_string(), "<e c='y' d='4'>");
        e.clear_attr();
        assert_eq!(e.attr_size(), 0);

        let ns = Arc::new(XNs::new("n", "http://n/"));
        e.add_attr_ns(Some(ns.clone()), "a", "in-ns");
        e.add_attr("a", "plain");
        assert_eq!(e.get("a").unwrap(), "plain");
        assert_eq!(e.get_ns(Some(&ns), "a").unwrap(), "in-ns");
        assert_eq!(e.get_ns(None, "a").unwrap(), "plain");
        assert_eq!(e.get_ns_opt(Some(&XNs::new("other", "http://n/")), "a"), Some("in-ns"));
        e.set_attr_ns(Some(ns.clone()), "a", "changed");
        e.set_attr_ns(Some(ns.clone()), "b", "new");
        assert_eq!(e.to_string(), "<e n:a='changed' a='plain' n:b='new'>");
        e.remove_attr_ns(Some(&ns), "a");
        assert_eq!(e.attr_index_ns(Some(&ns), "b"), Some(1));
        assert_eq!(e.attrs().len(), 2);
    }

    #[test]
    fn typed_getters() {
        let mut e = XElem::new("e");
        e.add_attr("t", "true").add_attr("f", "false").add_attr("i", "-42").add_attr("l", "123456789012").add_attr("x", "1.5").add_attr("bad", "nope").add_attr("v", "1.2.3").add_attr("time", "2000-02-29T12:34:56.789Z");
        assert!(e.getb("t").unwrap());
        assert!(!e.getb("f").unwrap());
        assert!(e.getb_or("zz", true).unwrap());
        assert_eq!(e.getb("bad").unwrap_err().msg, "Invalid boolean attr bad='nope'");
        assert_eq!(e.getb_or("bad", true).unwrap_err().msg, "Invalid boolean attr bad='nope'");
        assert_eq!(e.getb("zz").unwrap_err().msg, "Missing attr 'zz'");
        assert_eq!(e.geti("i").unwrap(), -42);
        assert_eq!(e.geti_or("zz", 7).unwrap(), 7);
        assert_eq!(e.geti("l").unwrap_err().msg, "Invalid int attr l='123456789012'");
        assert_eq!(e.geti_or("bad", 1).unwrap_err().msg, "Invalid int attr bad='nope'");
        assert_eq!(e.getl("l").unwrap(), 123456789012);
        assert_eq!(e.getl_or("zz", 9).unwrap(), 9);
        assert_eq!(e.getl("bad").unwrap_err().msg, "Invalid long attr bad='nope'");
        assert_eq!(e.getf("x").unwrap(), 1.5);
        assert_eq!(e.getf("i").unwrap(), -42.0);
        assert_eq!(e.getf_or("zz", 2.5).unwrap(), 2.5);
        assert_eq!(e.getf("bad").unwrap_err().msg, "Invalid float attr bad='nope'");
        assert_eq!(e.getd("x").unwrap(), 1.5);
        assert_eq!(e.getd_or("zz", 2.5).unwrap(), 2.5);
        assert_eq!(e.getd_or("bad", 0.0).unwrap_err().msg, "Invalid double attr bad='nope'");
        assert_eq!(e.get_version("v").unwrap().to_string(), "1.2.3");
        assert_eq!(e.get_version_opt("zz").unwrap(), None);
        assert_eq!(e.get_version_or("zz", Version::null()).unwrap(), Version::null());
        assert_eq!(e.get_version("bad").unwrap_err().msg, "Invalid version attr bad='nope'");
        assert_eq!(e.get_abstime("time").unwrap().get_millis(), 951_827_696_789);
        assert_eq!(e.get_abstime_opt("zz").unwrap(), None);
        assert_eq!(e.get_abstime_or("zz", Abstime::make(5)).unwrap().get_millis(), 5);
        assert_eq!(e.get_abstime("bad").unwrap_err().msg, "Invalid abstime attr bad='nope'");
    }

    #[test]
    fn content() {
        let mut root = XElem::new("root");
        assert_eq!(root.text(), None);
        assert_eq!(root.string(), None);
        let mut a = XElem::new("a");
        a.add_text("hello");
        root.add_content(a).add_content(XElem::new("b")).add_text("tail").add_content(XElem::new("a"));
        assert_eq!(root.content_size(), 4);
        assert_eq!(root.elems().len(), 3);
        assert_eq!(root.elems_named("a").len(), 2);
        assert_eq!(root.elems_ns(None).len(), 3);
        assert_eq!(root.elems_ns_named(None, "b").len(), 1);
        assert_eq!(root.elems_ns(Some(&XNs::new("x", "u"))).len(), 0);
        assert_eq!(root.elem("a").unwrap().string(), Some("hello"));
        assert_eq!(root.elem_ns(None, "b").unwrap().name(), "b");
        assert!(root.elem("zz").is_none());
        assert_eq!(root.elem_required("zz").unwrap_err().msg, "Missing element <zz>");
        assert_eq!(root.elem_required("b").unwrap().name(), "b");
        assert!(root.elem_at(0).is_some() && root.elem_at(2).is_none());
        assert_eq!(root.text_at(2).unwrap().string(), "tail");
        assert_eq!(root.content_index(root.content(2)), Some(2));
        assert_eq!(root.content_index(&XContent::Text(XText::new("tail"))), None);
        assert_eq!(root.contents().len(), 4);

        root.elem_mut("b").unwrap().add_attr("k", "v");
        root.add_content_at(0, XText::new("head"));
        assert_eq!(root.text().unwrap().string(), "head");
        let old = root.replace_content(0, XElem::new("first"));
        assert_eq!(old.as_text().unwrap().string(), "head");
        assert!(root.remove_content_at(3).is_text());
        assert_eq!(root.elems().iter().map(|e| e.name()).collect::<Vec<_>>(), vec!["first", "a", "b", "a"]);
        for e in root.elems_mut() {
            e.set_name("x");
        }
        assert_eq!(root.elems_named("x").len(), 4);
        root.content_mut(0).as_elem_mut().unwrap().set_name("y");
        root.clear_content();
        assert_eq!(root.content_size(), 0);
    }

    #[test]
    fn writing() {
        let mut root = XElem::new("root");
        root.add_attr("a", "1 < 2").add_attr("q", "say \"hi\"\n");
        assert_eq!(root.write_to_string(), "<root a=\"1 &lt; 2\" q=\"say &#x22;hi&#x22;&#xa;\"/>\n");

        let mut kid = XElem::new("kid");
        kid.add_text("a & b\n");
        let mut deep = XElem::new("deep");
        deep.add_content(XElem::new("leaf"));
        root.clear_attr();
        root.add_content(kid).add_content(deep).add_content(XText::new_cdata("x<y"));
        assert_eq!(
            root.write_to_string(),
            "<root>\n <kid>a &amp; b\n</kid>\n <deep>\n  <leaf/>\n </deep>\n<![CDATA[x<y]]></root>\n"
        );

        let mut ns = XElem::with_new_ns("p", "http://p/", "e");
        let pns = ns.ns().unwrap().clone();
        ns.add_attr_ns(Some(pns.clone()), "at", "v");
        ns.add_content(XElem::with_ns(Some(pns), "kid"));
        assert_eq!(ns.write_to_string(), "<p:e xmlns:p=\"http://p/\" p:at=\"v\">\n <p:kid/>\n</p:e>\n");

        let mut out_bytes = Vec::new();
        {
            let mut out = XWriter::new(&mut out_bytes);
            XElem::new("in").write_indent(&mut out, 3);
            XContent::from(XElem::new("c")).write(&mut out);
            out.close().unwrap();
        }
        assert_eq!(out_bytes, b"   <in/>\n<c/>\n");

        let path = std::env::temp_dir().join(format!("sedona-xelem-test-{}.xml", std::process::id()));
        XElem::new("f").write_file(&path).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "<f/>\n");
        std::fs::remove_file(&path).unwrap();
        let c = root.copy();
        assert_eq!(c, root);
        assert_eq!((c.line(), c.filename()), (0, None));
    }
}
