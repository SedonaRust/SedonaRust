//! Port of `sedona.offline.OfflineApp`.
//!
//! The original's `OfflineApp` extends `OfflineComponent`; here it owns every component
//! it ever mounted in an arena (see the [module documentation](super)).  A removed
//! component stays in the arena, unmounted, so a handle to it keeps working the way a
//! Java reference to a removed component does.

use super::offline_component::{CompRef, Decoded, OfflineComponent};
use super::offline_link::OfflineLink;
use super::{null_pointer, null_pointer_msg, out_of_memory, OfflineError, Result};
use crate::buf::Buf;
use crate::component::{Component, ComponentBase, MAX_CHILDREN};
use crate::link::Link;
use crate::manifest::ManifestDb;
use crate::schema::Schema;
use crate::util::Exception;
use crate::xml::{XElem, XException, XParser, XWriter};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::Path;

/// OfflineApp models a complete Sedona application for working offline and handles
/// encoding and decoding from the standard XML and binary formats.
#[derive(Debug, Clone)]
pub struct OfflineApp {
    pub schema: Schema,
    /// Every component this app created or mounted; the app itself is at index 0.
    arena: Vec<OfflineComponent>,
    /// Indexed by component id.
    lookup: Vec<Option<CompRef>>,
    links: Vec<OfflineLink>,
    last_id: i32,
}

const ROOT: CompRef = CompRef(0);

impl OfflineApp {
    ////////////////////////////////////////////////////////////////
    // Constructor
    ////////////////////////////////////////////////////////////////

    /// `new OfflineApp(schema)`.  The schema must have a `sys::App` type (the original
    /// fails with a `NullPointerException` otherwise).
    pub fn new(schema: Schema) -> crate::util::Result<OfflineApp> {
        let type_ = schema.type_named("sys::App")?.ok_or_else(null_pointer)?;
        let mut root = OfflineComponent::new(type_);
        root.id = 0;
        root.name = Some("app".to_string());
        root.mounted = true;
        let mut lookup = vec![None; 256];
        lookup[0] = Some(ROOT);
        Ok(OfflineApp { schema, arena: vec![root], lookup, links: Vec::new(), last_id: 0 })
    }

    ////////////////////////////////////////////////////////////////
    // Arena
    ////////////////////////////////////////////////////////////////

    /// The app's own component (id 0, type `sys::App`).
    pub fn root(&self) -> CompRef {
        ROOT
    }

    /// The component behind a handle this app handed out.
    ///
    /// # Panics
    ///
    /// If the handle was not handed out by this app.
    pub fn comp(&self, c: CompRef) -> &OfflineComponent {
        &self.arena[c.0]
    }

    /// The component behind a handle this app handed out, mutably.  Use
    /// [`OfflineApp::rename`] to rename it.
    ///
    /// # Panics
    ///
    /// If the handle was not handed out by this app.
    pub fn comp_mut(&mut self, c: CompRef) -> &mut OfflineComponent {
        &mut self.arena[c.0]
    }

    pub(crate) fn arena_len(&self) -> usize {
        self.arena.len()
    }

    pub(crate) fn alloc(&mut self, comp: OfflineComponent) -> CompRef {
        self.arena.push(comp);
        CompRef(self.arena.len() - 1)
    }

    ////////////////////////////////////////////////////////////////
    // Id Management
    ////////////////////////////////////////////////////////////////

    /// Lookup a component by its id.
    pub fn lookup(&self, id: i32) -> Option<CompRef> {
        if id < 0 || id as usize >= self.lookup.len() {
            return None;
        }
        self.lookup[id as usize]
    }

    /// Lookup a component by path.
    pub fn lookup_path(&self, path: &str) -> Option<CompRef> {
        let mut p = ROOT;
        // StringTokenizer(path, "/") skips empty tokens
        for name in path.split('/').filter(|s| !s.is_empty()) {
            p = self.child(p, name)?;
        }
        Some(p)
    }

    /// Get the max component id used by the application.
    pub fn max_id(&self) -> i32 {
        for i in (0..self.lookup.len()).rev() {
            if self.lookup[i].is_some() {
                return i as i32;
            }
        }
        0
    }

    /// Generate a new unique id.
    fn generate_id(&mut self) -> i32 {
        for i in self.last_id.max(0) as usize..self.lookup.len() {
            if self.lookup[i].is_none() {
                self.last_id = i as i32;
                return self.last_id;
            }
        }
        self.last_id = self.lookup.len() as i32;
        self.last_id
    }

    /// Recursively assign an id to any component which doesn't have one yet.
    pub fn assign_ids(&mut self) {
        self.assign_ids_from(ROOT);
        self.refresh_links();
    }

    fn assign_ids_from(&mut self, root: CompRef) {
        // iterative pre-order walk; a tree decoded from XML has no cycles
        let mut stack = vec![root];
        while let Some(c) = stack.pop() {
            if self.comp(c).id < 0 {
                let id = self.generate_id();
                self.comp_mut(c).id = id;
                // cannot fail: a generated id is at most the table's length, and the table
                // grows to at least that plus 32
                let _ = self.add_to_lookup_table(c);
            }
            let kids = self.children(c);
            stack.extend(kids.into_iter().rev());
        }
    }

    /// Add to the lookup table, resize if necessary.
    fn add_to_lookup_table(&mut self, c: CompRef) -> crate::util::Result<()> {
        let id = self.comp(c).id;
        self.grow_lookup_table(id)?;
        self.lookup[id as usize] = Some(c);
        Ok(())
    }

    /// The resize of `addToLookupTable`, in Java `int` arithmetic:
    /// `new OfflineComponent[Math.max(lookup.length*2, c.id+32)]` when `c.id >= lookup.length`,
    /// then `lookup[c.id]`.  For an id near `Integer.MAX_VALUE`, `c.id+32` wraps negative, the
    /// table only doubles, and the store throws `ArrayIndexOutOfBoundsException` (the table
    /// stays doubled, as in the original).
    fn grow_lookup_table(&mut self, id: i32) -> crate::util::Result<()> {
        let len = self.lookup.len() as i32;
        if id >= len {
            let new_len = len.wrapping_mul(2).max(id.wrapping_add(32));
            if new_len < 0 {
                return Err(Exception::new("java.lang.NegativeArraySizeException", new_len.to_string()));
            }
            self.lookup.resize(new_len as usize, None);
        }
        if id < 0 || id as usize >= self.lookup.len() {
            return Err(Exception::new(
                "java.lang.ArrayIndexOutOfBoundsException",
                format!("Index {} out of bounds for length {}", id, self.lookup.len()),
            ));
        }
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // Identity
    ////////////////////////////////////////////////////////////////

    /// Check that this OfflineApp and another are exactly the same.
    pub fn equivalent(&self, that: &OfflineApp) -> bool {
        if !self.comp_equivalent(ROOT, that, ROOT) {
            return false;
        }

        // check schema
        if !self.schema.equivalent(&that.schema) {
            return false;
        }

        // check links
        if self.links.len() != that.links.len() {
            return false;
        }
        self.links.iter().zip(&that.links).all(|(a, b)| self.link_equivalent(a, that, b))
    }

    /// `OfflineLink.equivalent`: check that a link of this app matches a link of that
    /// app.  While the from or to component of `this_link` has no id yet, the from
    /// component and the from slot are compared by identity.
    pub fn link_equivalent(&self, this_link: &OfflineLink, that_app: &OfflineApp, that_link: &OfflineLink) -> bool {
        let this_from = self.comp(this_link.from_comp).id;
        let this_to = self.comp(this_link.to_comp).id;
        let that_from = that_app.comp(that_link.from_comp).id;
        let that_to = that_app.comp(that_link.to_comp).id;
        if this_from < 0 || this_to < 0 {
            std::ptr::eq(self, that_app)
                && this_link.from_comp == that_link.from_comp
                && this_link.from_slot == that_link.from_slot
                && this_to == that_to
                && this_link.to_slot.id == that_link.to_slot.id
        } else {
            this_from == that_from
                && this_link.from_slot.id == that_link.from_slot.id
                && this_to == that_to
                && this_link.to_slot.id == that_link.to_slot.id
        }
    }

    ////////////////////////////////////////////////////////////////
    // Component Management
    ////////////////////////////////////////////////////////////////

    /// Add a child component.  Return child.
    pub fn add(&mut self, parent: CompRef, mut kid: OfflineComponent) -> crate::util::Result<CompRef> {
        // error checking
        if self.lookup(kid.id).is_some() {
            return Err(Exception::illegal_state(format!("Duplicate id: {}", kid.id)));
        }
        let p = self.comp(parent);
        if !p.mounted {
            return Err(Exception::illegal_state(format!(
                "Parent not mounted under app: {}",
                p.to_display_string()
            )));
        }
        if kid.parent.is_some() {
            return Err(Exception::illegal_state(format!("Kid already mounted: {}", kid.to_display_string())));
        }
        if p.kids_by_name.as_ref().is_some_and(|m| m.contains_key(&kid.name)) {
            return Err(Exception::illegal_state(format!("Duplicate name: {}", kid.name())));
        }
        if p.kids.as_ref().is_some_and(|k| k.len() as i32 >= MAX_CHILDREN) {
            return Err(Exception::illegal_argument(format!(
                "Too many children under component: {}",
                p.to_display_string()
            )));
        }
        if kid.type_().is_abstract() {
            return Err(Exception::illegal_argument(format!(
                "Cannot add component with abstract type to app: {}",
                kid.to_display_string()
            )));
        }
        if !kid.type_().is_public() {
            return Err(Exception::illegal_argument(format!(
                "Cannot add component with non-public type to app: {}",
                kid.to_display_string()
            )));
        }

        // if we've assigned an id, then add it to my lookup tables
        // immediately, otherwise we will assign the id after the whole
        // app has been decoded (and we know which ids have been used)
        // (the table is grown, and may fail, before the kid is mounted, as in the original)
        let has_id = kid.id > 0;
        if has_id {
            self.grow_lookup_table(kid.id)?;
        }

        // mount it
        kid.mounted = true;
        kid.parent = Some(parent);
        kid.links.clear();
        let name = kid.name.clone();
        let k = self.alloc(kid);
        if has_id {
            self.add_to_lookup_table(k)?;
        }

        // lazily create kid structures on parent
        let p = self.comp_mut(parent);
        p.kids.get_or_insert_with(Vec::new).push(k);
        p.kids_by_name.get_or_insert_with(HashMap::new).insert(name, k);
        Ok(k)
    }

    /// Remove a child component.  All children of this component will be recursively
    /// removed first.  Returns the removed component, which can be added again; the handle
    /// keeps pointing at the (now unmounted) component.
    pub fn remove(&mut self, kid: CompRef) -> crate::util::Result<OfflineComponent> {
        self.remove_tree(kid)?;
        self.refresh_links();
        let mut c = self.comp(kid).clone();
        c.kids = c.kids.map(|_| Vec::new());
        c.kids_by_name = c.kids_by_name.map(|_| HashMap::new());
        Ok(c)
    }

    /// The original's recursive `remove`, run on an explicit stack so a deep tree cannot
    /// overflow the native stack (the JVM throws `StackOverflowError` on a cyclic tree; the
    /// port does once the depth exceeds the number of components).
    fn remove_tree(&mut self, kid: CompRef) -> crate::util::Result<()> {
        // (component, its children, index of the next child to remove)
        let mut stack: Vec<(CompRef, Vec<CompRef>, usize)> = Vec::new();
        let kids = self.remove_check(kid, 0)?;
        stack.push((kid, kids, 0));
        while let Some(top) = stack.last_mut() {
            // remove component tree - from the bottom-up
            if top.2 < top.1.len() {
                let k = top.1[top.2];
                top.2 += 1;
                let depth = stack.len();
                let kids = self.remove_check(k, depth)?;
                stack.push((k, kids, 0));
            } else if let Some((k, _, _)) = stack.pop() {
                self.remove_one(k);
            }
        }
        Ok(())
    }

    /// The error checking of `remove`; returns the children to remove first.
    fn remove_check(&self, kid: CompRef, depth: usize) -> crate::util::Result<Vec<CompRef>> {
        // error checking
        if kid == ROOT {
            return Err(Exception::illegal_state("Can't delete app itself!"));
        }
        let comp = self.comp(kid);
        if !comp.mounted || self.lookup(comp.id) != Some(kid) {
            return Err(Exception::illegal_state(format!("Not in this app: {}", comp.to_display_string())));
        }
        if depth > self.arena_len() {
            return Err(Exception::bare("java.lang.StackOverflowError"));
        }
        Ok(self.children(kid))
    }

    /// The rest of `remove`, once the children are gone.
    fn remove_one(&mut self, kid: CompRef) {
        // remove any links that reference it
        let id = self.comp(kid).id;
        let snapshot = self.links.clone();
        for z in &snapshot {
            if id == self.comp(z.from_comp).id || id == self.comp(z.to_comp).id {
                self.remove_link(z);
            }
        }

        // remove it from my lookup tables
        self.lookup[id as usize] = None;

        // remove it from parent
        let (parent, name) = {
            let c = self.comp_mut(kid);
            c.mounted = false;
            (c.parent.take(), c.name.clone())
        };
        if let Some(parent) = parent {
            let p = self.comp_mut(parent);
            if let Some(kids) = p.kids.as_mut() {
                if let Some(i) = kids.iter().position(|&k| k == kid) {
                    kids.remove(i);
                }
            }
            if let Some(by_name) = p.kids_by_name.as_mut() {
                by_name.remove(&name);
            }
        }
    }

    /// Reorder component children.
    pub fn reorder(&mut self, parent: CompRef, children_ids: &[i32]) -> crate::util::Result<()> {
        // error checking
        let p = self.comp(parent);
        if !p.mounted || self.lookup(p.id) != Some(parent) {
            return Err(Exception::illegal_state(format!("Not in this app: {}", p.to_display_string())));
        }

        // get safe copy
        let kids = self.children(parent);
        if kids.len() != children_ids.len() {
            return Err(Exception::illegal_argument("childrenIds.length wrong"));
        }

        // reorder kids
        let mut new_list = Vec::with_capacity(kids.len());
        for &id in children_ids {
            // find component; make sure id exists
            let kid = kids
                .iter()
                .copied()
                .find(|&k| self.comp(k).id == id)
                .ok_or_else(|| Exception::illegal_argument(format!("childrenId not found: {}", id)))?;

            // add new child
            new_list.push(kid);
        }

        // commit new list to comp
        self.comp_mut(parent).kids = Some(new_list);
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // Link Management
    ////////////////////////////////////////////////////////////////

    /// Add a link (never adds duplicates).  The link's components must be handles of this
    /// app.
    pub fn add_link(&mut self, link: OfflineLink) {
        if self.find_link(&link).is_none() {
            self.links.push(link);
            self.refresh_links();
        }
    }

    /// Remove the first link equivalent to the given one.
    pub fn remove_link(&mut self, link: &OfflineLink) {
        if let Some(i) = self.find_link(link) {
            self.links.remove(i);
            self.refresh_links();
        }
    }

    /// The app's links.
    pub fn get_links(&self) -> Vec<OfflineLink> {
        self.links.clone()
    }

    pub(crate) fn find_link(&self, link: &OfflineLink) -> Option<usize> {
        self.links.iter().position(|z| self.link_equivalent(link, self, z))
    }

    /// Recompute the links each mounted component reports (the original computes them on
    /// every call of `links()`, with the ids of the moment).
    fn refresh_links(&mut self) {
        for c in &mut self.arena {
            c.links.clear();
        }
        for i in 0..self.links.len() {
            let l = &self.links[i];
            let (from, to) = (l.from_comp, l.to_comp);
            let link = Link::new(self.comp(from).id, l.from_slot.id, self.comp(to).id, l.to_slot.id);
            if self.comp(from).mounted {
                self.comp_mut(from).links.push(link);
            }
            if to != from && self.comp(to).mounted {
                self.comp_mut(to).links.push(link);
            }
        }
    }

    ////////////////////////////////////////////////////////////////
    // Memory Management
    ////////////////////////////////////////////////////////////////

    /// Estimate the number of bytes in RAM required for this app.  This number is based
    /// upon the following assumptions:
    ///   - pointer size of 32-bits
    ///   - heap alignment on 4 bytes boundaries
    ///   - manifests sizeof is accurate (things were compiled together)
    pub fn ram_size(&self) -> i32 {
        let mut mem: i32 = 0;

        // components
        for c in self.lookup.iter().flatten() {
            mem = mem.wrapping_add(Self::align(self.comp(*c).type_().manifest().sizeof));
        }

        // links
        mem.wrapping_add((self.links.len() as i32).wrapping_mul(16))
    }

    /// Round up to a multiple of 4 (Java `%` semantics for negative sizes).
    pub fn align(size: i32) -> i32 {
        let rem = size % 4;
        if rem == 0 {
            return size;
        }
        size.wrapping_add(4 - rem)
    }

    /// Estimate the number of bytes required to persist this application to FLASH.
    pub fn flash_size(&self) -> Result<i32> {
        Ok(self.encode_app_binary()?.size() as i32)
    }

    ////////////////////////////////////////////////////////////////
    // XML Encode
    ////////////////////////////////////////////////////////////////

    /// `encodeAppXml(File, nochk)`
    pub fn encode_app_xml_file(&self, file: &Path, nochk: bool) -> Result<()> {
        let mut out = XWriter::to_file(file)?;
        let r = self.encode_app_xml(&mut out, nochk);
        let c = out.close();
        r?;
        c?;
        Ok(())
    }

    /// `encodeAppXml(OutputStream, nochk)`
    pub fn encode_app_xml_to(&self, out: impl Write, nochk: bool) -> Result<()> {
        self.encode_app_xml(&mut XWriter::new(out), nochk)
    }

    /// `encodeAppXml(XWriter, nochk)`; with `nochk` the kit checksums are left out.
    pub fn encode_app_xml(&self, out: &mut XWriter<'_>, nochk: bool) -> Result<()> {
        out.w("<?xml version='1.0'?>\n");
        out.w("<sedonaApp>\n");
        self.schema.encode_xml_nochk(out, nochk);
        out.w("<app>\n");
        self.encode_xml_props(ROOT, out, 2, true)?;
        self.encode_xml_children(ROOT, out, 2, true)?;
        out.w("</app>\n");
        out.w("<links>\n");
        for link in &self.links {
            link.encode_xml(self, out)?;
        }
        out.w("</links>\n");
        out.w("</sedonaApp>\n");
        out.flush()?;
        Ok(())
    }

    /// The app as XML (`encodeAppXml` into a byte array).
    pub fn encode_app_xml_bytes(&self, nochk: bool) -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        self.encode_app_xml_to(&mut bytes, nochk)?;
        Ok(bytes)
    }

    /// Dump the app as XML to stdout.
    pub fn dump(&self) -> Result<()> {
        let stdout = std::io::stdout();
        let mut out = XWriter::new(stdout.lock());
        self.encode_app_xml(&mut out, false)?;
        out.flush()?;
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // Decode
    ////////////////////////////////////////////////////////////////

    /// If the file extension ends with '.sax' route to [`OfflineApp::decode_app_xml_file`],
    /// otherwise route to [`OfflineApp::decode_app_binary_file`].
    pub fn decode_app(file: &Path) -> Result<OfflineApp> {
        OfflineApp::decode_app_from(ManifestDb::global(), file)
    }

    /// [`OfflineApp::decode_app`] with the given database.
    pub fn decode_app_from(db: &ManifestDb, file: &Path) -> Result<OfflineApp> {
        let is_sax = file.file_name().is_some_and(|n| n.to_string_lossy().ends_with(".sax"));
        if is_sax {
            OfflineApp::decode_app_xml_file_from(db, file)
        } else {
            OfflineApp::decode_app_binary_file_from(db, file)
        }
    }

    ////////////////////////////////////////////////////////////////
    // XML Decode
    ////////////////////////////////////////////////////////////////

    /// `decodeAppXml(File)`
    pub fn decode_app_xml_file(file: &Path) -> Result<OfflineApp> {
        OfflineApp::decode_app_xml_file_from(ManifestDb::global(), file)
    }

    /// [`OfflineApp::decode_app_xml_file`] with the given database.
    pub fn decode_app_xml_file_from(db: &ManifestDb, file: &Path) -> Result<OfflineApp> {
        let xml = XParser::from_file(file)?.parse()?;
        OfflineApp::decode_app_xml_from(db, &xml)
    }

    /// `decodeAppXml(String filename, InputStream in)`
    pub fn decode_app_xml_stream(filename: &str, input: impl Read) -> Result<OfflineApp> {
        OfflineApp::decode_app_xml_stream_from(ManifestDb::global(), filename, input)
    }

    /// [`OfflineApp::decode_app_xml_stream`] with the given database.
    pub fn decode_app_xml_stream_from(db: &ManifestDb, filename: &str, input: impl Read) -> Result<OfflineApp> {
        let xml = XParser::make(filename, input)?.parse()?;
        OfflineApp::decode_app_xml_from(db, &xml)
    }

    /// `decodeAppXml(XElem)`
    pub fn decode_app_xml(xml: &XElem) -> Result<OfflineApp> {
        OfflineApp::decode_app_xml_from(ManifestDb::global(), xml)
    }

    /// [`OfflineApp::decode_app_xml`] with the given database.
    pub fn decode_app_xml_from(db: &ManifestDb, xml: &XElem) -> Result<OfflineApp> {
        // check root
        if xml.name() != "sedonaApp" {
            return Err(XException::new("Root element must be <sedonaApp>", Some(xml.location())).into());
        }

        // decode schema
        let schema = Schema::decode_xml_from(db, xml.elem_required("schema")?)?;

        // decode App component
        let mut app = OfflineApp::new(schema)?;
        let app_xml = xml.elem_required("app")?;
        app.decode_xml_props(ROOT, app_xml)?;
        app.decode_xml_children(ROOT, app_xml)?;

        // finish assigning any ids
        app.assign_ids_from(ROOT);

        // decode links
        let xlinks = xml.elem_required("links")?.elems_named("link");
        let mut links = Vec::with_capacity(xlinks.len().max(32));
        for x in xlinks {
            links.push(OfflineLink::decode_xml(&app, x)?);
        }
        app.links = links;
        app.refresh_links();

        Ok(app)
    }

    ////////////////////////////////////////////////////////////////
    // Binary Encode
    ////////////////////////////////////////////////////////////////

    /// `encodeAppBinary(File)`
    pub fn encode_app_binary_file(&self, file: &Path) -> Result<()> {
        // the stream is opened first: an encode failure leaves the file created and empty
        let mut f = crate::util::create_output(file)?;
        self.encode_app_binary()?.write_to(&mut f)?;
        Ok(())
    }

    /// Encode the app in the binary (`.sab`) format.
    pub fn encode_app_binary(&self) -> Result<Buf> {
        // header
        let mut out = Buf::with_capacity(1024);
        out.i4(0x73617070); // "sapp"
        out.i4(0x0003); // version 0.3
        self.schema.encode_binary(&mut out)?; // schema
        out.u2(self.max_id()); // maxId

        // components
        for c in self.lookup.iter().flatten() {
            self.encode_binary(*c, &mut out)?;
        }
        out.u2(0xffff);

        // links
        for link in &self.links {
            link.encode_binary(self, &mut out);
        }
        out.u2(0xffff);

        // end marker
        out.u1(b'.' as i32);
        Ok(out)
    }

    ////////////////////////////////////////////////////////////////
    // Binary Decode
    ////////////////////////////////////////////////////////////////

    /// `decodeAppBinary(File)`
    pub fn decode_app_binary_file(file: &Path) -> Result<OfflineApp> {
        OfflineApp::decode_app_binary_file_from(ManifestDb::global(), file)
    }

    /// [`OfflineApp::decode_app_binary_file`] with the given database.
    pub fn decode_app_binary_file_from(db: &ManifestDb, file: &Path) -> Result<OfflineApp> {
        let f = crate::util::open_input(file)?;
        OfflineApp::decode_app_binary_reader_from(db, f)
    }

    /// `decodeAppBinary(InputStream)`
    pub fn decode_app_binary_reader(input: impl Read) -> Result<OfflineApp> {
        OfflineApp::decode_app_binary_reader_from(ManifestDb::global(), input)
    }

    /// [`OfflineApp::decode_app_binary_reader`] with the given database.
    pub fn decode_app_binary_reader_from(db: &ManifestDb, mut input: impl Read) -> Result<OfflineApp> {
        let mut bytes = Vec::new();
        input.read_to_end(&mut bytes)?;
        OfflineApp::decode_app_binary_from(db, &mut Buf::from_bytes(bytes))
    }

    /// `decodeAppBinary(Buf)`
    pub fn decode_app_binary(input: &mut Buf) -> Result<OfflineApp> {
        OfflineApp::decode_app_binary_from(ManifestDb::global(), input)
    }

    /// [`OfflineApp::decode_app_binary`] with the given database.
    pub fn decode_app_binary_from(db: &ManifestDb, input: &mut Buf) -> Result<OfflineApp> {
        // header
        let magic = input.read_i4()?;
        let version = input.read_i4()?;
        if magic != 0x73617070 {
            return Err(Exception::io(format!("Invalid magic 0x{}", hex(magic))).into());
        }
        if version != 0x0003 {
            return Err(Exception::io(format!("Invalid version 0x{}", hex(version))).into());
        }
        let schema = Schema::decode_binary_from(db, input)?;
        let _max_id = input.read_u2()?;

        // create app
        let mut app = OfflineApp::new(schema)?;

        // read components into a list of Decoded instances (the original's
        // HashMap<Integer, Decoded>; see `java_integer_map_order`)
        let mut decoded: Vec<Decoded> = Vec::new();
        let mut decoded_index: HashMap<i32, usize> = HashMap::new();
        loop {
            // read next id
            let id = input.read_u2()?;
            if id == 0xffff {
                break;
            }

            // decode component
            let d = app.decode_binary_comp(input, id)?;
            let (comp, comp_id) = (d.comp, app.comp(d.comp).id);
            match decoded_index.get(&comp_id) {
                Some(&i) => decoded[i] = d,
                None => {
                    decoded_index.insert(comp_id, decoded.len());
                    decoded.push(d);
                }
            }

            // add to lookup table
            if comp != ROOT {
                if app.lookup(comp_id).is_some() {
                    return Err(Exception::io(format!("Duplicate id: {}", comp_id)).into());
                }
                app.add_to_lookup_table(comp)?;
            }
        }

        // now match up the parent/child relationships
        let keys: Vec<i32> = decoded.iter().map(|d| app.comp(d.comp).id).collect();
        for i in java_integer_map_order(&keys) {
            app.finish_decode(&decoded, &decoded_index, i)?;
        }

        // decode links
        loop {
            let id = input.read_u2()?;
            if id == 0xffff {
                break;
            }
            let link = OfflineLink::decode_binary(&app, id, input)?;
            app.links.push(link);
        }

        if input.read_u1()? != b'.' as i32 {
            return Err(Exception::io("Invalid app end marker").into());
        }

        app.refresh_links();
        Ok(app)
    }

    fn finish_decode(&mut self, decoded: &[Decoded], index: &HashMap<i32, usize>, i: usize) -> Result<()> {
        let d = &decoded[i];
        let comp = d.comp;

        if d.parent_id != 0xffff {
            let parent = self.lookup(d.parent_id);
            self.comp_mut(comp).parent = parent;
            if parent.is_none() {
                return Err(Exception::io(format!(
                    "Missing parent {} for {}",
                    d.parent_id,
                    self.comp(comp).to_display_string()
                ))
                .into());
            }
        }

        if d.children_id != 0xffff {
            let mut kids = Vec::new();
            let mut kids_by_name = HashMap::new();
            {
                let c = self.comp_mut(comp);
                c.kids = Some(Vec::new());
                c.kids_by_name = Some(HashMap::new());
            }

            let mut kid = match self.lookup(d.children_id) {
                Some(k) => k,
                None => {
                    return Err(Exception::io(format!(
                        "Missing child {} for {}",
                        d.children_id,
                        self.comp(comp).to_display_string()
                    ))
                    .into())
                }
            };
            let result = loop {
                // a sibling chain with a cycle: the original grows the list until it is
                // out of memory
                if kids.len() > self.arena_len() {
                    break Err(out_of_memory().into());
                }

                // add to parent
                kids.push(kid);
                kids_by_name.insert(self.comp(kid).name.clone(), kid);

                // lookup sibling
                let d_kid = match index.get(&self.comp(kid).id) {
                    Some(&j) => &decoded[j],
                    // helpful NPE: sedona.jar has no LocalVariableTable, so the JVM names
                    // the local dKid by its slot
                    None => {
                        break Err(null_pointer_msg("Cannot read field \"nextSiblingId\" because \"<local5>\" is null").into())
                    }
                };
                if d_kid.next_sibling_id == 0xffff {
                    break Ok(());
                }

                kid = match self.lookup(d_kid.next_sibling_id) {
                    Some(k) => k,
                    None => {
                        // the original reports the parent's nextSiblingId
                        break Err(OfflineError::Other(Exception::io(format!(
                            "Missing nextSibling {} for {}",
                            d.next_sibling_id,
                            self.comp(d_kid.comp).to_display_string()
                        ))));
                    }
                };
            };
            let c = self.comp_mut(comp);
            c.kids = Some(kids);
            c.kids_by_name = Some(kids_by_name);
            result?;
        }
        Ok(())
    }
}

/// `Integer.toHexString`
fn hex(i: i32) -> String {
    format!("{:x}", i as u32)
}

/// The iteration order of a `java.util.HashMap<Integer, V>` (default capacity) into which
/// the given distinct keys were put in this order: returns indexes into `keys`.
///
/// The bucket of an `Integer` is `(h ^ (h >>> 16)) & (capacity - 1)`; inside a bucket keys
/// keep their insertion order.  The table doubles when the size exceeds 0.75 of the
/// capacity, and when a ninth key lands in one bucket while it has fewer than 64 buckets.
/// Not reproduced: the order of a bucket the JDK turns into a tree (nine keys in one
/// bucket of a table of 64 or more buckets), which needs ids that are equal modulo the
/// table size on a corrupt file.
fn java_integer_map_order(keys: &[i32]) -> Vec<usize> {
    let spread = |k: i32| {
        let h = k as u32;
        (h ^ (h >> 16)) as usize
    };
    let mut cap = 16usize;
    for (n, &k) in keys.iter().enumerate() {
        // binCount >= TREEIFY_THRESHOLD - 1: the bin already held 8 nodes
        let in_bin = keys[..n].iter().filter(|&&x| spread(x) & (cap - 1) == spread(k) & (cap - 1)).count();
        if in_bin >= 8 && cap < 64 {
            cap *= 2;
        }
        if n + 1 > cap * 3 / 4 {
            cap *= 2;
        }
    }
    let mut order: Vec<usize> = (0..keys.len()).collect();
    order.sort_by_key(|&i| (spread(keys[i]) & (cap - 1), i));
    order
}

impl Component for OfflineApp {
    fn base(&self) -> &ComponentBase {
        self.comp(ROOT).base()
    }

    fn base_mut(&mut self) -> &mut ComponentBase {
        self.comp_mut(ROOT).base_mut()
    }

    fn id(&self) -> i32 {
        self.comp(ROOT).id
    }

    fn name(&self) -> String {
        Component::name(self.comp(ROOT))
    }

    fn links(&self) -> Vec<Link> {
        self.comp(ROOT).links.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::java_integer_map_order;

    #[test]
    fn integer_map_order() {
        assert_eq!(java_integer_map_order(&[3, 1, 2, 0]), vec![3, 1, 2, 0]);
        // 13 keys resize to 32 buckets: 17 sorts after 16, before nothing smaller
        let keys: Vec<i32> = vec![17, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12];
        let order = java_integer_map_order(&keys);
        assert_eq!(order[0], 1);
        assert_eq!(*order.last().unwrap(), 0);
        // 12 keys keep 16 buckets: 17 shares bucket 1 and comes first (inserted first)
        let keys: Vec<i32> = vec![17, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
        assert_eq!(java_integer_map_order(&keys)[0], 0);
    }
}
