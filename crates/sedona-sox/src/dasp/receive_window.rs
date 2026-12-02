//! Port of `sedona.dasp.ReceiveWindow`.  Owner: track (a).
//!
//! The Java object points back at its session to read `session.idealMax`; here the methods
//! that need it take the value as a parameter.  `synchronized` becomes a `Mutex`.
//!
//! `main` (the package-private white-box test run by `DaspTestHooks.runWhiteboxTests`)
//! prints `  ReceiveWindow Success: <n> verifies [<ms>ms]`; the count must be 5600001.

use super::{DaspMsg, DaspOptions, DaspSession, DaspSocket};
use crate::error::{Error, Result};
use sedona::util::Exception;
use std::sync::{Mutex, MutexGuard};

/// ReceiveWindow manages the incoming message sequences and acknowledgements.
#[derive(Debug)]
pub(crate) struct ReceiveWindow {
    state: Mutex<ReceiveWindowState>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct ReceiveWindowState {
    /// successful received - start of window (`-1` until `init`)
    pub(crate) seq_num: i32,
    /// successful received out of order
    pub(crate) seq_more: i32,
    /// have we acked seqNum and seqMore
    pub(crate) acked: bool,
}

impl ReceiveWindowState {
    fn init(&mut self, num: i32) -> Result<()> {
        if self.seq_num >= 0 {
            return Err(Error::illegal_state_bare());
        }
        self.seq_num = (num - 1) & 0xffff;
        self.seq_more = 1;
        self.acked = false;
        Ok(())
    }

    fn receive(&mut self, num: i32) -> Result<bool> {
        // sanity check
        if !(0..=0xffff).contains(&num) {
            return Err(Error::illegal_state(num.to_string()));
        }

        // if seq num is still -1 this is our first incoming
        // message, so let's use it to init our seqNum
        if self.seq_num < 0 {
            return Err(Error::illegal_state_bare());
        }

        // check if out of range within our current receiving window
        let start = self.seq_num; // exclusive start of accept window
        let mut end = start + ReceiveWindow::MAX; // inclusive end of accept window
        if end <= 0xffff {
            if num <= start || num > end {
                self.acked = false; // force next outgoing msg to include ackNum
                return Ok(false);
            }
        } else {
            end -= 0xffff;
            if num <= start && num > end {
                self.acked = false; // force next outgoing msg to include ackNum
                return Ok(false);
            }
        }

        // if next message in window, then slide the window
        if num == self.seq_num + 1 || (num == 0 && self.seq_num == 0xffff) {
            loop {
                self.seq_num += 1;
                self.seq_more = (self.seq_more >> 1) & 0x7fffffff;
                if self.seq_more & 0x2 == 0 {
                    break;
                }
            }
            self.seq_num &= 0xffff;
            self.seq_more |= 0x1;
        }
        // otherwise we've received a message out of order
        else {
            let bit = 1i32.wrapping_shl(((num - start) & 0xffff) as u32);
            if self.seq_more & bit != 0 {
                return Ok(false);
            }
            self.seq_more |= bit;
        }

        // clean acked flag so that we know to ack these received
        self.acked = false;

        // successful received
        Ok(true)
    }
}

impl ReceiveWindow {
    /// `static final int max = RECEIVE_MAX_VAL`
    pub(crate) const MAX: i32 = super::dasp_const::RECEIVE_MAX_VAL;

    pub(crate) fn new() -> ReceiveWindow {
        ReceiveWindow { state: Mutex::new(ReceiveWindowState { seq_num: -1, seq_more: -1, acked: false }) }
    }

    fn lock(&self) -> MutexGuard<'_, ReceiveWindowState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Return if we have unacked messages.
    pub(crate) fn unacked(&self) -> bool {
        !self.lock().acked
    }

    /// If we have room within idealMax then add the ack and ackMore headers.
    pub(crate) fn set_ack_headers(&self, msg: &mut DaspMsg, ideal_max: i32) {
        let mut s = self.lock();
        // if we have room within idealMax always add ack
        // header where 8 = 5 fixed header + 3 ack header
        let payload_len = msg.payload.len() as i32;
        if payload_len + 8 <= ideal_max {
            msg.ack = s.seq_num;
            s.acked = true;

            // if we have ackMores and we have room for another 3
            // bytes (total 11 bytes), then add the ackMore header
            if s.seq_more > 0x1 && payload_len + 11 <= ideal_max {
                msg.ack_more = Some(ReceiveWindow::to_ack_more(s.seq_more, ideal_max - payload_len - 10));
            }
        }
    }

    /// Given a 32-bit seqMore bitmask, return the ackMore header.  The max argument limits
    /// the result to 1, 2, or 3 bytes.
    pub(crate) fn to_ack_more(seq_more: i32, max: i32) -> Vec<u8> {
        let b = |shift: u32| ((seq_more as u32) >> shift) as u8;
        if seq_more <= 0xff || max <= 1 {
            return vec![b(0)];
        }
        if seq_more <= 0xffff || max <= 2 {
            return vec![b(8), b(0)];
        }
        if seq_more <= 0xffffff || max <= 3 {
            return vec![b(16), b(8), b(0)];
        }
        vec![b(24), b(16), b(8), b(0)]
    }

    /// Initialize the receive window with the handshake seqNum.
    /// `IllegalStateException` if already initialized.
    pub(crate) fn init(&self, num: i32) -> Result<()> {
        self.lock().init(num)
    }

    /// Receive the given sequence number.  Return true if the message should be processed.
    /// Return false if outside of the receiving window or we have already processed it.
    /// `IllegalStateException` on an out-of-range number or before `init`.
    pub(crate) fn receive(&self, num: i32) -> Result<bool> {
        self.lock().receive(num)
    }

    ////////////////////////////////////////////////////////////////
    // Test
    ////////////////////////////////////////////////////////////////

    /// The package-private `main`: the white-box test.  Returns the number of verifies.
    pub(crate) fn main() -> Result<i32> {
        let t1 = now_millis();
        let sock = DaspSocket::open(-1, None, DaspSocket::SESSION_QUEUING)?;
        let ifaces = sock.interfaces();
        let iface = ifaces.first().ok_or_else(|| super::dasp_msg::index_out_of_bounds(0, 0))?;
        let s = DaspSession::new(iface, 0, None, 0, true, &DaspOptions::new())?;
        let mut t = WindowTest { x: ReceiveWindowState { seq_num: -1, seq_more: -1, acked: false }, verifies: 0 };
        let r = t.test();
        let t2 = now_millis();
        let verifies = t.verifies;
        drop(t);
        drop(s);
        sock.close();
        r?;
        jprintln!("  ReceiveWindow Success: {} verifies [{}ms]", verifies, t2 - t1);
        Ok(verifies)
    }
}

/// `System.currentTimeMillis()`
pub(crate) fn now_millis() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// The fields of the Java test instance (`x.test()` runs on a fresh window) plus the
/// static `verifies` counter.
struct WindowTest {
    x: ReceiveWindowState,
    verifies: i32,
}

fn runtime(msg: impl Into<String>) -> Error {
    Error::Java(Exception::runtime(msg))
}

impl WindowTest {
    fn test(&mut self) -> Result<()> {
        self.verify_state(-1, -1)?;
        self.x.seq_num = -1;
        self.x.init(1)?;

        // in order
        for i in 1..=70000 {
            let prev = (i - 1) & 0xffff;
            let num = i & 0xffff;
            let big = (i + 32) & 0xffff;
            let r = self.x.receive(num)?;
            self.verify_msg(r, &format!("num={}", num))?;
            let r = self.x.receive(prev)?;
            self.verify_msg(!r, &format!("prev={}", prev))?;
            let r = self.x.receive(big)?;
            self.verify_msg(!r, &format!("big={}", big))?;
            self.verify_state(num, 1)?;
        }

        // receive out of order
        for i in 1..=70000 {
            let mut num = i & 0xffff;
            let plus_two = (num + 2) & 0xffff;
            let plus_four = (num + 4) & 0xffff;
            self.x.seq_num = num;
            self.x.seq_more = 1;
            let r = self.x.receive(plus_two)?;
            self.verify(r)?;
            self.verify_state(num, 0x5)?;
            let r = self.x.receive(plus_four)?;
            self.verify(r)?;
            self.verify_state(num, 0x15)?;
            num = (num + 1) & 0xffff;
            let r = self.x.receive(num)?;
            self.verify(r)?;
            self.verify_state(plus_two, 0x5)?;
            let r = self.x.receive(plus_two)?;
            self.verify(!r)?;
            let r = self.x.receive(plus_four)?;
            self.verify(!r)?;
            num = (num + 2) & 0xffff;
            let r = self.x.receive(num)?;
            self.verify(r)?;
            self.verify_state(plus_four, 0x1)?;
            let r = self.x.receive(plus_two)?;
            self.verify(!r)?;
            let r = self.x.receive(plus_four)?;
            self.verify(!r)?;
            let r = self.x.receive(num)?;
            self.verify(!r)?;
        }

        // receive out of order 31-down
        for i in 1..=70000 {
            let num = i & 0xffff;
            self.x.seq_num = num;
            self.x.seq_more = 1;
            self.verify_state(num, 0x1)?;
            let mut mask = 0i32;
            for j in (2..=31).rev() {
                let x = (num + j) & 0xffff;
                let r = self.x.receive(x)?;
                self.verify(r)?;
                mask |= 1i32.wrapping_shl(j as u32);
                self.verify_state(num, mask | 0x1)?;
            }
            let r = self.x.receive((num + 1) & 0xffff)?;
            self.verify(r)?;
            self.verify_state((num + 31) & 0xffff, 0x1)?;
        }
        Ok(())
    }

    fn verify_state(&mut self, seq_num: i32, seq_more: i32) -> Result<()> {
        if self.x.seq_num != seq_num {
            return Err(runtime(format!("{} != {}", self.x.seq_num, seq_num)));
        }
        if self.x.seq_more != seq_more {
            return Err(runtime(format!("0x{:x} != 0x{:x}", self.x.seq_more as u32, seq_more as u32)));
        }
        self.verifies += 1;
        Ok(())
    }

    fn verify(&mut self, x: bool) -> Result<()> {
        self.verify_msg(x, "")
    }

    fn verify_msg(&mut self, x: bool, msg: &str) -> Result<()> {
        if !x {
            return Err(runtime(msg));
        }
        self.verifies += 1;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_ack_more_sizes() {
        assert_eq!(ReceiveWindow::to_ack_more(0x15, 4), vec![0x15]);
        assert_eq!(ReceiveWindow::to_ack_more(0x1234, 4), vec![0x12, 0x34]);
        assert_eq!(ReceiveWindow::to_ack_more(0x123456, 2), vec![0x34, 0x56]);
        assert_eq!(ReceiveWindow::to_ack_more(-1, 4), vec![0xff]); // signed: -1 <= 0xff
        assert_eq!(ReceiveWindow::to_ack_more(0x7f000001, 4), vec![0x7f, 0, 0, 1]);
    }
}
