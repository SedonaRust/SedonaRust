//! Port of `sedona.sox.VersionInfo`.  Owner: track (c).

use super::KitVersion;
use crate::java::JavaProperties;
use sedona::util::java::int_to_hex_string;
use std::io::Write;

/// VersionInfo models all the version information about a sox device obtained by the
/// version and versionMore requests.  Shared read-only (`Arc<VersionInfo>`) once
/// `SoxClient::read_version` has filled `props`.
#[derive(Debug, Clone)]
pub struct VersionInfo {
    /// platform id
    pub platform_id: String,
    /// scode flags (see SCode.scodeXXX)
    pub scode_flags: i32,
    /// kit versions (treat as readonly)
    pub kits: Vec<KitVersion>,
    /// name/value pairs (treat as readonly); printed in `Properties` order
    pub props: JavaProperties,
}

impl VersionInfo {
    pub fn new(platform_id: &str, scode_flags: i32, kits: Vec<KitVersion>) -> VersionInfo {
        VersionInfo { platform_id: platform_id.to_string(), scode_flags, kits, props: JavaProperties::new() }
    }

    /// `dump()` to stdout.
    pub fn dump(&self) {
        let mut out = Vec::new();
        let _ = self.dump_to(&mut out);
        let stdout = std::io::stdout();
        let mut lock = stdout.lock();
        let _ = lock.write_all(&out);
        let _ = lock.flush();
    }

    /// The same lines into `out` (for tests).
    pub fn dump_to(&self, out: &mut dyn Write) -> std::io::Result<()> {
        writeln!(out, "VersionInfo")?;
        writeln!(out, "  platformId: {}", self.platform_id)?;
        writeln!(out, "  scodeFlags: 0x{}", int_to_hex_string(self.scode_flags))?;
        writeln!(out, "  kits [{}]:", self.kits.len())?;
        for k in &self.kits {
            writeln!(out, "    {}", k)?;
        }
        writeln!(out, "  props [{}]:", self.props.size())?;
        for (k, v) in self.props.entries() {
            writeln!(out, "    {} = {}", k, v)?;
        }
        Ok(())
    }
}
