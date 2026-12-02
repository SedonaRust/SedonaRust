//! Port of `sedona.sox.ISoxComm` and `ISoxComm.TransferListener`.  Owner: track (c).
//!
//! The transport behind a `SoxClient` (`setComm` makes it pluggable; the only
//! implementation in the tree is `SoxExchange`).  Shared as `Arc<dyn ISoxComm>`.
//!
//! The Java overloads `request(Msg)` / `request(Msg[])` are `request` / `requests`.  The
//! requests are taken by value: the exchange stamps their reply numbers and keeps them
//! until the responses arrive.

use super::{Msg, SoxClient, SoxComponent, SoxFile};
use crate::dasp::{DaspOptions, DaspSession};
use crate::error::Result;
use crate::java::JavaProperties;
use std::sync::Arc;

/// `ISoxComm.TransferListener`: file transfer progress (called on the caller's thread for
/// puts and on the `SoxReceiver` thread for gets).
pub trait TransferListener: Send + Sync {
    fn progress(&self, bytes_transfered: i32, bytes_total: i32);
}

/// See the module documentation.
pub trait ISoxComm: Send + Sync {
    /// Send a single message and do not wait for any response.
    fn send(&self, buf: &Msg) -> Result<()>;

    /// Send a single request and wait for the response.
    fn request(&self, req: Msg) -> Result<Msg>;

    /// Send a batch of requests and wait for the responses (same order).
    fn requests(&self, req: Vec<Msg>) -> Result<Vec<Msg>>;

    /// Connect to the remote Sedona server using the parameters passed to the constructor.
    fn connect(&self, options: Option<&DaspOptions>) -> Result<()>;

    /// Return the SoxClient for interpreting the object model (`None` once the client is
    /// gone).
    fn client(&self) -> Option<SoxClient>;

    /// Return the underlying DaspSession or `None` if closed.
    fn session(&self) -> Option<Arc<DaspSession>>;

    /// Return the local sessionId or -1 if closed.
    fn local_id(&self) -> i32;

    /// Return the remote sessionId or -1 if closed.
    fn remote_id(&self) -> i32;

    /// Is this session currently closed?
    fn is_closed(&self) -> bool;

    /// Close this session.
    ///
    /// If this comm is implemented with a session-queued DaspSocket, this call will close
    /// the DaspSession.  If it is backed by a socket-queued DaspSession, it will leave the
    /// session open, as it may be used by multiple entities.
    fn close(&self);

    /// Read the specified URI into the given file with the specified headers.  Return the
    /// response headers.  Standard headers:
    ///   - chunkSize: client's preference for chunk size in bytes
    fn get_file(
        &self,
        uri: &str,
        file: Box<dyn SoxFile>,
        headers: Option<JavaProperties>,
        listener: Option<Arc<dyn TransferListener>>,
    ) -> Result<JavaProperties>;

    /// Write the file specified URI using the contents of the given SoxFile with the
    /// specified headers.  Return the response headers.  Standard headers:
    ///   - chunkSize: client's preference for chunk size in bytes
    ///   - staged: true to put as staged file (defaults to false)
    fn put_file(
        &self,
        uri: &str,
        file: Box<dyn SoxFile>,
        headers: Option<JavaProperties>,
        listener: Option<Arc<dyn TransferListener>>,
    ) -> Result<JavaProperties>;

    /// Does this ISoxComm have an underlying subscription for this SoxComponent?
    fn is_subscribed(&self, c: &SoxComponent) -> bool;
}
