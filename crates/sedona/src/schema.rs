//! Port of `sedona.Schema`, `sedona.Kit`, `sedona.Type` and `sedona.Slot`: the runtime
//! model of the kits, types and slots of one application or device.
//!
//! Don't confuse these with the compiler's `sedonac.namespace` classes of the same names,
//! which model kits, types and slots at compile time.
//!
//! # Ownership
//!
//! In the original these four classes point at each other in every direction
//! (`Schema.kits`, `Kit.schema`, `Kit.types`, `Type.kit`, `Type.base`, `Type.slots`,
//! `Slot.parent`, `Slot.type`).  Here a resolved schema is one immutable block of data
//! behind an `Arc`, in which kits, types and slots refer to each other by index.
//! [`Schema`], [`Kit`], [`Type`] and [`Slot`] are small handles: the `Arc` plus the
//! indices.  They are cheap to clone, `Send + Sync`, never dangle, and there are no
//! reference cycles and no `Weak` pointers to upgrade.
//!
//! Each handle derefs to a plain data struct holding the original's final fields
//! ([`KitData`], [`TypeData`], [`SlotData`]), so `kit.name`, `t.qname`, `t.id`,
//! `slot.flags`, `slot.facets` read as in Java.  The object-valued fields are methods that
//! return handles:
//!
//! | Java                         | Rust                                              |
//! |------------------------------|---------------------------------------------------|
//! | `schema.kits`                | [`Schema::kits`]                                  |
//! | `schema.kit(id)` / `kit(name)` | [`Schema::kit_at`] / [`Schema::kit_named`]      |
//! | `schema.type(qname)`         | [`Schema::type_named`]                            |
//! | `kit.schema` / `kit.types`   | [`Kit::schema`] / [`Kit::types`]                  |
//! | `kit.type(id)` / `type(name)`| [`Kit::type_at`] / [`Kit::type_named`]            |
//! | `kit.manifest`               | `kit.manifest` (an `Arc<KitManifest>`)            |
//! | `type.schema` / `kit` / `base` / `slots` / `manifest` | [`Type::schema`] / [`Type::kit`] / [`Type::base`] / [`Type::slots`] / [`Type::manifest`] |
//! | `type.slot(id)` / `slot(name)` / `slot(name, true)` | [`Type::slot_at`] / [`Type::slot_named`] / [`Type::slot_checked`] |
//! | `type.is(Type)` / `is(Value)`| [`Type::is`] / [`Type::is_value`]                 |
//! | `slot.parent` / `type` / `manifest` | [`Slot::parent`] / [`Slot::type_`] / [`Slot::manifest`] |
//! | `slot.def()`                 | [`Slot::def`]                                     |
//!
//! Identity: the original compares kits, slots and (in `Type.is`) types by reference.
//! `==` on [`Kit`] and [`Slot`] is that identity (same schema instance, same index).
//! `Type.equals` is overridden in the original to compare qualified names, so `==` on
//! [`Type`] does that too; [`Type::same`] is reference identity.
//!
//! Schemas are loaded through a [`ManifestDb`], which also caches them by key (the
//! original's static `Schema.cache`): [`Schema::load`] uses the process-wide database,
//! [`Schema::load_from`] an explicit one.

use crate::buf::Buf;
use crate::constants::*;
use crate::facets::Facets;
use crate::kit_part::KitPart;
use crate::manifest::{KitManifest, ManifestDb, SlotManifest, TypeManifest};
use crate::util::java;
use crate::util::log::Log;
use crate::util::text_util;
use crate::util::{Exception, Result};
use crate::value::{io_ex, Value};
use crate::xml::{XElem, XException, XWriter};
use std::cmp::Ordering;
use std::collections::HashMap;
use std::fmt;
use std::ops::Deref;
use std::sync::{Arc, OnceLock};

////////////////////////////////////////////////////////////////
// Data
////////////////////////////////////////////////////////////////

/// (kit index, type index)
type TypeRef = (usize, usize);

/// (kit index, type index, index into that type's own slots)
type SlotRef = (usize, usize, usize);

struct SchemaData {
    key: String,
    kits: Vec<KitData>,
    kits_by_name: HashMap<String, usize>,
}

/// The plain fields of a [`Kit`].
pub struct KitData {
    /// schema specific id
    pub id: i32,
    /// specific manifest for checksum
    pub manifest: Arc<KitManifest>,
    /// kit name
    pub name: String,
    /// kit schema checksum
    pub checksum: i32,
    types: Vec<TypeData>,
    /// by simple name (not qname)
    types_by_name: HashMap<String, usize>,
}

/// The plain fields of a [`Type`].
pub struct TypeData {
    pub id: i32,
    pub name: String,
    pub qname: String,
    pub facets: Facets,
    /// The manifest's type flags ([`Type::ABSTRACT`], ...).
    pub flags: i32,
    base: Option<TypeRef>,
    /// by id; includes inheritance
    slots: Vec<SlotRef>,
    /// The slots this type created: its declared slots and its action overrides.
    own_slots: Vec<SlotData>,
    /// by name; includes inheritance (value: slot id)
    slots_by_name: HashMap<String, usize>,
}

/// The plain fields of a [`Slot`].
pub struct SlotData {
    pub id: i32,
    pub name: String,
    pub qname: String,
    pub facets: Facets,
    pub flags: i32,
    def: Option<Value>,
    parent: TypeRef,
    type_: TypeRef,
    /// Index of the slot's manifest in the parent type's manifest.
    manifest: usize,
}

////////////////////////////////////////////////////////////////
// Schema
////////////////////////////////////////////////////////////////

/// Schema represents a list of kits with a specific schema checksum which represent the
/// exact schema used by an application in an app file or to a connected device.
#[derive(Clone)]
pub struct Schema(Arc<SchemaData>);

/// What [`Schema::load`] can fail with.
#[derive(Debug, Clone, PartialEq)]
pub enum SchemaError {
    /// `Schema.MissingKitManifestException`: no manifest could be found for these parts.
    MissingKitManifest(Vec<KitPart>),
    /// An `XException` that carries the location of the offending XML element (thrown by
    /// `Schema.decodeXml`); callers such as the compiler report the location.
    Xml(XException),
    /// Any other exception.
    Other(Exception),
}

impl SchemaError {
    /// `getMessage()`
    pub fn message(&self) -> String {
        match self {
            SchemaError::MissingKitManifest(parts) => {
                format!("Missing kit manifest(s): {}.", text_util::join(parts, ", "))
            }
            SchemaError::Xml(e) => e.msg.clone(),
            SchemaError::Other(e) => e.to_string(),
        }
    }

    /// `Throwable.toString()`
    pub fn to_java_string(&self) -> String {
        match self {
            SchemaError::MissingKitManifest(_) => {
                format!("sedona.Schema$MissingKitManifestException: {}", self.message())
            }
            SchemaError::Xml(e) => e.to_java_string(),
            SchemaError::Other(e) => e.to_java_string(),
        }
    }
}

impl fmt::Display for SchemaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message())
    }
}

impl std::error::Error for SchemaError {}

impl From<Exception> for SchemaError {
    fn from(e: Exception) -> SchemaError {
        SchemaError::Other(e)
    }
}

impl From<XException> for SchemaError {
    fn from(e: XException) -> SchemaError {
        if e.class == "sedona.xml.XException" && e.location.is_some() {
            SchemaError::Xml(e)
        } else {
            SchemaError::Other(e.into())
        }
    }
}

impl From<SchemaError> for Exception {
    fn from(e: SchemaError) -> Exception {
        match e {
            SchemaError::MissingKitManifest(_) => {
                Exception::new("sedona.Schema$MissingKitManifestException", e.message())
            }
            SchemaError::Xml(e) => e.into(),
            SchemaError::Other(e) => e,
        }
    }
}

/// The original's `Schema.log`.
pub fn log() -> &'static Log {
    static LOG: OnceLock<Log> = OnceLock::new();
    LOG.get_or_init(|| Log::new("schema"))
}

impl Schema {
    /// Create a schema for the specified list of kits identified by a kit name and a kit
    /// checksum, using the process-wide [`ManifestDb`].  The parts are sorted in place.
    pub fn load(parts: &mut [KitPart]) -> std::result::Result<Schema, SchemaError> {
        Schema::load_from(ManifestDb::global(), parts)
    }

    /// [`Schema::load`] with the manifests (and the schema cache) of the given database.
    pub fn load_from(db: &ManifestDb, parts: &mut [KitPart]) -> std::result::Result<Schema, SchemaError> {
        // first sort the parts according to standard schema
        // order (sys first, followed by others alphabetically)
        Schema::sort_kits(parts, |p| p.name.as_str())?;

        // create unique hash key for schema
        let key = text_util::join(parts, ";");

        // check cache for this schema
        if let Some(schema) = db.cached_schema(&key) {
            return Ok(schema);
        }

        // try to load it
        log().debug(&format!("Loading... [{}]", key));
        let mut kits: Vec<KitData> = Vec::with_capacity(parts.len());
        let mut kits_by_name: HashMap<String, usize> = HashMap::new();
        let mut missing_parts = Vec::new();
        for (i, part) in parts.iter().enumerate() {
            // load part's manifest
            let mf = match db.load(part)? {
                Some(mf) => mf,
                None => {
                    missing_parts.push(part.clone());
                    continue;
                }
            };

            // sanity check no duplicate kit names
            if kits_by_name.contains_key(&mf.name) {
                return Err(Exception::exception(format!("Duplicate kit name: {}", mf.name)).into());
            }

            // add to schema data structures
            let kit = KitData::new(i, mf)?;
            kits_by_name.insert(kit.name.clone(), i);
            kits.push(kit);
        }
        if !missing_parts.is_empty() {
            return Err(SchemaError::MissingKitManifest(missing_parts));
        }

        // now resolve it
        let mut data = SchemaData { key: key.clone(), kits, kits_by_name };
        data.resolve()?;

        // stash away in cache and return
        let schema = Schema(Arc::new(data));
        db.cache_schema(&key, &schema);
        Ok(schema)
    }

    /// Sort kits by name such that sys is always at index 0, and the rest are sorted by
    /// name alphabetically.  This is the standard order for all kit schemas.  `name`
    /// extracts the name of an item (the original reads a public field called "name" by
    /// reflection).
    pub fn sort_kits<T>(kits: &mut [T], name: impl Fn(&T) -> &str) -> Result<()> {
        if kits.is_empty() {
            return Err(Exception::new(
                "java.lang.ArrayIndexOutOfBoundsException",
                "Index 0 out of bounds for length 0",
            ));
        }
        kits.sort_by(|a, b| {
            let (an, bn) = (name(a), name(b));
            if an == "sys" {
                Ordering::Less
            } else if bn == "sys" {
                Ordering::Greater
            } else {
                java::compare_to(an, bn)
            }
        });

        // sanity that sys is always specified at at zero
        if name(&kits[0]) != "sys" {
            return Err(Exception::illegal_state("sys kit must be in every schema"));
        }
        Ok(())
    }

    /// key based on kit parts
    pub fn key(&self) -> &str {
        &self.0.key
    }

    /// The kits by id.
    pub fn kits(&self) -> Vec<Kit> {
        (0..self.0.kits.len()).map(|k| Kit { schema: self.clone(), k }).collect()
    }

    /// Number of kits.
    pub fn kit_count(&self) -> usize {
        self.0.kits.len()
    }

    /// Lookup a kit by its id within this schema.
    pub fn kit_at(&self, id: i32) -> Option<Kit> {
        if 0 <= id && (id as usize) < self.0.kits.len() {
            Some(Kit { schema: self.clone(), k: id as usize })
        } else {
            None
        }
    }

    /// Lookup a kit by its globally unique kit name or return `None` if not found.
    pub fn kit_named(&self, name: &str) -> Option<Kit> {
        self.0.kits_by_name.get(name).map(|&k| Kit { schema: self.clone(), k })
    }

    /// Lookup a type by its qualified name or return `None` if not found.  A name without
    /// `::` is tried as `sys::<name>` and is an `IllegalStateException: Invalid type
    /// signature` if there is no such type.
    pub fn type_named(&self, qname: &str) -> Result<Option<Type>> {
        Ok(self.0.type_ref(qname)?.map(|(k, t)| Type { schema: self.clone(), k, t }))
    }

    /// Find all the concrete (non-abstract) instances of the given type, sorted by
    /// qualified name.
    pub fn all_concrete_types(&self, t: &Type) -> Vec<Type> {
        let mut acc = Vec::new();
        for kit in self.kits() {
            for kt in kit.types() {
                if !kt.is_abstract() && kt.is(t) {
                    acc.push(kt);
                }
            }
        }
        acc.sort();
        acc
    }

    /// Check that this Schema and another are exactly the same.
    pub fn equivalent(&self, that: &Schema) -> bool {
        self.0.key == that.0.key
    }

    /// Are the two handles the same schema instance.
    pub fn same(&self, that: &Schema) -> bool {
        Arc::ptr_eq(&self.0, &that.0)
    }

    ////////////////////////////////////////////////////////////////
    // IO
    ////////////////////////////////////////////////////////////////

    /// Encode this schema to XML format: `encode_xml_nochk(out, false)`.
    pub fn encode_xml(&self, out: &mut XWriter<'_>) {
        self.encode_xml_nochk(out, false)
    }

    /// Encode this schema to XML format; with `nochk` the checksums are left out.
    pub fn encode_xml_nochk(&self, out: &mut XWriter<'_>, nochk: bool) {
        out.write_str("<schema>\n");
        for kit in &self.0.kits {
            out.w("  <kit ").attr("name", &kit.name).w(" ");
            if !nochk {
                out.attr("checksum", text_util::int_to_hex_string(kit.checksum));
            }
            out.w(" />").nl();
        }
        out.write_str("</schema>\n");
    }

    /// Decode and load an XML `<schema>` description according to the application XML
    /// format, using the process-wide [`ManifestDb`].
    pub fn decode_xml(xml: &XElem) -> std::result::Result<Schema, SchemaError> {
        Schema::decode_xml_from(ManifestDb::global(), xml)
    }

    /// [`Schema::decode_xml`] with the given database.
    pub fn decode_xml_from(db: &ManifestDb, xml: &XElem) -> std::result::Result<Schema, SchemaError> {
        // parse kit elements into KitParts
        let xkits = xml.elems_named("kit");
        let mut parts = Vec::with_capacity(xkits.len());
        for xkit in xkits {
            let name = xkit.get("name")?;
            let checksum = java::parse_long_radix(xkit.get_or("checksum", "0"), 16)? as i32;
            let part = if checksum == 0 {
                match db.load_for_local_kit(name)? {
                    Some(km) => km.part(),
                    None => {
                        return Err(XException::new(
                            format!("Local kit '{}' not found, must use explicit checksum", name),
                            Some(xkit.location()),
                        )
                        .into())
                    }
                }
            } else {
                KitPart::new(name, checksum)
            };
            parts.push(part);
        }
        Schema::load_from(db, &mut parts)
    }

    /// Save to binary app format.
    pub fn encode_binary(&self, out: &mut Buf) -> Result<()> {
        out.u1(self.0.kits.len() as i32);
        for kit in &self.0.kits {
            out.str(&kit.name)?;
            out.i4(kit.checksum);
        }
        Ok(())
    }

    /// Decode and load from the binary app format, using the process-wide [`ManifestDb`].
    pub fn decode_binary(input: &mut Buf) -> std::result::Result<Schema, SchemaError> {
        Schema::decode_binary_from(ManifestDb::global(), input)
    }

    /// [`Schema::decode_binary`] with the given database.
    pub fn decode_binary_from(db: &ManifestDb, input: &mut Buf) -> std::result::Result<Schema, SchemaError> {
        let n = input.read_u1().map_err(io_ex)?;
        let mut parts = Vec::with_capacity(n as usize);
        for _ in 0..n {
            let name = input.read_str().map_err(io_ex)?;
            let checksum = input.read_i4().map_err(io_ex)?;
            parts.push(KitPart::new(&name, checksum));
        }
        Schema::load_from(db, &mut parts)
    }
}

impl fmt::Display for Schema {
    /// Return string key.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.key)
    }
}

impl fmt::Debug for Schema {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Schema({})", self.0.key)
    }
}

impl SchemaData {
    fn type_ref(&self, qname: &str) -> Result<Option<TypeRef>> {
        let units: Vec<u16> = qname.encode_utf16().collect();
        let colon = units.iter().position(|&u| u == ':' as u16);
        let colon = match colon {
            Some(colon) => {
                if colon + 1 >= units.len() {
                    return Err(Exception::new(
                        "java.lang.StringIndexOutOfBoundsException",
                        format!("Index {} out of bounds for length {}", colon + 1, units.len()),
                    ));
                }
                if units[colon + 1] == ':' as u16 {
                    Some(colon)
                } else {
                    None
                }
            }
            None => None,
        };
        let colon = match colon {
            Some(colon) => colon,
            None => {
                // try primitive which is implied sys:: qualifier
                if let Some(t) = self.type_ref(&format!("sys::{}", qname))? {
                    return Ok(Some(t));
                }
                return Err(Exception::illegal_state(format!("Invalid type signature: {}", qname)));
            }
        };

        let kit_name = String::from_utf16_lossy(&units[..colon]);
        let type_name = String::from_utf16_lossy(&units[colon + 2..]);
        let k = match self.kits_by_name.get(&kit_name) {
            Some(&k) => k,
            None => return Ok(None),
        };
        Ok(self.kits[k].types_by_name.get(&type_name).map(|&t| (k, t)))
    }

    fn type_data(&self, r: TypeRef) -> &TypeData {
        &self.kits[r.0].types[r.1]
    }

    fn slot_data(&self, r: SlotRef) -> &SlotData {
        &self.kits[r.0].types[r.1].own_slots[r.2]
    }

    /// Resolve completes the kit->type->slot data structures for this specific schema.
    /// This includes resolving base types and assiging slot inherited slot ids.
    fn resolve(&mut self) -> Result<()> {
        // resolve base types
        for k in 0..self.kits.len() {
            for t in 0..self.kits[k].types.len() {
                let manifest = self.kits[k].manifest.clone();
                if let Some(base) = &manifest.types[t].base {
                    let r = self.type_ref(base)?.ok_or_else(|| {
                        Exception::exception(format!("Missing base '{}' for '{}'", base, manifest.types[t].qname))
                    })?;
                    self.kits[k].types[t].base = Some(r);
                }
            }
        }

        // resolve slots for each types
        let mut resolved: Vec<Vec<bool>> = self.kits.iter().map(|k| vec![false; k.types.len()]).collect();
        for k in 0..self.kits.len() {
            for t in 0..self.kits[k].types.len() {
                self.resolve_slots((k, t), &mut resolved, 0)?;
            }
        }
        Ok(())
    }

    /// Resolve the slot tables from inherited slots and declared.
    fn resolve_slots(&mut self, r: TypeRef, resolved: &mut [Vec<bool>], depth: usize) -> Result<()> {
        // only resolve once
        if resolved[r.0][r.1] {
            return Ok(());
        }
        // a type that is its own ancestor recurses forever in the original
        let type_count: usize = self.kits.iter().map(|k| k.types.len()).sum();
        if depth > type_count {
            return Err(Exception::bare("java.lang.StackOverflowError"));
        }

        // check that base has its slots resolved
        let base = self.type_data(r).base;
        let inherited: Vec<SlotRef> = match base {
            Some(base) => {
                self.resolve_slots(base, resolved, depth + 1)?;
                self.type_data(base).slots.clone()
            }
            None => Vec::new(),
        };

        // inherit base type slots
        let mut working: Vec<SlotRef> = Vec::new();
        let mut own_slots: Vec<SlotData> = Vec::new();
        let mut slots_by_name: HashMap<String, usize> = HashMap::with_capacity(inherited.len() * 2);
        let qname = self.type_data(r).qname.clone();
        for &slot in &inherited {
            let (id, name) = {
                let s = self.slot_data(slot);
                (s.id as usize, s.name.clone())
            };
            if id < working.len() {
                return Err(Exception::bare("java.lang.IllegalStateException"));
            }
            if slots_by_name.contains_key(&name) {
                // (inherited slots never clash with each other in a resolved base)
                return Err(Exception::exception(format!("Duplicate slot name '{}' in '{}'", name, qname)));
            }
            slots_by_name.insert(name, working.len());
            working.push(slot);
        }

        // map manifest's declared slots to my slots
        let manifest = self.kits[r.0].manifest.clone();
        for (i, sm) in manifest.types[r.1].slots.iter().enumerate() {
            let slot_type = self.type_ref(&sm.type_name)?.ok_or_else(|| {
                Exception::exception(format!("Unresolved type '{}' for slot '{}'", sm.type_name, sm.qname))
            })?;
            let mut id = working.len();
            let is_action = (sm.flags & Slot::ACTION) != 0;
            let same_name = slots_by_name.get(&sm.name).copied();
            if let Some(same_id) = same_name {
                let same = working[same_id];
                let same_is_action = if same.0 == r.0 && same.1 == r.1 {
                    (own_slots[same.2].flags & Slot::ACTION) != 0
                } else {
                    (self.slot_data(same).flags & Slot::ACTION) != 0
                };
                if same_is_action && is_action {
                    // Action override - It should have same id as the slot it is
                    // overriding, but it should reference the SlotManifest for the
                    // this Type.
                    id = same_id;
                } else {
                    return Err(Exception::exception(format!("Duplicate slot name '{}' in '{}'", sm.name, qname)));
                }
            }
            let slot_ref = (r.0, r.1, own_slots.len());
            own_slots.push(SlotData {
                id: id as i32,
                name: sm.name.clone(),
                qname: sm.qname.clone(),
                facets: sm.facets.clone(),
                flags: sm.flags,
                def: sm.def.clone(),
                parent: r,
                type_: slot_type,
                manifest: i,
            });
            if id < working.len() {
                working[id] = slot_ref;
            } else {
                working.push(slot_ref);
            }
            slots_by_name.insert(sm.name.clone(), id);
        }

        let t = &mut self.kits[r.0].types[r.1];
        t.slots = working;
        t.own_slots = own_slots;
        t.slots_by_name = slots_by_name;
        resolved[r.0][r.1] = true;
        Ok(())
    }
}

////////////////////////////////////////////////////////////////
// Kit
////////////////////////////////////////////////////////////////

/// Kit is used to represent a Sedona kit during runtime interaction with Sedona
/// applications.  Derefs to [`KitData`].
#[derive(Clone)]
pub struct Kit {
    schema: Schema,
    k: usize,
}

impl KitData {
    fn new(id: usize, manifest: Arc<KitManifest>) -> Result<KitData> {
        // map TypeManifests to my schema Types
        let mut types = Vec::with_capacity(manifest.types.len());
        let mut types_by_name = HashMap::with_capacity(manifest.types.len() * 3);
        for (i, tm) in manifest.types.iter().enumerate() {
            // sanity checking
            if tm.id != i as i32 {
                return Err(Exception::exception(format!("Mismatched type id: {}", tm.qname)));
            }
            if types_by_name.contains_key(&tm.name) {
                return Err(Exception::exception(format!("Duplicate type name: {}", tm.qname)));
            }

            // add to my lookup tables
            types.push(TypeData {
                id: tm.id,
                name: tm.name.clone(),
                qname: tm.qname.clone(),
                facets: tm.facets.clone(),
                flags: tm.flags,
                base: None,
                slots: Vec::new(),
                own_slots: Vec::new(),
                slots_by_name: HashMap::new(),
            });
            types_by_name.insert(tm.name.clone(), i);
        }
        Ok(KitData {
            id: id as i32,
            name: manifest.name.clone(),
            checksum: manifest.checksum,
            manifest,
            types,
            types_by_name,
        })
    }
}

impl Deref for Kit {
    type Target = KitData;

    fn deref(&self) -> &KitData {
        &self.schema.0.kits[self.k]
    }
}

impl Kit {
    /// containing schema
    pub fn schema(&self) -> &Schema {
        &self.schema
    }

    /// The types by id.
    pub fn types(&self) -> Vec<Type> {
        (0..self.types.len()).map(|t| Type { schema: self.schema.clone(), k: self.k, t }).collect()
    }

    /// Number of types.
    pub fn type_count(&self) -> usize {
        self.types.len()
    }

    /// Get a type by it's unique integer id within this kit.
    pub fn type_at(&self, id: i32) -> Option<Type> {
        if 0 <= id && (id as usize) < self.types.len() {
            Some(Type { schema: self.schema.clone(), k: self.k, t: id as usize })
        } else {
            None
        }
    }

    /// Get a type by it's unique name within this kit.
    pub fn type_named(&self, name: &str) -> Option<Type> {
        self.types_by_name.get(name).map(|&t| Type { schema: self.schema.clone(), k: self.k, t })
    }

    /// The name and checksum as a KitPart.
    pub fn part(&self) -> KitPart {
        KitPart::new(&self.name, self.checksum)
    }
}

impl PartialEq for Kit {
    /// Reference identity: the same kit of the same schema instance.
    fn eq(&self, other: &Kit) -> bool {
        self.schema.same(&other.schema) && self.k == other.k
    }
}

impl Eq for Kit {}

impl fmt::Display for Kit {
    /// Return kit name for toString.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.name)
    }
}

impl fmt::Debug for Kit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Kit({})", self.name)
    }
}

////////////////////////////////////////////////////////////////
// Type
////////////////////////////////////////////////////////////////

/// Type is used to represent a Sedona type during runtime interaction with Sedona
/// applications.  Derefs to [`TypeData`].
#[derive(Clone)]
pub struct Type {
    schema: Schema,
    k: usize,
    t: usize,
}

impl Deref for Type {
    type Target = TypeData;

    fn deref(&self) -> &TypeData {
        &self.schema.0.kits[self.k].types[self.t]
    }
}

impl Type {
    pub const ABSTRACT: i32 = 0x01;
    pub const CONST: i32 = 0x02;
    pub const FINAL: i32 = 0x04;
    pub const INTERNAL: i32 = 0x08;
    pub const PUBLIC: i32 = 0x10;

    pub fn schema(&self) -> &Schema {
        &self.schema
    }

    pub fn kit(&self) -> Kit {
        Kit { schema: self.schema.clone(), k: self.k }
    }

    pub fn manifest(&self) -> &TypeManifest {
        &self.schema.0.kits[self.k].manifest.types[self.t]
    }

    /// base class type
    pub fn base(&self) -> Option<Type> {
        self.base.map(|(k, t)| Type { schema: self.schema.clone(), k, t })
    }

    /// The slots by id; includes inheritance.
    pub fn slots(&self) -> Vec<Slot> {
        self.slots.iter().map(|&r| Slot { schema: self.schema.clone(), r }).collect()
    }

    /// Number of slots, including inherited ones.
    pub fn slot_count(&self) -> usize {
        self.slots.len()
    }

    /// Reference identity: the same type of the same schema instance.
    pub fn same(&self, t: &Type) -> bool {
        self.schema.same(&t.schema) && self.k == t.k && self.t == t.t
    }

    /// Return if this type is assignable to the specified type - t is this or one of this
    /// type's super classes.
    pub fn is(&self, t: &Type) -> bool {
        if !self.schema.same(&t.schema) {
            return false;
        }
        let data = &self.schema.0;
        let mut x = Some((self.k, self.t));
        while let Some(r) = x {
            if r == (t.k, t.t) {
                return true;
            }
            x = data.type_data(r).base;
        }
        false
    }

    /// Return if this type is a Component type.
    pub fn isa_component(&self) -> Result<bool> {
        Ok(match self.schema.type_named("sys::Component")? {
            Some(c) => self.is(&c),
            None => false,
        })
    }

    /// Return if this type was declared 'abstract'
    pub fn is_abstract(&self) -> bool {
        (self.flags & Type::ABSTRACT) != 0
    }

    /// Return true if this type was declared 'public'
    pub fn is_public(&self) -> bool {
        (self.flags & Type::PUBLIC) != 0
    }

    /// Is void bool, byte, short, int, long, float, or double
    pub fn is_primitive(&self) -> bool {
        Type::is_primitive_id(self.id)
    }

    /// Is byte, short, or int
    pub fn is_integer(&self) -> bool {
        self.id == BYTE_ID || self.id == SHORT_ID || self.id == INT_ID
    }

    /// Return if this type matches the specified value instance (`None` is the original's
    /// null, which matches void).
    pub fn is_value(&self, val: Option<&Value>) -> bool {
        if self.k != 0 {
            return false;
        }
        match val {
            None => self.id == VOID_ID,
            Some(val) => val.type_id() == self.id,
        }
    }

    /// Get a slot by id or return `None`.
    pub fn slot_at(&self, id: i32) -> Option<Slot> {
        if 0 <= id && (id as usize) < self.slots.len() {
            Some(Slot { schema: self.schema.clone(), r: self.slots[id as usize] })
        } else {
            None
        }
    }

    /// Get a slot by name or return `None`.
    pub fn slot_named(&self, name: &str) -> Option<Slot> {
        self.slots_by_name.get(name).map(|&id| Slot { schema: self.schema.clone(), r: self.slots[id] })
    }

    /// Get a slot by name; `RuntimeException: Unknown slot <qname>.<name>` if not found
    /// (the original's `slot(name, true)`).
    pub fn slot_checked(&self, name: &str) -> Result<Slot> {
        self.slot_named(name).ok_or_else(|| Exception::runtime(format!("Unknown slot {}.{}", self.qname, name)))
    }

    /// Get a list of the properties.
    pub fn props(&self) -> Vec<Slot> {
        self.slots().into_iter().filter(|s| s.is_prop()).collect()
    }

    /// Get a list of the config properties.
    pub fn config_props(&self) -> Vec<Slot> {
        self.slots().into_iter().filter(|s| s.is_config()).collect()
    }

    /// Get a list of the runtime properties.
    pub fn runtime_props(&self) -> Vec<Slot> {
        self.slots().into_iter().filter(|s| s.is_runtime()).collect()
    }

    /// Convenience for `facet_inherit(name, false)`.
    pub fn facet(&self, name: &str) -> Option<Value> {
        self.facet_inherit(name, false)
    }

    /// Lookup a facet by name or return `None`.  If inherit is true then walk up the
    /// inheritance chain looking for the facet.
    pub fn facet_inherit(&self, name: &str, inherit: bool) -> Option<Value> {
        if let Some(val) = self.facets.get(name) {
            return Some(val.clone());
        }
        if inherit {
            if let Some(base) = self.base() {
                return base.facet_inherit(name, true);
            }
        }
        None
    }

    ////////////////////////////////////////////////////////////////
    // Type Id
    ////////////////////////////////////////////////////////////////

    /// Is void bool, byte, short, int, long, float, or double
    pub fn is_primitive_id(id: i32) -> bool {
        id <= DOUBLE_ID
    }

    /// See [`predefined_id`].
    pub fn predefined_id(qname: &str) -> Result<i32> {
        predefined_id(qname)
    }

    /// See [`predefined_name`].
    pub fn predefined_name(id: i32) -> Result<&'static str> {
        predefined_name(id)
    }
}

/// `Type.predefinedId(qname)`: the id of a predefined type.
pub fn predefined_id(qname: &str) -> Result<i32> {
    Ok(match qname {
        "void" => VOID_ID,
        "bool" => BOOL_ID,
        "byte" => BYTE_ID,
        "short" => SHORT_ID,
        "int" => INT_ID,
        "long" => LONG_ID,
        "float" => FLOAT_ID,
        "double" => DOUBLE_ID,
        "sys::Buf" => BUF_ID,
        "str" => STR_ID, // special case for facets/Buf
        _ => return Err(Exception::illegal_state(format!("Unknown primitive type: {}", qname))),
    })
}

/// `Type.predefinedName(id)`: the name of a predefined type.
pub fn predefined_name(id: i32) -> Result<&'static str> {
    Ok(match id {
        VOID_ID => "void",
        BOOL_ID => "bool",
        BYTE_ID => "byte",
        SHORT_ID => "short",
        INT_ID => "int",
        LONG_ID => "long",
        FLOAT_ID => "float",
        DOUBLE_ID => "double",
        BUF_ID => "sys::Buf",
        STR_ID => "str", // special case for facets/Buf
        _ => return Err(Exception::illegal_state(format!("Unknown primitive type id: {}", id))),
    })
}

impl PartialEq for Type {
    /// Equality based on string qname.
    fn eq(&self, other: &Type) -> bool {
        self.qname == other.qname
    }
}

impl Eq for Type {}

impl PartialOrd for Type {
    fn partial_cmp(&self, other: &Type) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Type {
    /// Compare based on string qname.
    fn cmp(&self, other: &Type) -> Ordering {
        java::compare_to(&self.qname, &other.qname)
    }
}

impl std::hash::Hash for Type {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.qname.hash(state);
    }
}

impl fmt::Display for Type {
    /// Return qualified name for toString.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.qname)
    }
}

impl fmt::Debug for Type {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Type({})", self.qname)
    }
}

////////////////////////////////////////////////////////////////
// Slot
////////////////////////////////////////////////////////////////

/// Slot is used to represent a Sedona slot during runtime interaction with Sedona
/// applications.  Derefs to [`SlotData`].
#[derive(Clone)]
pub struct Slot {
    schema: Schema,
    r: SlotRef,
}

impl Deref for Slot {
    type Target = SlotData;

    fn deref(&self) -> &SlotData {
        self.schema.0.slot_data(self.r)
    }
}

impl Slot {
    // Must be kept in sync with Slot.sedona
    pub const ACTION: i32 = 0x01;
    pub const CONFIG: i32 = 0x02;
    pub const AS_STR: i32 = 0x04;
    pub const OPERATOR: i32 = 0x08;

    pub fn schema(&self) -> &Schema {
        &self.schema
    }

    /// The type which declares this slot (for an inherited slot, the base type).
    pub fn parent(&self) -> Type {
        let (k, t) = self.parent;
        Type { schema: self.schema.clone(), k, t }
    }

    /// The type of the slot's value (the original's `type` field).
    pub fn type_(&self) -> Type {
        let (k, t) = self.type_;
        Type { schema: self.schema.clone(), k, t }
    }

    /// The id of the slot's type: `slot.type.id`.
    pub fn type_id(&self) -> i32 {
        self.schema.0.type_data(self.type_).id
    }

    pub fn manifest(&self) -> &SlotManifest {
        let (k, t) = self.parent;
        &self.schema.0.kits[k].manifest.types[t].slots[self.manifest]
    }

    /// Get default value (`None` for an action).
    pub fn def(&self) -> Option<&Value> {
        self.def.as_ref()
    }

    ////////////////////////////////////////////////////////////////
    // Checking
    ////////////////////////////////////////////////////////////////

    /// Check that the value is valid for this slot, if not then return an
    /// `IllegalArgumentException`.
    pub fn assert_value(&self, val: Option<&Value>) -> Result<()> {
        match self.check_value(val)? {
            None => Ok(()),
            Some(err) => {
                Err(Exception::illegal_argument(format!("Invalid value for slot '{}' ({})", self.qname, err)))
            }
        }
    }

    /// Check that the value is valid for the this slot.  If valid return `None`, otherwise
    /// return error code.
    pub fn check_value(&self, val: Option<&Value>) -> Result<Option<&'static str>> {
        let type_ = self.type_();
        let val = match val {
            None => {
                if type_.id == VOID_ID {
                    return Ok(None);
                }
                return Ok(Some("wrongType"));
            }
            Some(val) => val,
        };

        let type_ok = if self.is_as_str() { matches!(val, Value::Str(_)) } else { type_.is_value(Some(val)) };
        if !type_ok {
            return Ok(Some("wrongType"));
        }

        match val {
            Value::Str(s) => {
                let max = self.facets.geti_or("max", -1)?;
                if max > 0 && java::string_length(s) as i64 >= max as i64 {
                    return Ok(Some("strTooLong"));
                }
                if !val.is_ascii() {
                    return Ok(Some("strNotAscii"));
                }
            }
            Value::Buf(buf) => {
                let max = self.facets.geti_or("max", -1)?;
                if max > 0 && buf.size as i64 > max as i64 {
                    return Ok(Some("bufTooLong"));
                }
            }
            _ => {}
        }
        Ok(None)
    }

    ////////////////////////////////////////////////////////////////
    // Flags
    ////////////////////////////////////////////////////////////////

    pub fn is_prop(&self) -> bool {
        (self.flags & Slot::ACTION) == 0
    }

    pub fn is_action(&self) -> bool {
        (self.flags & Slot::ACTION) != 0
    }

    pub fn is_config(&self) -> bool {
        self.is_prop() && (self.flags & Slot::CONFIG) != 0
    }

    pub fn is_runtime(&self) -> bool {
        self.is_prop() && (self.flags & Slot::CONFIG) == 0
    }

    pub fn is_as_str(&self) -> bool {
        (self.flags & Slot::AS_STR) != 0
    }

    pub fn is_operator(&self) -> bool {
        (self.flags & Slot::OPERATOR) != 0
    }
}

impl PartialEq for Slot {
    /// Reference identity: the same slot object of the same schema instance.  (An
    /// inherited slot is the same object in the base type and in its subtypes.)
    fn eq(&self, other: &Slot) -> bool {
        self.schema.same(&other.schema) && self.r == other.r
    }
}

impl Eq for Slot {}

impl fmt::Display for Slot {
    /// Return qualified name for toString.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.qname)
    }
}

impl fmt::Debug for Slot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Slot({})", self.qname)
    }
}
