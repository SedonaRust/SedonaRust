//! Port of `sedona.dasp.DaspAcceptor`.  Owner: track (a).

use super::DaspOptions;

/// DaspAcceptor is responsible for authenticating server sessions.
pub trait DaspAcceptor: Send + Sync {
    /// Return the user credentials digest which is the the SHA-1 hash of "user:pass".  If
    /// user doesn't exist return `None`.
    fn credentials(&self, user: &str) -> Option<Vec<u8>>;

    /// Get the options to use for server sessions.  The default implementation returns
    /// `Env.getProperties()` which maps "/lib/sedona.properties".  Option property keys:
    ///   - dasp.idealMax: ideal packet size in bytes
    ///   - dasp.absMax: absolute packet size in bytes
    ///   - dasp.receiveTimeout: receive timeout in ms
    ///   - dasp.socketQueueMax: max size of per socket queue
    ///   - dasp.sessionQueueMax: max size of per session queue
    fn options(&self) -> DaspOptions {
        DaspOptions::env()
    }
}
