//! Port of `sedona.sox.Msg`.  Owner: track (c).
//!
//! The Java class extends `sedona.Buf`; here it wraps one and derefs to it, so
//! `msg.u2(x)` / `msg.read_u2()` are the `Buf` methods (`sedona::Buf` spells the Java read
//! overloads `read_u1`, `read_u2`, `read_str`, ...).
//!
//! `command()` and `replyNum()` return the *signed* byte (`bytes[0]`, `bytes[1]`): a reply
//! number of 0xff reads as -1 (`SoxExchange`'s trace prints `replyNum=-1`).

use crate::dasp::dasp_const::ABS_MAX_VAL;
use crate::dasp::dasp_msg::index_out_of_bounds;
use crate::error::{Error, Result};
use sedona::util::java::int_to_hex_string;
use sedona::util::Exception;
use sedona::Buf;
use std::fmt;
use std::ops::{Deref, DerefMut};

/// Msg models a binary packet of data.
#[derive(Debug, Clone)]
pub struct Msg(pub Buf);

/// A `Buf` read failure as the original's exception (`EOFException` has no message).
pub(crate) fn rd<T>(r: std::io::Result<T>) -> Result<T> {
    r.map_err(|e| {
        if e.kind() == std::io::ErrorKind::UnexpectedEof {
            Error::Java(Exception::eof())
        } else {
            Error::from(e)
        }
    })
}

/// `(char) c` for an int: the UTF-16 unit `c & 0xffff` (a lone surrogate prints as U+FFFD).
pub(crate) fn jchar(c: i32) -> char {
    char::from_u32((c as u32) & 0xffff).unwrap_or('\u{fffd}')
}

impl Msg {
    /// `prepareRequest(cmd)`: reply number 0xff.
    pub(crate) fn prepare_request(cmd: i32) -> Msg {
        Msg::prepare_request_reply(cmd, 0xff)
    }

    /// `prepareRequest(cmd, replyNum)`
    pub(crate) fn prepare_request_reply(cmd: i32, reply_num: i32) -> Msg {
        let mut msg = Msg::new();
        msg.u1(cmd);
        msg.u1(reply_num);
        msg
    }

    /// `makeUpdateReq(compId, what)`: a `'c'` request.
    pub(crate) fn make_update_req(comp_id: i32, what: i32) -> Msg {
        let mut req = Msg::prepare_request('c' as i32);
        req.u2(comp_id);
        req.u1(what);
        req
    }

    /// `makeSubscribeReq(compId, what)` (pre Sox 1.1 messaging only).
    pub(crate) fn make_subscribe_req(comp_id: i32, what: i32) -> Msg {
        let mut req = Msg::prepare_request('s' as i32);
        req.u2(comp_id);
        req.u1(what);
        req
    }

    /// `makeUnsubscribeReq(compId, whatMask)` (pre Sox 1.1 messaging only).
    pub(crate) fn make_unsubscribe_req(comp_id: i32, what_mask: i32) -> Msg {
        let mut req = Msg::prepare_request('u' as i32);
        req.u2(comp_id);
        req.u1(what_mask);
        req
    }

    /// `new Msg(byte[] bytes)`: a buffer over the bytes (size = length, pos = 0).
    pub fn from_bytes(bytes: Vec<u8>) -> Msg {
        Msg(Buf::from_bytes(bytes))
    }

    /// `new Msg()`: an empty buffer of capacity `ABS_MAX_VAL`.
    pub fn new() -> Msg {
        Msg(Buf::with_capacity(ABS_MAX_VAL as usize))
    }

    /// `bytes[i]` of the backing array, signed; past its end the JVM's
    /// `ArrayIndexOutOfBoundsException` (a short payload from the wire).
    fn byte_at(&self, i: usize) -> Result<i32> {
        match self.0.bytes.get(i) {
            Some(&b) => Ok(b as i8 as i32),
            None => Err(index_out_of_bounds(i as i64, self.0.bytes.len())),
        }
    }

    /// `bytes[0] == '!'`.
    pub(crate) fn is_error(&self) -> Result<bool> {
        Ok(self.byte_at(0)? == '!' as i32)
    }

    /// `bytes[0]`, signed.
    pub(crate) fn command(&self) -> Result<i32> {
        self.byte_at(0)
    }

    /// `bytes[1]`, signed.
    pub fn reply_num(&self) -> Result<i32> {
        self.byte_at(1)
    }

    /// `IllegalStateException("replyNum=" + num + " 0x" + hex)` above 0xff;
    /// `ArrayIndexOutOfBoundsException` when the backing array has no `bytes[1]`.
    pub fn set_reply_num(&mut self, num: i32) -> Result<()> {
        if num > 0xff {
            return Err(Error::illegal_state(format!("replyNum={} 0x{}", num, int_to_hex_string(num))));
        }
        let len = self.0.bytes.len();
        let slot = self.0.bytes.get_mut(1).ok_or_else(|| index_out_of_bounds(1, len))?;
        *slot = (num & 0xff) as u8;
        Ok(())
    }

    /// Read the command and reply number; an error response (`'!'`) is
    /// `SoxException("Request failed: " + cause)`, any other mismatch
    /// `SoxException("x(120) != y(121)")`.
    pub(crate) fn check_response(&mut self, expected_cmd: i32) -> Result<()> {
        let actual_cmd = rd(self.read_u1())?;
        let _reply_num = rd(self.read_u1())?;
        if actual_cmd == '!' as i32 {
            let cause = rd(self.read_str())?;
            return Err(Error::sox(format!("Request failed: {}", cause)));
        }
        if actual_cmd != expected_cmd {
            let actual_str = format!("{}({})", jchar(actual_cmd), actual_cmd);
            let expected_str = format!("{}({})", jchar(expected_cmd), expected_cmd);
            return Err(Error::sox(format!("{} != {}", actual_str, expected_str)));
        }
        Ok(())
    }
}

impl Default for Msg {
    fn default() -> Self {
        Msg::new()
    }
}

impl Deref for Msg {
    type Target = Buf;
    fn deref(&self) -> &Buf {
        &self.0
    }
}

impl DerefMut for Msg {
    fn deref_mut(&mut self) -> &mut Buf {
        &mut self.0
    }
}

impl fmt::Display for Msg {
    /// `(char)command() + " replyNum=" + replyNum() + " " + Buf.toString()`.  `Display`
    /// cannot fail: where the original's `toString()` throws
    /// `ArrayIndexOutOfBoundsException` (a backing array shorter than 2 bytes, only possible
    /// for a short payload from the wire) a missing byte prints as 0.  The port never
    /// formats a received message.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let cmd = self.command().unwrap_or(0);
        let reply_num = self.reply_num().unwrap_or(0);
        write!(f, "{} replyNum={} {}", jchar(cmd), reply_num, self.0)
    }
}
