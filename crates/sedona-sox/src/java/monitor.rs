//! A reentrant lock standing in for a Java object monitor used by `synchronized` methods
//! that call each other on the same thread.  Owner: track (c) sox.
//!
//! `SoxClient`'s public methods are all `synchronized` and call each other
//! (`readVersion` -> `readSchema`, `load(int)` -> `load(int[])`, ...), and a
//! `SoxComponentListener` fired from `update()` may call back into the client on the same
//! thread.  `std::sync::Mutex` would deadlock there; this monitor counts re-entries by the
//! owning thread.  It guards no data (the data lives in ordinary `Mutex`es held briefly), so
//! reentrancy cannot hand out two `&mut` to the same value.
//!
//! [`ReentrantMonitor::wait_timeout`] / [`ReentrantMonitor::notify`] are Java's
//! `wait(ms)` / `notify()` on the monitor: the waiter gives up every hold it has, so other
//! threads can enter, and gets them all back before returning.  `SoxExchange` needs this
//! because its `synchronized` file transfer methods and the request batch share one
//! monitor.  Elsewhere a Java `wait()` on a monitor that is not re-entered is a `Condvar`
//! next to the `Mutex` it protects.

use std::sync::{Condvar, Mutex};
use std::thread::ThreadId;
use std::time::Duration;

/// See the module documentation.
#[derive(Debug, Default)]
pub struct ReentrantMonitor {
    /// The owning thread and its hold count.
    owner: Mutex<Option<(ThreadId, usize)>>,
    released: Condvar,
    /// Signalled by `notify` / `notify_all` (waiters in `wait_timeout`).
    notified: Condvar,
}

/// Held while inside the monitor; leaving the scope exits it once.
#[derive(Debug)]
pub struct MonitorGuard<'a> {
    monitor: &'a ReentrantMonitor,
    /// Released by the thread that entered: not `Send`.
    _not_send: std::marker::PhantomData<*const ()>,
}

impl ReentrantMonitor {
    pub fn new() -> ReentrantMonitor {
        ReentrantMonitor { owner: Mutex::new(None), released: Condvar::new(), notified: Condvar::new() }
    }

    /// `wait(timeout)`: release the monitor completely (all re-entries), wait until
    /// notified or `timeout` passes (spurious wake-ups are possible, as in Java), then
    /// re-enter with the same hold count.  `guard` proves the caller holds the monitor.
    pub fn wait_timeout(&self, guard: &MonitorGuard<'_>, timeout: Duration) {
        debug_assert!(std::ptr::eq(guard.monitor, self));
        let me = std::thread::current().id();
        let mut owner = self.owner.lock().unwrap_or_else(|e| e.into_inner());
        let count = match *owner {
            Some((t, n)) if t == me => n,
            // not the owner: Java's IllegalMonitorStateException; the guard makes this
            // unreachable
            _ => return,
        };
        *owner = None;
        self.released.notify_one();
        owner = self.notified.wait_timeout(owner, timeout).unwrap_or_else(|e| e.into_inner()).0;
        while owner.is_some() {
            owner = self.released.wait(owner).unwrap_or_else(|e| e.into_inner());
        }
        *owner = Some((me, count));
    }

    /// `notify()`: wake one thread waiting in [`ReentrantMonitor::wait_timeout`].
    pub fn notify(&self, guard: &MonitorGuard<'_>) {
        debug_assert!(std::ptr::eq(guard.monitor, self));
        let _owner = self.owner.lock().unwrap_or_else(|e| e.into_inner());
        self.notified.notify_one();
    }

    /// `notifyAll()`
    pub fn notify_all(&self, guard: &MonitorGuard<'_>) {
        debug_assert!(std::ptr::eq(guard.monitor, self));
        let _owner = self.owner.lock().unwrap_or_else(|e| e.into_inner());
        self.notified.notify_all();
    }

    /// Enter the monitor (block while another thread holds it).
    pub fn lock(&self) -> MonitorGuard<'_> {
        let me = std::thread::current().id();
        let mut owner = self.owner.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            match *owner {
                None => {
                    *owner = Some((me, 1));
                    break;
                }
                Some((t, n)) if t == me => {
                    *owner = Some((t, n + 1));
                    break;
                }
                Some(_) => owner = self.released.wait(owner).unwrap_or_else(|e| e.into_inner()),
            }
        }
        MonitorGuard { monitor: self, _not_send: std::marker::PhantomData }
    }
}

impl Drop for MonitorGuard<'_> {
    fn drop(&mut self) {
        let mut owner = self.monitor.owner.lock().unwrap_or_else(|e| e.into_inner());
        match *owner {
            Some((t, n)) if n > 1 => *owner = Some((t, n - 1)),
            _ => {
                *owner = None;
                self.monitor.released.notify_one();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn reentrant_and_exclusive() {
        let m = Arc::new(ReentrantMonitor::new());
        let g1 = m.lock();
        let g2 = m.lock();
        let m2 = m.clone();
        let entered = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let e2 = entered.clone();
        let t = std::thread::spawn(move || {
            let _g = m2.lock();
            e2.store(true, std::sync::atomic::Ordering::SeqCst);
        });
        std::thread::sleep(std::time::Duration::from_millis(50));
        drop(g2);
        std::thread::sleep(std::time::Duration::from_millis(50));
        assert!(!entered.load(std::sync::atomic::Ordering::SeqCst));
        drop(g1);
        t.join().unwrap();
        assert!(entered.load(std::sync::atomic::Ordering::SeqCst));
    }

    #[test]
    fn wait_releases_all_holds_and_notify_wakes() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let m = Arc::new(ReentrantMonitor::new());
        let flag = Arc::new(AtomicBool::new(false));
        let (m2, f2) = (m.clone(), flag.clone());
        let g1 = m.lock();
        let g2 = m.lock();
        let t = std::thread::spawn(move || {
            // enters only while the main thread waits
            let g = m2.lock();
            f2.store(true, Ordering::SeqCst);
            m2.notify(&g);
        });
        let start = std::time::Instant::now();
        while !flag.load(Ordering::SeqCst) {
            m.wait_timeout(&g2, Duration::from_secs(5));
        }
        assert!(start.elapsed() < Duration::from_secs(5));
        t.join().unwrap();
        // both holds are back: another thread cannot enter until both are dropped
        let m3 = m.clone();
        let entered = Arc::new(AtomicBool::new(false));
        let e3 = entered.clone();
        let t = std::thread::spawn(move || {
            let _g = m3.lock();
            e3.store(true, Ordering::SeqCst);
        });
        drop(g2);
        std::thread::sleep(Duration::from_millis(50));
        assert!(!entered.load(Ordering::SeqCst));
        drop(g1);
        t.join().unwrap();
        assert!(entered.load(Ordering::SeqCst));
    }

    #[test]
    fn wait_times_out() {
        let m = ReentrantMonitor::new();
        let g = m.lock();
        let start = std::time::Instant::now();
        m.wait_timeout(&g, Duration::from_millis(50));
        assert!(start.elapsed() >= Duration::from_millis(45));
    }
}
