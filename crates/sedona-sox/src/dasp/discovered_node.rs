//! Port of `sedona.dasp.DiscoveredNode`.  Owner: track (a).

use crate::java::inet;
use std::fmt;
use std::net::IpAddr;

/// Encapsulates information from a discovered node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredNode {
    /// Inet address of host
    pub(crate) addr: IpAddr,
    /// Platform ID of host (`null` when the response had no PLATFORM_ID header).
    pub(crate) platform_id: Option<String>,
}

impl DiscoveredNode {
    pub(crate) fn new(host: IpAddr, plat: Option<String>) -> DiscoveredNode {
        DiscoveredNode { addr: host, platform_id: plat }
    }

    /// Get the address of the host.
    pub fn addr(&self) -> IpAddr {
        self.addr
    }

    /// Get the platform ID of the host.
    pub fn platform_id(&self) -> Option<&str> {
        self.platform_id.as_deref()
    }
}

impl fmt::Display for DiscoveredNode {
    /// `"DiscoveredNode : " + addr + " (" + platformId + ")"`
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "DiscoveredNode : {} ({})",
            inet::to_string(Some(self.addr)),
            self.platform_id.as_deref().unwrap_or("null")
        )
    }
}
