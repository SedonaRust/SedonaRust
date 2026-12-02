//! Port of `sedona.dasp.DaspMessage`.  Owner: track (a).
//!
//! The Java class extends `DaspMsg` and adds the session it was received from plus the
//! `next` link of `ReceiveQueue`'s intrusive list (the queue is a `VecDeque` here, so no
//! link).  It derefs to [`DaspMsg`].
//!
//! Java holds the session strongly, so `session()` returns it even after it was closed and
//! dropped from the socket table.  Here a message handed to the application (dequeued from
//! a session's queue, or put on the socket's queue) holds it strongly too.  While it sits
//! in the session's own queue it holds it weakly -- a strong reference there would be a
//! cycle (session -> queue -> message -> session) that nothing breaks -- and the session
//! makes it strong when the message is dequeued (`hold_session`; the weak reference is
//! made by `DaspSocket::dispatch` with `Arc::downgrade`).  A message on the socket's
//! queue keeps its session alive until it is dequeued (the session in turn keeps the
//! socket alive: the socket, its queue and its sessions are only freed once that queue is
//! drained).

use super::{DaspMsg, DaspSession};
use crate::error::Result;
use std::fmt;
use std::ops::{Deref, DerefMut};
use std::sync::{Arc, Weak};

/// DaspSessionMessage models a DASP message and is bound to a DaspSession.
#[derive(Debug, Clone)]
pub struct DaspMessage {
    pub(crate) msg: DaspMsg,
    /// Set by `DaspSocket.dispatch` before the message is handed to its session.
    pub(crate) session: Option<SessionRef>,
}

/// The `session` field: weak while queued in the session's own queue, strong otherwise
/// (see the module documentation).
#[derive(Debug, Clone)]
pub(crate) enum SessionRef {
    Strong(Arc<DaspSession>),
    Weak(Weak<DaspSession>),
}

impl DaspMessage {
    #[allow(dead_code)] // ported API; unused, as in the original
    /// `new DaspMessage()`
    pub(crate) fn new() -> DaspMessage {
        DaspMessage { msg: DaspMsg::new(), session: None }
    }

    /// `new DaspMessage(buf, length)`: decode.
    pub(crate) fn decode(buf: &[u8], length: usize) -> Result<DaspMessage> {
        Ok(DaspMessage { msg: DaspMsg::decode(buf, length)?, session: None })
    }

    /// Get the session this message was received from.
    pub fn session(&self) -> Option<Arc<DaspSession>> {
        match self.session.as_ref()? {
            SessionRef::Strong(s) => Some(s.clone()),
            SessionRef::Weak(w) => w.upgrade(),
        }
    }

    /// Make the session reference strong (the message leaves the session's own queue).
    pub(crate) fn hold_session(&mut self) {
        if let Some(SessionRef::Weak(w)) = &self.session {
            self.session = w.upgrade().map(SessionRef::Strong);
        }
    }
}

impl Deref for DaspMessage {
    type Target = DaspMsg;
    fn deref(&self) -> &DaspMsg {
        &self.msg
    }
}

impl DerefMut for DaspMessage {
    fn deref_mut(&mut self) -> &mut DaspMsg {
        &mut self.msg
    }
}

impl fmt::Display for DaspMessage {
    /// `"DaspSessionMessage @ " + session + " (" + payload.length + " bytes)"`
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.session() {
            Some(s) => write!(f, "DaspSessionMessage @ {} ({} bytes)", s, self.msg.payload.len()),
            None => write!(f, "DaspSessionMessage @ null ({} bytes)", self.msg.payload.len()),
        }
    }
}
