//! Port of `sedona.dasp.SendWindow`.  Owner: track (a).
//!
//! The Java object points back at its session (`session.remoteId`, `session.receiveWindow`,
//! `session.send`, retry counters); here the methods that need the session take
//! `&DaspSession`.  `synchronized` + `wait`/`notifyAll` become a `Mutex` + `Condvar`;
//! `kill()` must not need the mutex for long (see `DESIGN.md` §3.3), so `is_alive` is an
//! atomic and the blocked sender waits with a timeout and re-checks it.
//!
//! The next sequence number is an atomic outside the mutex: the Java `curSeqNum()` reads it
//! unsynchronized, and test hooks (`DaspTestHooks.sendSeqNum()`) may call it from inside a
//! send that holds the window's lock.
//!
//! A send that fails with an I/O error shuts the session down — after the window's lock is
//! released (the Java code does it inside the monitor, which only works because Java
//! monitors are reentrant).
//!
//! `main` (run by `DaspTestHooks.runWhiteboxTests`) prints
//! `  SendWindow Success: <n> verifies [<ms>ms]`; the count must be 152.

use super::dasp_const::{DATAGRAM, MAX_SEND, SEND_RETRY_VAL};
use super::dasp_session::SendError;
use super::receive_window::{now_millis, ReceiveWindow};
use super::{DaspMsg, DaspOptions, DaspSession, DaspSocket, DaspTestHooks, DaspTestHooksBase};
use crate::error::{Error, Result};
use sedona::util::Exception;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

/// SendWindow manages the outgoing datagram queue.
#[derive(Debug)]
pub(crate) struct SendWindow {
    pub(crate) state: Mutex<SendWindowState>,
    cond: Condvar,
    is_alive: AtomicBool,
    /// next outgoing sequence number (a Java `int`: wraps, masked with 0xffff when used)
    seq_num: AtomicI32,
}

#[derive(Debug)]
pub(crate) struct SendWindowState {
    /// The unacked window, head first (`head`/`tail`/`size` of the Java list).
    packets: VecDeque<Packet>,
    /// Name of the thread blocked on a full window, for `toString`.
    blocked: Option<String>,
    /// ms
    pub(crate) send_retry: i64,
    /// max number of times to send a datagram packet
    pub(crate) max_send: i32,
    /// current max num for sending window
    pub(crate) send_size: i32,
    /// circular list of ack times in ms
    pub(crate) ack_times: [i32; 20],
    /// next index to write in ackTimes
    ack_times_pos: usize,
}

impl SendWindowState {
    /// Return if our sending window is filled up.
    fn full(&self) -> bool {
        self.packets.len() as i32 >= self.send_size
    }
}

/// `SendWindow.Packet`
#[derive(Debug, Clone)]
struct Packet {
    seq_num: i32,
    payload: Vec<u8>,
    acked: bool,
    enqueued_time: i64,
    sent_time: i64,
    /// only incremented during retry
    send_attempts: i32,
}

impl SendWindow {
    /// The first sequence number is `socket.rand.nextInt()`.
    pub(crate) fn new(first_seq_num: i32) -> SendWindow {
        SendWindow {
            state: Mutex::new(SendWindowState {
                packets: VecDeque::new(),
                blocked: None,
                send_retry: SEND_RETRY_VAL,
                max_send: MAX_SEND,
                send_size: 8,
                ack_times: [-1; 20],
                ack_times_pos: 0,
            }),
            cond: Condvar::new(),
            is_alive: AtomicBool::new(true),
            seq_num: AtomicI32::new(first_seq_num),
        }
    }

    pub(crate) fn lock(&self) -> MutexGuard<'_, SendWindowState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    #[allow(dead_code)] // ported API; unused, as in the original
    /// Get the number of unacked datagrams in the window.
    pub(crate) fn size(&self) -> i32 {
        self.lock().packets.len() as i32
    }

    /// Clear the isAlive flag which will wake up a blocked enqueuer.
    pub(crate) fn kill(&self) {
        self.is_alive.store(false, Ordering::SeqCst);
        self.cond.notify_all();
    }

    /// Allocate the next sequence number.
    fn next_seq_num(&self) -> i32 {
        self.seq_num.fetch_add(1, Ordering::SeqCst) & 0xffff
    }

    /// Get the current sequence number for test/debug.
    pub(crate) fn cur_seq_num(&self) -> i32 {
        self.seq_num.load(Ordering::SeqCst) & 0xffff
    }

    /// Add a datagram to the end of the queue - block while the window is full - then send
    /// it (with the latest ack headers).
    pub(crate) fn send(&self, session: &DaspSession, payload: Vec<u8>) -> Result<()> {
        let enqueued_time = DaspSession::ticks();
        let seq_num = self.next_seq_num();

        // will block until send window has room
        self.enqueue(Packet {
            seq_num,
            payload: payload.clone(),
            acked: false,
            enqueued_time,
            sent_time: 0,
            send_attempts: 1,
        });

        // fire away
        let msg = self.to_msg(session, seq_num, payload);
        match session.send_msg(&msg) {
            Ok(()) => Ok(()),
            Err(SendError::Shutdown(cause)) => {
                session.shutdown(&cause);
                Ok(())
            }
            Err(SendError::Raise(e)) => Err(e),
        }
    }

    /// Convert a packet item in our list to a message, we always do this on-the-fly to get
    /// the latest ack headers.
    fn to_msg(&self, session: &DaspSession, seq_num: i32, payload: Vec<u8>) -> DaspMsg {
        let mut msg = DaspMsg::new();
        msg.msg_type = DATAGRAM;
        msg.session_id = session.remote_id();
        msg.seq_num = seq_num;
        msg.payload = payload;

        // let receive window add ack headers if room
        session.receive_window.set_ack_headers(&mut msg, session.ideal_max());
        msg
    }

    /// Add a datagram to the end of the queue - block if full.
    fn enqueue(&self, mut p: Packet) {
        let mut s = self.lock();
        while self.is_alive.load(Ordering::SeqCst) && s.full() {
            s.blocked = Some(std::thread::current().name().unwrap_or("Thread").to_string());
            s = self.cond.wait_timeout(s, Duration::from_millis(100)).unwrap_or_else(|e| e.into_inner()).0;
        }
        s.blocked = None;
        // the Java code stamps sentTime right after enqueue, outside the monitor
        p.sent_time = DaspSession::ticks();
        s.packets.push_back(p);
        drop(s);
        self.cond.notify_all();
    }

    #[allow(dead_code)] // ported API; unused, as in the original
    /// Remove all the enqueued entries.
    pub(crate) fn clear(&self) {
        self.lock().packets.clear();
        self.cond.notify_all();
    }

    /// Check if we've got some acks which will let us slide our sending window.
    pub(crate) fn check_ack_headers(&self, ack: i32, ack_more: Option<&[u8]>) {
        let mut s = self.lock();
        Self::check_ack_headers_locked(&mut s, ack, ack_more);
        drop(s);
        self.cond.notify_all();
    }

    fn check_ack_headers_locked(s: &mut SendWindowState, ack_num: i32, ack_more: Option<&[u8]>) {
        if ack_num < 0 || s.packets.is_empty() {
            return;
        }

        // create the new "unacked window" - anything outside
        // of start and end inclusive is now considered ack'ed
        let unack_start = (ack_num + 1) & 0xffff;
        let unack_end = (unack_start + 10000) & 0xffff;

        // check each packet for ack, and slide head as appropriate
        let now = DaspSession::ticks();
        let SendWindowState { packets, ack_times, ack_times_pos, .. } = s;
        for p in packets.iter_mut() {
            if !p.acked && Self::is_acked(unack_start, unack_end, ack_num, ack_more, p.seq_num) {
                p.acked = true;
                ack_times[*ack_times_pos] = (now - p.enqueued_time) as i32;
                *ack_times_pos = (*ack_times_pos + 1) % ack_times.len();
            }
        }
        // a packet is removed when it is the head at the time it is visited, i.e. the
        // acked prefix of the list
        while packets.front().is_some_and(|p| p.acked) {
            packets.pop_front();
        }
    }

    /// Return if the specified seqNum should be considered acked.  The unackStart and
    /// unackEnd define the inclusive range of what the remote endpoint has not acked (which
    /// means anything outside of that range is immediately considered acked).  We also check
    /// our ackMore mask for unordered acks.
    pub(crate) fn is_acked(unack_start: i32, unack_end: i32, ack: i32, ack_more: Option<&[u8]>, seq_num: i32) -> bool {
        // if outside the unacked range, then definitely acked
        if unack_start <= unack_end {
            if seq_num < unack_start || seq_num > unack_end {
                return true;
            }
        } else if seq_num < unack_start && seq_num > unack_end {
            return true;
        }

        // if we have an ackMore header, then check for unordered acks
        if let Some(ack_more) = ack_more {
            let diff = (seq_num - ack) & 0xffff;
            let index = ack_more.len() as i32 - (diff >> 3) - 1;
            if 0 <= index && index < ack_more.len() as i32 {
                let ack_more_byte = ack_more[index as usize] as i32;
                let ack_more_mask = 1 << (diff & 0x7);
                if ack_more_mask & ack_more_byte != 0 {
                    return true;
                }
            }
        }
        false
    }

    /// Resend anything unacked that was sent `sendRetry` ms ago or more.  Return the
    /// longest duration we've had an unacked packet enqueued.
    ///
    /// An unchecked exception from a send (encoding a payload too large for the packet, a
    /// bad port, a trace of a short datagram) ends the pass as in Java: the packets after it
    /// are not retried and the error goes to the caller (house keeping prints it and skips
    /// the rest of its pass).  The sent time and attempt count of the failing packet are
    /// already bumped, as in Java.
    pub(crate) fn send_retries(&self, session: &DaspSession) -> Result<i64> {
        let mut shutdown: Option<String> = None;
        let mut raised: Option<Error> = None;
        let mut oldest = 0i64;
        {
            let mut s = self.lock();
            let now = DaspSession::ticks();
            let send_retry = s.send_retry;
            for i in 0..s.packets.len() {
                if s.packets[i].acked {
                    continue;
                }
                // MG - do not implement maxSend timeouts right now. The default
                // behavior of the specification is too aggressive.
                if now - s.packets[i].sent_time >= send_retry {
                    let p = &mut s.packets[i];
                    p.sent_time = now;
                    p.send_attempts += 1;
                    let (seq, payload) = (p.seq_num, p.payload.clone());
                    session.num_retries.fetch_add(1, Ordering::SeqCst);
                    session.iface.iface_base().num_retries.fetch_add(1, Ordering::SeqCst);
                    let msg = self.to_msg(session, seq, payload);
                    match session.send_msg(&msg) {
                        Ok(()) => {}
                        Err(SendError::Shutdown(cause)) => {
                            shutdown.get_or_insert(cause);
                        }
                        Err(SendError::Raise(e)) => {
                            raised = Some(e);
                            break;
                        }
                    }
                }
                oldest = oldest.max(now - s.packets[i].enqueued_time);
            }
        }
        if let Some(cause) = shutdown {
            session.shutdown(&cause);
        }
        match raised {
            Some(e) => Err(e),
            None => Ok(oldest),
        }
    }

    ////////////////////////////////////////////////////////////////
    // Test
    ////////////////////////////////////////////////////////////////

    /// The package-private `main`: the white-box test.  Returns the number of verifies.
    pub(crate) fn main() -> Result<i32> {
        let t1 = now_millis();
        let sock = DaspSocket::open(-1, None, DaspSocket::SESSION_QUEUING)?;
        let mut options = DaspOptions::new();
        options.set_test(Arc::new(DropAllSends { base: DaspTestHooksBase::new() }));
        let ifaces = sock.interfaces();
        let iface = ifaces.first().ok_or_else(|| super::dasp_msg::index_out_of_bounds(0, 0))?;
        let s = DaspSession::new(iface, 0, None, 0, true, &options)?;
        let x = SendWindow::new(sock.rand.next_int());
        let mut t = WindowTest { x: &x, session: &s, verifies: 0 };
        let r = t.test();
        let t2 = now_millis();
        let verifies = t.verifies;
        drop(t);
        drop(s);
        sock.close();
        r?;
        jprintln!("  SendWindow Success: {} verifies [{}ms]", verifies, t2 - t1);
        Ok(verifies)
    }
}

impl std::fmt::Display for SendWindow {
    /// `SendWindow size=.. sendSize=.. 1 2a 3 blocked=..`
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = self.lock();
        write!(f, "SendWindow size={} sendSize={}", s.packets.len(), s.send_size)?;
        for p in &s.packets {
            write!(f, " {}", p.seq_num)?;
            if p.acked {
                f.write_str("a")?;
            }
        }
        if let Some(b) = &s.blocked {
            write!(f, " blocked={}", b)?;
        }
        Ok(())
    }
}

/// The anonymous `DaspTestHooks` of `main`: drop every send.
struct DropAllSends {
    base: DaspTestHooksBase,
}

impl DaspTestHooks for DropAllSends {
    fn hooks_base(&self) -> &DaspTestHooksBase {
        &self.base
    }
    fn send(&self, _msg_type: i32, _seq_num: i32, _msg: &[u8]) -> bool {
        false
    }
}

/// The Java test instance (`x.test()`) plus the static `verifies` counter.
struct WindowTest<'a> {
    x: &'a SendWindow,
    session: &'a DaspSession,
    verifies: i32,
}

impl WindowTest<'_> {
    fn set_seq_num(&self, n: i32) {
        self.x.seq_num.store(n, Ordering::SeqCst);
    }

    fn send(&self) -> Result<()> {
        self.x.send(self.session, Vec::new())
    }

    fn send_n(&self, n: usize) -> Result<()> {
        for _ in 0..n {
            self.send()?;
        }
        Ok(())
    }

    fn ack(&self, nums: &[i32]) {
        let ack = nums[0];
        let mut ack_more = None;
        if nums.len() > 1 {
            let mut mask = 0x01i32;
            for &n in nums {
                let off = n - nums[0];
                mask |= 1i32.wrapping_shl(off as u32);
            }
            ack_more = Some(ReceiveWindow::to_ack_more(mask, 4));
        }
        self.x.check_ack_headers(ack, ack_more.as_deref());
    }

    fn verify(&mut self, expected: &str) -> Result<()> {
        let s = self.x.lock();
        let mut actual = String::new();
        let mut num = 0;
        for p in &s.packets {
            if !actual.is_empty() {
                actual.push(' ');
            }
            actual.push_str(&p.seq_num.to_string());
            if p.acked {
                actual.push('a');
            }
            num += 1;
        }
        if s.full() {
            actual.push_str(" full");
        }
        let size = s.packets.len();
        let empty = s.packets.is_empty();
        drop(s);
        let actual = actual.trim().to_string();
        self.verify_bool(num == size)?;
        if expected.is_empty() {
            self.verify_bool(empty)?; // head == null
            self.verify_bool(empty)?; // tail == null
        }
        if expected == actual {
            self.verifies += 1;
            Ok(())
        } else {
            Err(Error::Java(Exception::runtime(format!("{} != {}", expected, actual))))
        }
    }

    fn verify_bool(&mut self, x: bool) -> Result<()> {
        if x {
            self.verifies += 1;
            Ok(())
        } else {
            Err(Error::Java(Exception::bare("java.lang.RuntimeException")))
        }
    }

    fn test(&mut self) -> Result<()> {
        self.set_seq_num(0);
        self.x.lock().send_size = 4;
        self.verify("")?;
        self.send()?;
        self.verify("0")?;
        self.send()?;
        self.verify("0 1")?;
        self.send()?;
        self.verify("0 1 2")?;
        self.send()?;
        self.verify("0 1 2 3 full")?;
        self.ack(&[0]);
        self.verify("1 2 3")?;
        self.send()?;
        self.verify("1 2 3 4 full")?;
        self.ack(&[1]);
        self.verify("2 3 4")?;
        self.ack(&[2]);
        self.verify("3 4")?;
        self.ack(&[2]);
        self.verify("3 4")?;
        self.ack(&[0]);
        self.verify("3 4")?;
        self.ack(&[65000]);
        self.verify("3 4")?;
        self.ack(&[3]);
        self.verify("4")?;
        self.ack(&[4]);
        self.verify("")?;
        self.send()?;
        self.verify("5")?;
        self.send()?;
        self.verify("5 6")?;
        self.send()?;
        self.verify("5 6 7")?;
        self.send()?;
        self.verify("5 6 7 8 full")?;
        self.ack(&[7]);
        self.verify("8")?;
        self.send()?;
        self.verify("8 9")?;
        self.ack(&[9]);
        self.verify("")?;

        self.set_seq_num(65534);
        self.send_n(4)?;
        self.verify("65534 65535 0 1 full")?;
        self.ack(&[65534]);
        self.verify("65535 0 1")?;
        self.ack(&[65533]);
        self.verify("65535 0 1")?;
        self.ack(&[65534]);
        self.verify("65535 0 1")?;
        self.ack(&[0]);
        self.ack(&[1]);
        self.verify("")?;

        self.set_seq_num(65534);
        self.send_n(4)?;
        self.verify("65534 65535 0 1 full")?;
        self.ack(&[65535]);
        self.verify("0 1")?;
        self.ack(&[1]);
        self.verify("")?;

        self.set_seq_num(65534);
        self.send_n(4)?;
        self.verify("65534 65535 0 1 full")?;
        self.ack(&[0]);
        self.verify("1")?;
        self.ack(&[1]);
        self.verify("")?;

        self.set_seq_num(65534);
        self.send_n(4)?;
        self.verify("65534 65535 0 1 full")?;
        self.ack(&[1]);
        self.verify("")?;

        self.set_seq_num(65535);
        self.send_n(4)?;
        self.verify("65535 0 1 2 full")?;
        self.ack(&[65535]);
        self.verify("0 1 2")?;
        self.ack(&[2]);
        self.verify("")?;

        self.set_seq_num(65535);
        self.send_n(4)?;
        self.verify("65535 0 1 2 full")?;
        self.ack(&[1]);
        self.verify("2")?;
        self.ack(&[2]);
        self.verify("")?;

        self.set_seq_num(10);
        self.send_n(4)?;
        self.verify("10 11 12 13 full")?;
        self.ack(&[9, 11]);
        self.verify("10 11a 12 13 full")?;
        self.ack(&[9, 11, 13]);
        self.verify("10 11a 12 13a full")?;
        self.ack(&[10]);
        self.verify("12 13a")?;
        self.ack(&[12]);
        self.verify("")?;

        self.set_seq_num(65534);
        self.send_n(4)?;
        self.verify("65534 65535 0 1 full")?;
        self.ack(&[65533, 65535]);
        self.verify("65534 65535a 0 1 full")?;
        self.ack(&[65534]);
        self.verify("0 1")?;
        self.ack(&[1]);
        self.verify("")?;

        self.set_seq_num(65533);
        self.send_n(4)?;
        self.verify("65533 65534 65535 0 full")?;
        self.ack(&[65532, 0]);
        self.verify("65533 65534 65535 0a full")?;
        self.ack(&[65532, 65535, 0]);
        self.verify("65533 65534 65535a 0a full")?;
        self.ack(&[65534]);
        self.verify("")?;

        self.set_seq_num(65535);
        self.send_n(3)?;
        self.verify("65535 0 1")?;
        self.ack(&[65533, 0]);
        self.verify("65535 0a 1")?;
        self.send()?;
        self.verify("65535 0a 1 2 full")?;
        self.ack(&[65535]);
        self.verify("1 2")?;
        self.ack(&[2]);
        self.verify("")?;

        self.set_seq_num(100);
        self.x.lock().send_size = 32;
        self.send_n(18)?;
        self.verify("100 101 102 103 104 105 106 107 108 109 110 111 112 113 114 115 116 117")?;
        self.ack(&[99, 107, 117]);
        self.verify("100 101 102 103 104 105 106 107a 108 109 110 111 112 113 114 115 116 117a")?;
        self.ack(&[99, 101, 102, 111, 117]);
        self.verify("100 101a 102a 103 104 105 106 107a 108 109 110 111a 112 113 114 115 116 117a")?;
        self.ack(&[104]);
        self.verify("105 106 107a 108 109 110 111a 112 113 114 115 116 117a")?;
        self.ack(&[106]);
        self.verify("108 109 110 111a 112 113 114 115 116 117a")?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{IpAddr, Ipv4Addr, UdpSocket};

    /// An unchecked exception from a retried send ends the pass (Java: it propagates out of
    /// `sendRetries` and `houseKeeping`): later packets are not retried in that pass.
    #[test]
    fn send_retries_stops_at_raise() {
        let sink = UdpSocket::bind("127.0.0.1:0").unwrap();
        let port = sink.local_addr().unwrap().port() as i32;
        let sock = DaspSocket::open(-1, None, DaspSocket::SESSION_QUEUING).unwrap();
        let iface = sock.interfaces()[0].clone();
        let mut options = DaspOptions::new();
        options.put("dasp.sendRetry", "0");
        let s = DaspSession::new(&iface, 0, Some(IpAddr::V4(Ipv4Addr::LOCALHOST)), port, true, &options).unwrap();

        // too large for the packet: the caller gets the error, the packet stays queued
        assert!(s.send(&[0u8; 1100]).is_err());
        s.send(&[1, 2, 3]).unwrap();
        let attempts = |w: &SendWindow| w.lock().packets.iter().map(|p| p.send_attempts).collect::<Vec<_>>();
        assert_eq!(attempts(&s.send_window), vec![1, 1]);

        assert!(s.send_window.send_retries(&s).is_err());
        assert_eq!(attempts(&s.send_window), vec![2, 1]);
        assert!(s.house_keeping().is_err());
        assert_eq!(attempts(&s.send_window), vec![3, 1]);
        sock.close();
    }
}
