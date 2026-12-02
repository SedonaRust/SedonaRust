//! Port of `sedona.dasp.DaspConst`.  Complete (plain constants).
//!
//! The Java interface is implemented by `DaspSocket`, `DaspSession` and `DaspMsg`, so its
//! constants are also reachable through those classes (`DaspSocket.CHALLENGE`); here they
//! are only module constants.

pub const VERSION_VAL: i32 = 0x0100; // 1.0
pub const IDEAL_MAX_VAL: i32 = 512; // bytes
pub const ABS_MAX_VAL: i32 = 1024; // bytes
pub const RECEIVE_MAX_VAL: i32 = 31; // msgs (must be 31 or less to fit in 32-bit int)
pub const RECEIVE_TIMEOUT_VAL: i64 = 30000; // ms
pub const CONNECT_TIMEOUT_VAL: i64 = 10000; // ms
pub const MAX_SESSIONS_VAL: i32 = 10000; // sessions

pub(crate) const SESSION_QUEUE_MAX: i32 = 2000;
pub(crate) const SOCKET_QUEUE_MAX: i32 = 10000;
pub(crate) const SEND_RETRY_VAL: i64 = 1000; // ms

pub const IDEAL_MAX_DEF: i32 = 512; // bytes
pub const ABS_MAX_DEF: i32 = 512; // bytes
pub const RECEIVE_MAX_DEF: i32 = 31; // msgs
pub const MAX_SEND: i32 = 3; // max times to resend unacked msg
pub const RECEIVE_TIMEOUT_DEF: i64 = 30000; // ms

////////////////////////////////////////////////////////////////
// Message types
////////////////////////////////////////////////////////////////

pub const DISCOVER: i32 = 0;
pub const HELLO: i32 = 1;
pub const CHALLENGE: i32 = 2;
pub const AUTHENTICATE: i32 = 3;
pub const WELCOME: i32 = 4;
pub const KEEPALIVE: i32 = 5;
pub const DATAGRAM: i32 = 6;
pub const CLOSE: i32 = 7;

////////////////////////////////////////////////////////////////
// Header value types
////////////////////////////////////////////////////////////////

pub const NIL: i32 = 0;
pub const U2: i32 = 1;
pub const STR: i32 = 2;
pub const BYTE: i32 = 3;

////////////////////////////////////////////////////////////////
// Header field ids
////////////////////////////////////////////////////////////////

pub const VERSION: i32 = 0x05; // (1,1)
pub const REMOTE_ID: i32 = 0x09; // (2,1)
pub const DIGEST_ALGORITHM: i32 = 0x0e; // (3,2)
pub const NONCE: i32 = 0x13; // (4,3)
pub const USERNAME: i32 = 0x16; // (5,2)
pub const DIGEST: i32 = 0x1b; // (6,3)
pub const IDEAL_MAX: i32 = 0x1d; // (7,1)
pub const ABS_MAX: i32 = 0x21; // (8,1)
pub const ACK: i32 = 0x25; // (9,1)
pub const ACK_MORE: i32 = 0x2b; // (a,3)
pub const RECEIVE_MAX: i32 = 0x2d; // (b,1)
pub const RECEIVE_TIMEOUT: i32 = 0x31; // (c,1)
pub const ERROR_CODE: i32 = 0x35; // (d,1)
pub const PLATFORM_ID: i32 = 0x3a; // (e,2)

////////////////////////////////////////////////////////////////
// Error codes
////////////////////////////////////////////////////////////////

pub const INCOMPATIBLE_VERSION: i32 = 0xe1;
pub const BUSY: i32 = 0xe2;
pub const DIGEST_NOT_SUPPORTED: i32 = 0xe3;
pub const NOT_AUTHENTICATED: i32 = 0xe4;
pub const TIMEOUT: i32 = 0xe5;

////////////////////////////////////////////////////////////////
// Discovery
////////////////////////////////////////////////////////////////

pub const IPV4_MULTICAST_ADDR: &str = "239.255.18.76"; // RFC 2365
pub const IPV6_MULTICAST_ADDR: &str = "FF02::1"; //"FF02::137";   // use Niagara's
