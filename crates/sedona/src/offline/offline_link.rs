//! Port of `sedona.offline.OfflineLink`.

use super::offline_app::OfflineApp;
use super::offline_component::CompRef;
use super::Result;
use crate::buf::Buf;
use crate::component::Component;
use crate::schema::Slot;
use crate::util::Exception;
use crate::xml::{XElem, XException, XWriter};

/// OfflineLink models an execution relationship between two slots in an offline
/// application database.
///
/// The components are handles into the app the link belongs to, so the methods that look
/// at the components take the app.  The original's `equals` is reference identity; there
/// is no `PartialEq` here, see [`OfflineApp::link_equivalent`].
#[derive(Debug, Clone)]
pub struct OfflineLink {
    pub from_comp: CompRef,
    pub from_slot: Slot,
    pub to_comp: CompRef,
    pub to_slot: Slot,
}

impl OfflineLink {
    /// Constructor
    pub fn new(from_comp: CompRef, from_slot: Slot, to_comp: CompRef, to_slot: Slot) -> OfflineLink {
        OfflineLink { from_comp, from_slot, to_comp, to_slot }
    }

    /// The original's `toString()`: `<from path>.<slot> -> <to path>.<slot>`.
    pub fn to_display_string(&self, app: &OfflineApp) -> Result<String> {
        Ok(format!(
            "{}.{} -> {}.{}",
            app.path(self.from_comp)?,
            self.from_slot.name,
            app.path(self.to_comp)?,
            self.to_slot.name
        ))
    }

    ////////////////////////////////////////////////////////////////
    // XML IO
    ////////////////////////////////////////////////////////////////

    /// Encode this link to XML format.
    pub fn encode_xml(&self, app: &OfflineApp, out: &mut XWriter<'_>) -> Result<()> {
        let from = format!("{}.{}", app.path(self.from_comp)?, self.from_slot.name);
        let to = format!("{}.{}", app.path(self.to_comp)?, self.to_slot.name);
        out.w("  <link ").attr("from", from).w(" ").attr("to", to).w("/>\n");
        Ok(())
    }

    /// Decode an XML `<link>` element.
    pub fn decode_xml(app: &OfflineApp, xml: &XElem) -> Result<OfflineLink> {
        let from_sig = xml.get("from")?;
        let to_sig = xml.get("to")?;
        let err = |msg: String| XException::new(msg, Some(xml.location()));

        // parse
        let from_dot = from_sig.find('.');
        let to_dot = to_sig.find('.');
        let from_dot = match from_dot {
            Some(i) if i > 0 => i,
            _ => return Err(err(format!("Invalid from component/slot path: {}", from_sig)).into()),
        };
        let to_dot = match to_dot {
            Some(i) if i > 0 => i,
            _ => return Err(err(format!("Invalid to component/slot path: {}", to_sig)).into()),
        };

        let from_path = &from_sig[..from_dot];
        let to_path = &to_sig[..to_dot];
        let from_slot_name = &from_sig[from_dot + 1..];
        let to_slot_name = &to_sig[to_dot + 1..];

        let from = app.lookup_path(from_path);
        let to = app.lookup_path(to_path);
        let from = from.ok_or_else(|| err(format!("Unknown from component: {}", from_path)))?;
        let to = to.ok_or_else(|| err(format!("Unknown to component: {}", to_path)))?;

        let from_type = app.comp(from).type_().clone();
        let to_type = app.comp(to).type_().clone();
        let from_slot = from_type.slot_named(from_slot_name);
        let to_slot = to_type.slot_named(to_slot_name);
        let from_slot = from_slot.ok_or_else(|| err(format!("Unknown from slot: {}.{}", from_type, from_slot_name)))?;
        let to_slot = to_slot.ok_or_else(|| err(format!("Unknown to slot: {}.{}", to_type, to_slot_name)))?;

        Ok(OfflineLink::new(from, from_slot, to, to_slot))
    }

    ////////////////////////////////////////////////////////////////
    // Binary IO
    ////////////////////////////////////////////////////////////////

    /// Save to binary app format.
    pub fn encode_binary(&self, app: &OfflineApp, out: &mut Buf) {
        out.u2(app.comp(self.from_comp).id());
        out.u1(self.from_slot.id);
        out.u2(app.comp(self.to_comp).id());
        out.u1(self.to_slot.id);
    }

    /// Decode from the binary app format.
    pub fn decode_binary(app: &OfflineApp, from_comp_id: i32, input: &mut Buf) -> Result<OfflineLink> {
        let from_slot_id = input.read_u1()?;
        let to_comp_id = input.read_u2()?;
        let to_slot_id = input.read_u1()?;

        let from = app.lookup(from_comp_id);
        let to = app.lookup(to_comp_id);
        let from = from.ok_or_else(|| Exception::io(format!("Invalid link from comp id: {}", from_comp_id)))?;
        let to = to.ok_or_else(|| Exception::io(format!("Invalid link to comp id: {}", to_comp_id)))?;

        let from_slot = app.comp(from).type_().slot_at(from_slot_id);
        let to_slot = app.comp(to).type_().slot_at(to_slot_id);
        let from_slot = from_slot.ok_or_else(|| Exception::io(format!("Invalid link from slot id: {}", from_slot_id)))?;
        let to_slot = to_slot.ok_or_else(|| Exception::io(format!("Invalid link to slot id: {}", to_slot_id)))?;

        Ok(OfflineLink::new(from, from_slot, to, to_slot))
    }
}
