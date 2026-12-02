//! Port of `sedona.platform.PlatformManifest`.

use super::NativeManifest;
use crate::depend::Depend;
use crate::util::java;
use crate::util::vendor_util;
use crate::util::{Exception, Result};
use crate::xml::{XElem, XException, XWriter};

/// Platform manifest represents the platform information and metadata for a platform.
#[derive(Debug, Clone)]
pub struct PlatformManifest {
    pub id: Option<String>,
    pub vendor: Option<String>,
    pub endian: Option<String>,
    pub arm_double: bool,
    pub ref_size: i32,
    pub block_size: i32,
    pub debug: bool,
    pub test: bool,
    pub native_kits: Vec<Depend>,
    pub native_methods: Vec<NativeManifest>,
    /// The `<manifestIncludes>` element; `None` after decoding a manifest without one.
    pub manifest_includes: Option<XElem>,
}

impl Default for PlatformManifest {
    fn default() -> Self {
        PlatformManifest::new(None)
    }
}

impl PlatformManifest {
    /// `new PlatformManifest(platformId)`: no natives and an empty `<manifestIncludes>`.
    pub fn new(platform_id: Option<&str>) -> PlatformManifest {
        PlatformManifest {
            id: platform_id.map(|s| s.to_string()),
            vendor: None,
            endian: None,
            arm_double: false,
            ref_size: 0,
            block_size: 0,
            debug: false,
            test: false,
            native_kits: Vec::new(),
            native_methods: Vec::new(),
            manifest_includes: Some(XElem::new("manifestIncludes")),
        }
    }

    /// Decode this platform information from an XML document.
    pub fn decode_xml(xml: &XElem) -> std::result::Result<PlatformManifest, XException> {
        if xml.name() != "platformManifest" {
            return Err(XException::new("Expected root to be <platformManifest>", Some(xml.location())));
        }

        let mut m = PlatformManifest::new(None);
        m.id = xml.get_opt("platformId").map(|s| s.to_string());
        m.vendor = Some(xml.get("vendor")?.to_string());
        m.endian = Some(xml.get("endian")?.to_string());
        m.block_size = xml.geti("blockSize")?;
        m.ref_size = xml.geti("refSize")?;
        m.arm_double = xml.getb("armDouble")?;
        m.debug = xml.getb("debug")?;
        m.test = xml.getb("test")?;

        // Native Kits (dependencies)
        for xkit in xml.elem_required("natives")?.elems_named("nativeKit") {
            m.native_kits.push(Depend::parse(xkit.get("depend")?)?);
        }

        // Native Methods
        for xnative_method in xml.elem_required("natives")?.elems_named("nativeMethod") {
            m.native_methods.push(NativeManifest::decode_xml(xnative_method)?);
        }

        // Manifest Includes
        m.manifest_includes = xml.elem("manifestIncludes").cloned();

        Ok(m)
    }

    /// Encode this platform information into an XML document.  Fails with a
    /// `NullPointerException`, as the original does, if there is no manifest includes
    /// element (everything before it has been written by then).
    pub fn encode_xml(&self, out: &mut XWriter<'_>) -> Result<()> {
        out.w("<?xml version='1.0'?>\n");
        out.w("<platformManifest\n");
        if let Some(id) = &self.id {
            out.w("    ").attr("platformId", id).w("\n");
        }
        if let Some(vendor) = &self.vendor {
            out.w("    ").attr("vendor", vendor).w("\n");
        }
        if let Some(endian) = &self.endian {
            out.w("    ").attr("endian", endian).w("\n");
        }
        out.w("    ").attr("blockSize", self.block_size).w("\n");
        out.w("    ").attr("refSize", self.ref_size).w("\n");
        out.w("    ").attr("armDouble", self.arm_double).w("\n");
        out.w("    ").attr("debug", self.debug).w("\n");
        out.w("    ").attr("test", self.test).w("\n");
        out.w(">\n");
        out.w("\n");

        out.w("<!-- Natives -->\n");
        out.w("<natives>\n");

        // native kits (dependencies)
        for native_kit in &self.native_kits {
            out.w("  ").w("<nativeKit ").attr("depend", native_kit.to_string()).w(" />\n");
        }
        out.w("\n");

        // native methods
        for native_method in &self.native_methods {
            native_method.encode_xml(out);
        }
        out.w("</natives>").nl().nl();

        // Manifest Includes
        match &self.manifest_includes {
            Some(manifest_includes) => manifest_includes.write(out),
            None => return Err(Exception::bare("java.lang.NullPointerException")),
        }
        out.nl();

        out.w("</platformManifest>\n");
        Ok(())
    }

    /// The XML document of [`PlatformManifest::encode_xml`] as bytes.
    pub fn encode_xml_bytes(&self) -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        {
            let mut out = XWriter::new(&mut bytes);
            self.encode_xml(&mut out)?;
            out.close()?;
        }
        Ok(bytes)
    }

    /// Validates the given platform manifest to see if it would be valid in a PAR file.
    /// The following checks are done and an error is returned if any one of them fails.
    ///
    /// 1. manifest cannot be `None`
    /// 2. `manifest.id` cannot be `None`
    /// 3. `manifest.vendor` cannot be `None`
    /// 4. `vendor_util::check_vendor_name` validates
    /// 5. `vendor_util::check_platform_prefix` validates
    /// 6. The manifest id must be less than 128 characters long
    pub fn validate(manifest: Option<&PlatformManifest>) -> Result<()> {
        let manifest = manifest.ok_or_else(|| Exception::exception("null manifest"))?;
        let id = manifest.id.as_deref().ok_or_else(|| Exception::exception("manifest doesn't specify a platform id"))?;
        let vendor =
            manifest.vendor.as_deref().ok_or_else(|| Exception::exception("manifest doesn't specify a vendor"))?;
        vendor_util::check_vendor_name(vendor)?;
        vendor_util::check_platform_prefix(vendor, Some(id))?;
        let len = java::string_length(id);
        if len >= 128 {
            return Err(Exception::exception(format!(
                "platform id '{}' must be less than 128 characters long: {}",
                id, len
            )));
        }
        Ok(())
    }

    fn scheme_elems(&self) -> Vec<&XElem> {
        self.manifest_includes
            .as_ref()
            .and_then(|includes| includes.elem("schemes"))
            .map(|xschemes| xschemes.elems_named("scheme"))
            .unwrap_or_default()
    }

    /// Checks the manifest includes to see if scheme information is present, and returns a
    /// list of schemes the platform declares that it implements.  The list may be empty if
    /// no schemes are declared.
    pub fn get_schemes(&self) -> std::result::Result<Vec<String>, XException> {
        self.scheme_elems().iter().map(|x| x.get("id").map(|s| s.to_string())).collect()
    }

    /// Return true if the platform declares that it implements the given scheme.
    pub fn implements_scheme(&self, scheme: &str) -> std::result::Result<bool, XException> {
        Ok(self.get_schemes()?.iter().any(|s| s == scheme))
    }

    /// Get the XElem for the scheme with the given id, or `None` if the scheme is not
    /// implemented by this platform.
    pub fn get_scheme_elem(&self, id: &str) -> std::result::Result<Option<&XElem>, XException> {
        for x in self.scheme_elems() {
            if x.get("id")? == id {
                return Ok(Some(x));
            }
        }
        Ok(None)
    }
}
