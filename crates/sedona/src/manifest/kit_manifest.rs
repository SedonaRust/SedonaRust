//! Port of `sedona.manifest.KitManifest`.

use super::TypeManifest;
use crate::depend::Depend;
use crate::kit_part::KitPart;
use crate::util::java;
use crate::util::{Abstime, Result, Version};
use crate::xml::{XElem, XException, XWriter};

/// KitManifest represents the Kit information stored in a specific check summed manifest.
#[derive(Debug, Clone, PartialEq)]
pub struct KitManifest {
    pub name: String,
    pub checksum: i32,
    pub version: Option<Version>,
    pub vendor: Option<String>,
    pub description: Option<String>,
    pub has_natives: bool,
    pub doc: bool,
    pub build_time: Option<Abstime>,
    pub build_host: Option<String>,
    pub depends: Vec<Depend>,
    pub types: Vec<TypeManifest>,
}

impl KitManifest {
    /// Constructor.
    pub fn new(name: &str) -> KitManifest {
        KitManifest {
            name: name.to_string(),
            checksum: 0,
            version: None,
            vendor: None,
            description: None,
            has_natives: false,
            doc: false,
            build_time: None,
            build_host: None,
            depends: Vec::new(),
            types: Vec::new(),
        }
    }

    /// Get the name and checksum as a KitPart.
    pub fn part(&self) -> KitPart {
        KitPart::new(&self.name, self.checksum)
    }

    /// Encode this kit information into an XML document.
    pub fn encode_xml(&self, out: &mut XWriter<'_>) -> Result<()> {
        out.w("<?xml version='1.0'?>\n");
        out.w("<kitManifest\n");
        out.w("   ").attr("name", &self.name).w("\n");
        out.w("   ").attr("checksum", java::int_to_hex_string(self.checksum)).w("\n");
        out.w("   ").attr("hasNatives", self.has_natives).w("\n");
        out.w("   ").attr("doc", self.doc).w("\n");
        if let Some(version) = &self.version {
            out.w("   ").attr("version", version.to_string()).w("\n");
        }
        if let Some(vendor) = &self.vendor {
            out.w("   ").attr("vendor", vendor).w("\n");
        }
        if let Some(description) = &self.description {
            out.w("   ").attr("description", description).w("\n");
        }
        if let Some(build_host) = &self.build_host {
            out.w("   ").attr("buildHost", build_host).w("\n");
        }
        if let Some(build_time) = &self.build_time {
            out.w("   ").attr("buildTime", build_time.encode()).w("\n");
        }
        out.w(">\n");
        out.w("\n");

        out.w("<!-- Dependencies -->\n");
        out.w("<depends>\n");
        for depend in &self.depends {
            depend.encode_xml(out);
        }
        out.w("</depends>\n");
        out.w("\n");

        for t in &self.types {
            t.encode_xml(out)?;
            out.w("\n");
        }

        out.w("</kitManifest>\n");
        Ok(())
    }

    /// The XML document of [`KitManifest::encode_xml`] as bytes.
    pub fn encode_xml_bytes(&self) -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        {
            let mut out = XWriter::new(&mut bytes);
            self.encode_xml(&mut out)?;
            out.close()?;
        }
        Ok(bytes)
    }

    /// Decode this kit information from an XML document.
    pub fn decode_xml(&mut self, xml: &XElem) -> std::result::Result<(), XException> {
        if xml.name() != "kitManifest" {
            return Err(XException::new("Expected root to be <kitManifest>", Some(xml.location())));
        }

        if self.name != xml.get("name")? {
            return Err(XException::new(
                format!("Mismatched name {} != {}", self.name, xml.get("name")?),
                Some(xml.location()),
            ));
        }

        self.checksum = java::parse_long_radix(xml.get("checksum")?, 16)? as i32;
        self.version = xml.get_version_opt("version")?;
        self.vendor = xml.get_opt("vendor").map(|s| s.to_string());
        self.description = xml.get_opt("description").map(|s| s.to_string());
        self.has_natives = xml.getb_or("hasNatives", false)?;
        self.doc = xml.getb_or("doc", false)?;
        self.build_time = xml.get_abstime_opt("buildTime")?;
        self.build_host = xml.get_opt("buildHost").map(|s| s.to_string());

        self.depends = match xml.elem("depends") {
            None => Vec::new(),
            Some(xdepends_top) => {
                let mut depends = Vec::new();
                for xdepend in xdepends_top.elems_named("depend") {
                    depends.push(Depend::decode_xml(xdepend)?);
                }
                depends
            }
        };

        let xtypes = xml.elems_named("type");
        let mut types = Vec::with_capacity(xtypes.len());
        for (i, xtype) in xtypes.iter().enumerate() {
            let tm = TypeManifest::decode_xml(&self.name, xtype)?;
            if tm.id != i as i32 {
                return Err(XException::new("Misaligned type id", Some(xtype.location())));
            }
            types.push(tm);
        }
        self.types = types;
        Ok(())
    }

    /// Decode the XML document into a new KitManfiest instance.
    pub fn from_xml(xml: &XElem) -> std::result::Result<KitManifest, XException> {
        if xml.name() != "kitManifest" {
            return Err(XException::new("Expected root to be <kitManifest>", Some(xml.location())));
        }
        // (the original's "Missing name attribute" check is unreachable: get() throws first)
        let name = xml.get("name")?;
        let mut m = KitManifest::new(name);
        m.decode_xml(xml)?;
        Ok(m)
    }
}
