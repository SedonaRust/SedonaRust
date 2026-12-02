//! Port of `sedona.sox.SoxUtil`.  Owner: track (c).
//!
//! Holds the schema and version of a session and applies tree / property / link messages
//! to `SoxComponent`s.  `Clone` is cheap (handles and `Arc`s): `SoxClient` keeps its
//! `SoxUtil` in a mutex and clones it out before calling `apply`, so no client lock is held
//! while listeners run.

use super::msg::{jchar, rd};
use super::sox_client::SoxClientShared;
use super::{Msg, SoxComponent, VersionInfo};
use crate::error::{Error, Result};
use sedona::util::java::int_to_hex_string;
use sedona::{Component, Link, Schema, Type};
use std::sync::{Arc, Weak};

/// See the module documentation.
#[derive(Clone, Default)]
pub struct SoxUtil {
    /// `None` for a `SoxUtil` made with the public constructor: components it creates
    /// have no client.
    pub(crate) client: Option<Weak<SoxClientShared>>,
    pub(crate) schema: Option<Schema>,
    pub(crate) version: Option<Arc<VersionInfo>>,
}

impl SoxUtil {
    /// `new SoxUtil(Schema, VersionInfo)`
    pub fn new(s: Schema, v: Option<Arc<VersionInfo>>) -> SoxUtil {
        SoxUtil { client: None, schema: Some(s), version: v }
    }

    /// `new SoxUtil(SoxClient)`, from the client's weak self reference (in its constructor).
    pub(crate) fn for_shared(c: Weak<SoxClientShared>) -> SoxUtil {
        SoxUtil { client: Some(c), schema: None, version: None }
    }

    pub fn get_schema(&self) -> Option<Schema> {
        self.schema.clone()
    }
    pub fn set_schema(&mut self, s: Option<Schema>) {
        self.schema = s;
    }
    pub fn get_version(&self) -> Option<Arc<VersionInfo>> {
        self.version.clone()
    }
    pub fn set_version(&mut self, v: Option<Arc<VersionInfo>>) {
        self.version = v;
    }

    /// Given a component read or event message then apply the changes to our SoxComponent
    /// cache.  With no cached component only a `'t'` message creates one; anything else is
    /// ignored (`None`).  An unknown category prints `WARNING: apply of unknown category`.
    pub fn apply(&self, msg: &mut Msg, comp_id: i32, what: i32, c: Option<Arc<SoxComponent>>) -> Result<Option<Arc<SoxComponent>>> {
        let c = match c {
            None => {
                // if we have a 't' message, then we can create the component, otherwise we
                // ignore
                if what == 't' as i32 {
                    return Ok(Some(self.apply_tree_new(msg, comp_id)?));
                }
                return Ok(None);
            }
            Some(c) => c,
        };

        // handle apply for existing component
        match u8::try_from(what).map(|b| b as char).unwrap_or('\0') {
            't' => self.apply_tree_cached(msg, &c)?,
            'c' => self.apply_props(msg, &c, 'c' as i32, false)?,
            'r' => self.apply_props(msg, &c, 'r' as i32, false)?,
            'C' => self.apply_props(msg, &c, 'c' as i32, true)?,
            'R' => self.apply_props(msg, &c, 'r' as i32, true)?,
            'l' => self.apply_links(msg, &c)?,
            _ => jprintln!("WARNING: apply of unknown category: {} 0x{}", jchar(what), int_to_hex_string(what)),
        }
        Ok(Some(c))
    }

    fn schema_or_npe(&self) -> Result<&Schema> {
        self.schema
            .as_ref()
            .ok_or_else(|| Error::null_pointer("Cannot invoke \"sedona.Schema.kit(int)\" because \"this.schema\" is null"))
    }

    /// `Kit kit = schema.kit(msg.u1()); Type type = kit.type(msg.u1());`.  Like
    /// `Schema.kit(int)` and `Kit.type(int)`, an out-of-range type id gives `None`; an
    /// out-of-range kit id is the original's `NullPointerException` on `kit.type(..)`
    /// (thrown after the type id byte is read, since Java evaluates the argument first).
    /// `kit` is local variable 3 in both callers (sedona.jar has no local variable table).
    fn read_type(&self, msg: &mut Msg) -> Result<Option<Type>> {
        let schema = self.schema_or_npe()?;
        let kit = schema.kit_at(rd(msg.read_u1())?);
        let type_id = rd(msg.read_u1())?;
        match kit {
            Some(kit) => Ok(kit.type_at(type_id)),
            None => Err(Error::null_pointer("Cannot invoke \"sedona.Kit.type(int)\" because \"<local3>\" is null")),
        }
    }

    /// Apply a tree message for a new component (`NullPointerException("null type")` from
    /// the `Component` constructor for an unknown type).
    pub(crate) fn apply_tree_new(&self, msg: &mut Msg, comp_id: i32) -> Result<Arc<SoxComponent>> {
        let type_ = self.read_type(msg)?.ok_or_else(|| Error::null_pointer("null type"))?;
        // the client (a weak self reference while it is being constructed) or none
        let client = self.client.as_ref().and_then(|c| c.upgrade());
        let c = SoxComponent::with_client(client, comp_id, type_);
        self.apply_tree(msg, &c)?;
        Ok(c)
    }

    /// Apply a tree message for an existing cached component (prints
    /// `ERROR: Component has changed type!` and a stack dump if the type differs, including
    /// an unknown type, then applies the tree anyway).
    pub(crate) fn apply_tree_cached(&self, msg: &mut Msg, c: &Arc<SoxComponent>) -> Result<()> {
        let type_ = self.read_type(msg)?;
        if type_.as_ref() != Some(&c.type_()) {
            // TODO
            jprintln!("ERROR: Component has changed type!");
            jeprintln!("java.lang.Exception: Stack trace");
        }
        self.apply_tree(msg, c)
    }

    /// Common code for applyTreeNew() and applyTreeCached(); fires TREE.
    pub(crate) fn apply_tree(&self, msg: &mut Msg, c: &Arc<SoxComponent>) -> Result<()> {
        let name = rd(msg.read_str())?;
        c.lock().name = Some(name);
        let parent = rd(msg.read_u2())?;
        c.lock().parent = parent;
        let permissions = rd(msg.read_u1())?;
        c.lock().permissions = permissions;
        let n = rd(msg.read_u1())?;
        let mut children = Vec::with_capacity(n as usize);
        for _ in 0..n {
            children.push(rd(msg.read_u2())?);
        }
        c.set_children(children)?;
        c.fire_changed(SoxComponent::TREE);
        Ok(())
    }

    /// Apply a config/runtime props message for an existing component; fires CONFIG or
    /// RUNTIME.
    pub(crate) fn apply_props(&self, msg: &mut Msg, c: &Arc<SoxComponent>, what: i32, operator_only: bool) -> Result<()> {
        let slots = c.type_().slots();
        for slot in slots {
            if !slot.is_prop() {
                continue;
            }
            if operator_only && !slot.is_operator() {
                continue;
            }
            if if what == 'c' as i32 { slot.is_runtime() } else { slot.is_config() } {
                continue;
            }
            let mut st = c.lock();
            let cur = st.get(&slot).cloned().ok_or_else(|| {
                Error::null_pointer("Cannot invoke \"sedona.Value.decodeBinary(sedona.Buf)\" because the return value of \"sedona.sox.SoxComponent.get(sedona.Slot)\" is null")
            })?;
            let val = cur.decode_binary(msg)?;
            st.set(&slot, Some(val))?;
        }
        c.fire_changed(if what == 'c' as i32 { SoxComponent::CONFIG } else { SoxComponent::RUNTIME });
        Ok(())
    }

    /// Apply a links message for an existing component; fires LINKS.
    pub(crate) fn apply_links(&self, msg: &mut Msg, c: &Arc<SoxComponent>) -> Result<()> {
        let mut acc = Vec::new();
        loop {
            let from_comp_id = rd(msg.read_u2())?;
            if from_comp_id == 0xffff || from_comp_id < 0 {
                break;
            }
            let from_slot_id = rd(msg.read_u1())?;
            let to_comp_id = rd(msg.read_u2())?;
            let to_slot_id = rd(msg.read_u1())?;
            acc.push(Link::new(from_comp_id, from_slot_id, to_comp_id, to_slot_id));
        }
        c.lock().links = acc;
        c.fire_changed(SoxComponent::LINKS);
        Ok(())
    }
}
