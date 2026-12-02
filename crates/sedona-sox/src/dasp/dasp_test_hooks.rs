//! Port of `sedona.dasp.DaspTestHooks`.  Owner: track (a).
//!
//! The Java class is subclassed by tests (`DaspTest.TestHooks` overrides `send`/`receive`
//! and keeps a drop list that another thread mutates).  Here it is a trait with the two
//! overridable hooks as provided methods; the state the base class carries (the session it
//! is bound to) lives in a [`DaspTestHooksBase`] the implementor embeds, like
//! `sedona::ComponentBase`.  Hooks are shared (`Arc<dyn DaspTestHooks>`) between the
//! options table, the session and the test, and called from the socket's receiver and
//! house-keeping threads, so they take `&self`; implementors use interior mutability.
//!
//! The trait has `Any` as a supertrait so a test can get its concrete type back from
//! `session.test` (`(DaspTest.TestHooks)client.session().test`): upcast the
//! `Arc<dyn DaspTestHooks>` to `Arc<dyn Any + Send + Sync>` and `downcast`.

use super::receive_window::ReceiveWindow;
use super::send_window::SendWindow;
use super::DaspSession;
use crate::error::Result;
use std::any::Any;
use std::sync::{Arc, Mutex};

/// DaspTestHooks is used to insert white-box testing hooks into the protocol stack.
pub trait DaspTestHooks: Any + Send + Sync {
    /// The embedded base state.
    fn hooks_base(&self) -> &DaspTestHooksBase;

    /// Trap receiving - return false to drop.
    fn receive(&self, msg_type: i32, seq_num: i32, msg: &[u8]) -> bool {
        let _ = (msg_type, seq_num, msg);
        true
    }

    /// Trap sends - return false to drop.
    fn send(&self, msg_type: i32, seq_num: i32, msg: &[u8]) -> bool {
        let _ = (msg_type, seq_num, msg);
        true
    }
}

impl dyn DaspTestHooks {
    /// Get the associated session (the last session constructed with these hooks), closed
    /// or not.
    pub fn session(&self) -> Option<Arc<DaspSession>> {
        self.hooks_base().session.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Get the next send sequence number.  (Java throws a `NullPointerException` when no
    /// session is bound; this returns -1.)
    pub fn send_seq_num(&self) -> i32 {
        match self.session() {
            Some(s) => s.send_window.cur_seq_num(),
            None => -1,
        }
    }
}

/// The base class's field: `DaspSession session`, set by the session's constructor (and
/// overwritten when the same hooks are passed to another session, as `SoxTest` does).
///
/// A strong reference, as in Java, so `session()` still answers once the session is closed
/// and gone from the socket table.  The session holds the hooks (`session.test`), so the
/// two form a cycle: a session created with test hooks is never freed (its socket's port is
/// still released by `DaspSocket::close`).  Hooks are a white-box testing aid only.
#[derive(Debug, Default)]
pub struct DaspTestHooksBase {
    pub(crate) session: Mutex<Option<Arc<DaspSession>>>,
}

impl DaspTestHooksBase {
    pub fn new() -> DaspTestHooksBase {
        DaspTestHooksBase::default()
    }
}

/// `new DaspTestHooks()` itself: the base class with no overrides.
#[derive(Debug, Default)]
pub struct DefaultDaspTestHooks {
    base: DaspTestHooksBase,
}

impl DefaultDaspTestHooks {
    pub fn new() -> DefaultDaspTestHooks {
        DefaultDaspTestHooks::default()
    }
}

impl DaspTestHooks for DefaultDaspTestHooks {
    fn hooks_base(&self) -> &DaspTestHooksBase {
        &self.base
    }
}

/// Run the white-box tests which are package scoped (`SendWindow.main`, then
/// `ReceiveWindow.main`).  Prints the two `Success` lines.
pub fn run_whitebox_tests() -> Result<()> {
    SendWindow::main()?;
    ReceiveWindow::main()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The golden counts of `sedonac -test DaspTest` (testdata/golden/sedonac-test.out).
    #[test]
    fn whitebox_verify_counts() {
        assert_eq!(SendWindow::main().unwrap(), 152);
        assert_eq!(ReceiveWindow::main().unwrap(), 5600001);
    }
}
