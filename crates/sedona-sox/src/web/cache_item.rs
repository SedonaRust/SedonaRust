//! Port of `sedona.web.CacheItem`.  Owner: track (b).

use std::fmt;

/// A cached value with its timestamps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CacheItem {
    pub value: Vec<u8>,
    pub last_ticks: i64,
    pub stale_ticks: i64,
}

impl CacheItem {
    pub fn new(value: Vec<u8>, last_ticks: i64) -> CacheItem {
        CacheItem { value, last_ticks, stale_ticks: 0 }
    }

    /// `stale()`
    pub fn stale(&self) -> bool {
        self.stale_ticks > 0
    }

    /// `stale(long staleTime)`
    pub fn set_stale(&mut self, stale_time: i64) {
        self.stale_ticks = stale_time;
    }
}

impl fmt::Display for CacheItem {
    /// The value as UTF-8 (Java decodes with replacement, so the hex fallback is never
    /// taken) followed by ` [lastTicks]`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = String::from_utf16_lossy(&decode_utf8_java(&self.value));
        write!(f, "{} [{}]", text, self.last_ticks)
    }
}

/// `new String(bytes, "UTF-8")`: malformed input replaced by U+FFFD with the JDK's
/// replacement lengths (an encoded surrogate `ED A0 80` is one U+FFFD, three with
/// `String::from_utf8_lossy`).  Copied from `sedonac::parser::tokenizer::decode_utf8_java`,
/// which mirrors `sun.nio.cs.UTF_8.Decoder`.
pub(crate) fn decode_utf8_java(src: &[u8]) -> Vec<u16> {
    const REPL: u16 = 0xFFFD;
    let not_cont = |b: u8| (b & 0xc0) != 0x80;
    let mut out = Vec::with_capacity(src.len());
    let sl = src.len();
    let mut sp = 0;
    while sp < sl {
        let b1 = src[sp];
        let rem = sl - sp;
        if b1 < 0x80 {
            out.push(b1 as u16);
            sp += 1;
        } else if (0xc2..=0xdf).contains(&b1) {
            // 2 bytes, 11 bits: 110xxxxx 10xxxxxx (C0/C1 are overlong: malformed below)
            if rem < 2 {
                // underflow at end of input: the rest is one malformed run
                out.push(REPL);
                break;
            }
            let b2 = src[sp + 1];
            if not_cont(b2) {
                out.push(REPL);
                sp += 1;
                continue;
            }
            out.push(((b1 as u16 & 0x1f) << 6) | (b2 as u16 & 0x3f));
            sp += 2;
        } else if (0xe0..=0xef).contains(&b1) {
            // 3 bytes, 16 bits: 1110xxxx 10xxxxxx 10xxxxxx
            let mal3_2 = |b2: u8| (b1 == 0xe0 && (b2 & 0xe0) == 0x80) || not_cont(b2);
            if rem < 3 {
                if rem > 1 && mal3_2(src[sp + 1]) {
                    out.push(REPL);
                    sp += 1;
                    continue;
                }
                out.push(REPL);
                break;
            }
            let (b2, b3) = (src[sp + 1], src[sp + 2]);
            if mal3_2(b2) || not_cont(b3) {
                // malformedN(3)
                out.push(REPL);
                sp += if mal3_2(b2) { 1 } else { 2 };
                continue;
            }
            let c = (((b1 as u32 & 0x0f) << 12) | ((b2 as u32 & 0x3f) << 6) | (b3 as u32 & 0x3f)) as u16;
            out.push(if (0xd800..=0xdfff).contains(&c) { REPL } else { c });
            sp += 3;
        } else if (0xf0..=0xf7).contains(&b1) {
            // 4 bytes, 21 bits: 11110xxx 10xxxxxx 10xxxxxx 10xxxxxx
            let mal4_2 = |b2: u8| {
                (b1 == 0xf0 && !(0x90..=0xbf).contains(&b2))
                    || (b1 == 0xf4 && (b2 & 0xf0) != 0x80)
                    || not_cont(b2)
            };
            if rem < 4 {
                if b1 > 0xf4 || (rem > 1 && mal4_2(src[sp + 1])) {
                    out.push(REPL);
                    sp += 1;
                    continue;
                }
                if rem > 2 && not_cont(src[sp + 2]) {
                    out.push(REPL);
                    sp += 2;
                    continue;
                }
                out.push(REPL);
                break;
            }
            let (b2, b3, b4) = (src[sp + 1], src[sp + 2], src[sp + 3]);
            let uc = ((b1 as u32 & 0x07) << 18)
                | ((b2 as u32 & 0x3f) << 12)
                | ((b3 as u32 & 0x3f) << 6)
                | (b4 as u32 & 0x3f);
            if not_cont(b2) || not_cont(b3) || not_cont(b4) || !(0x10000..=0x10ffff).contains(&uc) {
                // malformedN(4)
                out.push(REPL);
                sp += if b1 > 0xf4 || mal4_2(b2) {
                    1
                } else if not_cont(b3) {
                    2
                } else {
                    3
                };
                continue;
            }
            let v = uc - 0x10000;
            out.push(0xd800 | (v >> 10) as u16);
            out.push(0xdc00 | (v & 0x3ff) as u16);
            sp += 4;
        } else {
            out.push(REPL);
            sp += 1;
        }
    }
    out
}
