//! Port of `sedona.manifest.SlotManifest`.

use crate::facets::Facets;
use crate::schema::{predefined_id, Slot};
use crate::util::Result;
use crate::value::Value;
use crate::xml::{XElem, XException, XWriter};

/// SlotManifest represents the Slot information stored in a specific check summed
/// manifest.
#[derive(Debug, Clone, PartialEq)]
pub struct SlotManifest {
    /// Qualified name of the declaring type (the original's `parent.qname`).
    pub parent_qname: String,
    pub declared_id: i32,
    pub name: String,
    pub qname: String,
    /// type qname (the original's `type`)
    pub type_name: String,
    /// facets metadata
    pub facets: Facets,
    /// runtime reflective flags
    pub flags: i32,
    /// default value
    pub def: Option<Value>,
}

impl SlotManifest {
    /// `new SlotManifest(parent, declaredId, name, facets, type, flags, def)`; the parent
    /// type is given by its qualified name.  No facets is `Facets.empty`; given facets
    /// become read-only.
    pub fn new(
        parent_qname: &str,
        declared_id: i32,
        name: &str,
        facets: Option<Facets>,
        type_name: &str,
        flags: i32,
        def: Option<Value>,
    ) -> SlotManifest {
        SlotManifest {
            parent_qname: parent_qname.to_string(),
            declared_id,
            name: name.to_string(),
            qname: format!("{}.{}", parent_qname, name),
            facets: facets.unwrap_or_default().ro(),
            type_name: type_name.to_string(),
            flags,
            def,
        }
    }

    /// Encode this slot into an XML document.
    pub fn encode_xml(&self, out: &mut XWriter<'_>) -> Result<()> {
        out.w("  <slot ").attr("id", self.declared_id).w(" ").attr("name", &self.name).w(" ").attr("type", &self.type_name);
        let f = SlotManifest::flags_to_string(self.flags);
        if !f.is_empty() {
            out.w(" ").attr("flags", f);
        }
        if let Some(def) = &self.def {
            out.w(" ");
            out.attr("default", def.encode_string()?);
        }
        if self.facets.is_empty() {
            out.w("/>\n");
        } else {
            out.w(">\n");
            self.facets.encode_xml(out, 4)?;
            out.w("  </slot>\n");
        }
        Ok(())
    }

    /// Decode this slot information from an XML document.  `parent_qname` is the
    /// qualified name of the type being decoded.
    pub fn decode_xml(parent_qname: &str, xml: &XElem) -> std::result::Result<SlotManifest, XException> {
        let id = xml.geti("id")?;
        let name = xml.get("name")?;
        let type_name = xml.get("type")?;
        let flags = SlotManifest::string_to_flags(xml.get_or("flags", ""));

        let mut def = None;
        if (flags & Slot::AS_STR) != 0 {
            def = Some(Value::str(xml.get_or("default", "")));
        } else if (flags & Slot::ACTION) == 0 {
            let type_id = predefined_id(type_name)?;
            let mut d = Value::default_for_type(type_id)?;
            if let Some(def_str) = xml.get_opt("default") {
                d = d.decode_string(def_str)?;
            }
            def = Some(d);
        }

        let facets = Facets::decode_xml(xml.elem("facets"))?;

        Ok(SlotManifest::new(parent_qname, id, name, Some(facets), type_name, flags, def))
    }

    /// Convert bitmask flags to string format; we use a single ASCII char per bit flag.
    pub fn flags_to_string(flags: i32) -> String {
        let mut s = String::new();
        if (flags & Slot::ACTION) != 0 {
            s.push('a');
        }
        if (flags & Slot::CONFIG) != 0 {
            s.push('c');
        }
        if (flags & Slot::AS_STR) != 0 {
            s.push('s');
        }
        if (flags & Slot::OPERATOR) != 0 {
            s.push('o');
        }
        s
    }

    /// Convert string flag format back to bit flags.  An unknown flag prints a `WARNING`
    /// line on standard output.
    pub fn string_to_flags(s: &str) -> i32 {
        let mut flags = 0;
        for ch in s.chars() {
            match ch {
                'a' => flags |= Slot::ACTION,
                'c' => flags |= Slot::CONFIG,
                's' => flags |= Slot::AS_STR,
                'o' => flags |= Slot::OPERATOR,
                _ => println!("WARNING: unknown flag: {}", ch),
            }
        }
        flags
    }
}
