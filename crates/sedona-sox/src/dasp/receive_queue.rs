//! Port of `sedona.dasp.ReceiveQueue`.  Owner: track (a).
//!
//! `synchronized` + `wait`/`notifyAll` become one `Mutex` + `Condvar`.  The queue's mutex is
//! a leaf in the lock order (`DESIGN.md` §3.3): nothing else is locked while holding it, so
//! `kill` may take it from any thread.

use super::DaspMessage;
use std::collections::VecDeque;
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::Duration;

/// ReceiveQueue manages the incoming DaspSessionMessage queue.
#[derive(Debug)]
pub(crate) struct ReceiveQueue {
    state: Mutex<ReceiveQueueState>,
    cond: Condvar,
    max: i32,
}

#[derive(Debug)]
struct ReceiveQueueState {
    queue: VecDeque<DaspMessage>,
    peak: i32,
    is_alive: bool,
}

/// `ReceiveQueue.FullException`
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FullException;

impl ReceiveQueue {
    pub(crate) fn new(max: i32) -> ReceiveQueue {
        ReceiveQueue {
            state: Mutex::new(ReceiveQueueState { queue: VecDeque::new(), peak: 0, is_alive: true }),
            cond: Condvar::new(),
            max,
        }
    }

    fn lock(&self) -> MutexGuard<'_, ReceiveQueueState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    #[allow(dead_code)] // ported API; unused, as in the original
    pub(crate) fn is_empty(&self) -> bool {
        self.lock().queue.is_empty()
    }

    #[allow(dead_code)] // ported API; unused, as in the original
    /// Get the number of frames currently in the queue.
    pub(crate) fn size(&self) -> i32 {
        self.lock().queue.len() as i32
    }

    #[allow(dead_code)] // ported API; unused, as in the original
    /// Get the peak size this queue has ever reached.
    pub(crate) fn peak(&self) -> i32 {
        self.lock().peak
    }

    #[allow(dead_code)] // ported API; unused, as in the original
    /// Return current queue backlog which will be tolerated.
    pub(crate) fn max(&self) -> i32 {
        self.max
    }

    /// Clear the isAlive flag which will wake up blocked enqueuers.
    pub(crate) fn kill(&self) {
        let mut s = self.lock();
        s.is_alive = false;
        drop(s);
        self.cond.notify_all();
    }

    /// Read off the oldest message from the queue.  If no messages exist on the queue, then
    /// wait for up to `timeout` milliseconds (`-1` forever) before returning `None`.
    ///
    /// Like the Java loop, a finite timeout waits once (`wait(timeout); break;`), so a
    /// spurious or unrelated wake-up returns `None` early.
    pub(crate) fn dequeue(&self, timeout: i64) -> Option<DaspMessage> {
        let mut s = self.lock();
        while s.is_alive && s.queue.is_empty() && timeout != 0 {
            if timeout < 0 {
                // Java: wait() for any other negative value too (wait(-2) would throw,
                // but nothing passes one)
                s = self.cond.wait(s).unwrap_or_else(|e| e.into_inner());
            } else {
                s = self.cond.wait_timeout(s, Duration::from_millis(timeout as u64)).unwrap_or_else(|e| e.into_inner()).0;
                break;
            }
        }
        let m = s.queue.pop_front()?;
        drop(s);
        self.cond.notify_all();
        Some(m)
    }

    /// Add a message to the end of the queue; `Err(FullException)` if full (only while
    /// alive: a killed queue accepts everything).
    pub(crate) fn enqueue(&self, m: DaspMessage) -> Result<(), FullException> {
        let mut s = self.lock();
        if s.is_alive && s.queue.len() as i32 >= self.max {
            return Err(FullException);
        }
        s.queue.push_back(m);
        let size = s.queue.len() as i32;
        if size > s.peak {
            s.peak = size;
        }
        drop(s);
        self.cond.notify_all();
        Ok(())
    }

    #[allow(dead_code)] // ported API; unused, as in the original
    /// Remove all the enqueued entries.
    pub(crate) fn clear(&self) {
        self.lock().queue.clear();
        self.cond.notify_all();
    }
}

impl std::fmt::Display for ReceiveQueue {
    /// `"MsgQueue size=" + size + " peak=" + peak + " max=" + max`
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = self.lock();
        write!(f, "MsgQueue size={} peak={} max={}", s.queue.len(), s.peak, self.max)
    }
}
