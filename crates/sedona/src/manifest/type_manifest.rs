//! Port of `sedona.manifest.TypeManifest`.

use super::SlotManifest;
use crate::facets::Facets;
use crate::schema::Type;
use crate::util::Result;
use crate::xml::{XElem, XException, XWriter};

/// TypeManifest represents the Type information stored in a specific check summed
/// manifest.
#[derive(Debug, Clone, PartialEq)]
pub struct TypeManifest {
    /// Name of the parent kit (the original's `kit.name`).
    pub kit_name: String,
    /// for this checksummed kit
    pub id: i32,
    /// simple name
    pub name: String,
    /// qualified name
    pub qname: String,
    /// facets metadata
    pub facets: Facets,
    /// base type qname
    pub base: Option<String>,
    /// type flags.  Only flags currently encoded are ABSTRACT, and PUBLIC/INTERNAL
    pub flags: i32,
    /// size on a 32-bit platform
    pub sizeof: i32,
    /// declared slots
    pub slots: Vec<SlotManifest>,
}

impl TypeManifest {
    /// `new TypeManifest(kit, id, name, facets, base, sizeof, flags)`; the kit is given by
    /// its name.  No facets is `Facets.empty`; given facets become read-only.  The slots
    /// start out empty.
    pub fn new(
        kit_name: &str,
        id: i32,
        name: &str,
        facets: Option<Facets>,
        base: Option<&str>,
        sizeof: i32,
        flags: i32,
    ) -> TypeManifest {
        TypeManifest {
            kit_name: kit_name.to_string(),
            id,
            name: name.to_string(),
            qname: format!("{}::{}", kit_name, name),
            facets: facets.unwrap_or_default().ro(),
            base: base.map(|s| s.to_string()),
            sizeof,
            flags,
            slots: Vec::new(),
        }
    }

    pub fn is_primitive(&self) -> bool {
        self.kit_name == "sys" && Type::is_primitive_id(self.id)
    }

    /// Encode this type into a XML document.
    pub fn encode_xml(&self, out: &mut XWriter<'_>) -> Result<()> {
        out.w(format!("<!-- {} -->\n", self.qname));
        out.w("<type ").attr("id", self.id).w(" ").attr("name", &self.name).w(" ").attr("sizeof", self.sizeof);
        let flag_str = TypeManifest::flags_to_string(self.flags);
        if !flag_str.is_empty() {
            out.w(" ").attr("flags", flag_str);
        }
        if let Some(base) = &self.base {
            out.w(" ").attr("base", base);
        }
        out.w(">\n");
        if !self.facets.is_empty() {
            self.facets.encode_xml(out, 2)?;
        }
        for slot in &self.slots {
            slot.encode_xml(out)?;
        }
        out.w("</type>\n");
        Ok(())
    }

    /// Decode this type information from a XML document.  `kit_name` is the name of the
    /// kit being decoded.
    pub fn decode_xml(kit_name: &str, xml: &XElem) -> std::result::Result<TypeManifest, XException> {
        let id = xml.geti("id")?;
        let name = xml.get("name")?;
        let base = xml.get_opt("base");
        let facets = Facets::decode_xml(xml.elem("facets"))?;
        let size = xml.geti_or("sizeof", -1)?;
        let flags = TypeManifest::string_to_flags(xml.get_or("flags", ""));
        let mut t = TypeManifest::new(kit_name, id, name, Some(facets), base, size, flags);

        let xslots = xml.elems_named("slot");
        t.slots.reserve(xslots.len());
        for (i, xslot) in xslots.iter().enumerate() {
            let s = SlotManifest::decode_xml(&t.qname, xslot)?;
            if s.declared_id != i as i32 {
                return Err(XException::new("Misaligned declared slot ids", Some(xslot.location())));
            }
            t.slots.push(s);
        }
        Ok(t)
    }

    /// Convert bitmask for type flags to ASCII string.
    pub fn flags_to_string(flags: i32) -> String {
        let mut sb = String::new();
        if (flags & Type::ABSTRACT) != 0 {
            sb.push('a');
        }
        if (flags & Type::INTERNAL) != 0 {
            sb.push('i');
        }
        sb
    }

    /// Convert a string representation of the flags bitmask back to an int.
    pub fn string_to_flags(s: &str) -> i32 {
        let mut flags = 0;
        let mut is_public = true;
        for ch in s.chars() {
            match ch {
                'a' => flags |= Type::ABSTRACT,
                'i' => {
                    flags |= Type::INTERNAL;
                    is_public = false;
                }
                _ => {}
            }
        }
        if is_public {
            flags |= Type::PUBLIC;
        }
        flags
    }
}
