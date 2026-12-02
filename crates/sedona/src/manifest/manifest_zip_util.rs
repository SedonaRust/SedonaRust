//! Port of `sedona.manifest.ManifestZipUtil`.

use super::KitManifest;
use crate::kit_part::KitPart;
use crate::util::zip::ZipInputStream;
use crate::xml::{XException, XParser};

/// `extract(zipped, part)`: the manifest of one kit part, `None` if it is not there.
pub fn extract_one(zipped: &[u8], part: &KitPart) -> Option<KitManifest> {
    extract(zipped, std::slice::from_ref(part)).into_iter().next().flatten()
}

/// Find the manifests of the given kit parts in a zip of manifest files: entries named
/// `{part}.xml`, in any directory.  The result has one element per part, `None` where no
/// manifest was found.  Reading stops silently at the first entry that cannot be read or
/// decoded.
///
/// If only looking for one manifest, and no zipped entry is found, the data is assumed to
/// be not a zip file but a plain XML file.
pub fn extract(zipped: &[u8], parts: &[KitPart]) -> Vec<Option<KitManifest>> {
    // the original's LinkedHashMap: file name -> manifest, in first-insertion order
    let mut map: Vec<(String, Option<KitManifest>)> = Vec::new();
    for part in parts {
        let filename = format!("{}.xml", part);
        if !map.iter().any(|(k, _)| *k == filename) {
            map.push((filename, None));
        }
    }

    let mut zin = ZipInputStream::new(zipped);
    let mut found = 0;
    while found != parts.len() {
        let (entry, unzipped) = match zin.next_entry() {
            Ok(Some(next)) => next,
            _ => break,
        };
        let filename = match entry.name.rfind('/') {
            Some(slash) => &entry.name[slash + 1..],
            None => entry.name.as_str(),
        };
        if let Some(slot) = map.iter_mut().find(|(k, _)| k == filename) {
            found += 1;
            match parse(unzipped) {
                Ok(km) => slot.1 = Some(km),
                Err(_) => break, // Empty catch blocks are EVIL!!!!
            }
        }
    }

    // If only looking for one manifest, and no zipped entries found,
    // assume 'zipped' arg is not a zip file, but a plain XML file;
    // open it as regular stream and create KitManifest instance
    if parts.len() == 1 && found == 0 {
        match parse(zipped.to_vec()) {
            Ok(km) => map[0].1 = Some(km),
            Err(e) => println!("  Error parsing file '{}': {}", map[0].0, e.to_java_string()),
        }
    }

    let mut manifests: Vec<Option<KitManifest>> = map.into_iter().map(|(_, km)| km).collect();
    manifests.resize(parts.len(), None);
    manifests
}

fn parse(xml: Vec<u8>) -> Result<KitManifest, XException> {
    KitManifest::from_xml(&XParser::from_bytes("manifest", xml).parse()?)
}
