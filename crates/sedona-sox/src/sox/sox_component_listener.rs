//! Port of `sedona.sox.SoxComponentListener`.  Owner: track (c).

use super::SoxComponent;
use std::sync::Arc;

/// SoxComponentListener fires callbacks when SoxComponents are modified.
///
/// Called on the caller's thread (from `update`, `load`, ...) or on the `SoxReceiver`
/// thread (events), never with a component or cache lock held, so it may call back into
/// the component or the client.
pub trait SoxComponentListener: Send + Sync {
    /// Callback when the specified component is modified.  The mask indicates what was
    /// changed (TREE, CONFIG, RUNTIME, or LINKS).
    fn changed(&self, c: &Arc<SoxComponent>, mask: i32);
}
