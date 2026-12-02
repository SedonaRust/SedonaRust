//! Port of `sedona.manifest.KitChecksum`.

use super::{KitManifest, SlotManifest, TypeManifest};
use crate::facets::Facets;
use crate::util::crc32::Crc32;
use crate::util::java;
use crate::util::Result;
use crate::value::Value;

/// KitChecksum is used to compute the kit schema checksum.
#[derive(Default)]
pub struct KitChecksum {
    crc: Crc32,
}

impl KitChecksum {
    pub fn new() -> KitChecksum {
        KitChecksum { crc: Crc32::new() }
    }

    /// The CRC-32 over the schema relevant parts of the manifest: kit name, and for each
    /// type its id, name, facets (sorted by key), slot count, base and slots (declared id,
    /// name, facets, type, flags, default).  Fails where a value has no string encoding.
    pub fn compute(&mut self, kit: &KitManifest) -> Result<i32> {
        self.crc.reset();
        self.update_kit(kit)?;
        Ok(self.crc.value() as i32)
    }

    fn update_kit(&mut self, kit: &KitManifest) -> Result<()> {
        self.update_str(Some(&kit.name));
        self.update_int(kit.types.len() as i32);
        for t in &kit.types {
            self.update_type(t)?;
        }
        Ok(())
    }

    fn update_type(&mut self, t: &TypeManifest) -> Result<()> {
        self.update_int(t.id);
        self.update_str(Some(&t.name));
        self.update_facets(&t.facets)?;
        self.update_int(t.slots.len() as i32);
        self.update_str(t.base.as_deref());
        for s in &t.slots {
            self.update_slot(s)?;
        }
        Ok(())
    }

    fn update_slot(&mut self, s: &SlotManifest) -> Result<()> {
        self.update_int(s.declared_id);
        self.update_str(Some(&s.name));
        self.update_facets(&s.facets)?;
        self.update_str(Some(&s.type_name));
        self.update_int(s.flags);
        self.update_value(s.def.as_ref())
    }

    fn update_facets(&mut self, facets: &Facets) -> Result<()> {
        let mut keys = facets.keys();
        keys.sort_by(|a, b| java::compare_to(a, b));
        for key in keys {
            self.update_str(Some(&key));
            self.update_value(facets.get(&key))?;
        }
        Ok(())
    }

    fn update_value(&mut self, v: Option<&Value>) -> Result<()> {
        if let Some(v) = v {
            let s = v.encode_string()?;
            self.update_str(Some(&s));
        }
        Ok(())
    }

    fn update_str(&mut self, x: Option<&str>) {
        self.crc.update(x.unwrap_or("<<null>>").as_bytes());
    }

    fn update_int(&mut self, x: i32) {
        self.crc.update(&x.to_be_bytes());
    }
}
