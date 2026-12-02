//! Port of `sedona.platform.NativeManifest`.

use crate::xml::{XElem, XException, XWriter};

/// NativeManifest represents the Native method information stored in a PlatformManifest.
/// (The original's back pointer to the platform manifest is not kept.)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeManifest {
    pub qname: String,
    pub native_id: String,
}

impl NativeManifest {
    pub fn new(qname: &str, native_id: &str) -> NativeManifest {
        NativeManifest { qname: qname.to_string(), native_id: native_id.to_string() }
    }

    pub fn encode_xml(&self, out: &mut XWriter<'_>) {
        out.w("  <nativeMethod ").attr("qname", &self.qname).w(" ").attr("id", &self.native_id).w(" />\n");
    }

    pub fn decode_xml(xml: &XElem) -> Result<NativeManifest, XException> {
        let qname = xml.get("qname")?;
        let native_id = xml.get("id")?;
        Ok(NativeManifest::new(qname, native_id))
    }
}
