//! `java.util.Random`.  Owner: track (a) dasp.
//!
//! `DaspSocket` draws session ids, nonces and the first sequence number of each
//! `SendWindow` from one shared `Random`.  The values are not reproducible (the JDK seeds
//! from the clock), so only the algorithm matters: the 48-bit LCG
//! (`seed = (seed * 0x5DEECE66D + 0xB) & ((1 << 48) - 1)`, `nextInt() = (int)(seed >>> 16)`),
//! seeded like `new Random()` from a time-based value.  `Random` is thread-safe in Java
//! (an `AtomicLong` seed); this one is too.

use std::sync::atomic::{AtomicI64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const MULTIPLIER: i64 = 0x5DEECE66D;
const ADDEND: i64 = 0xB;
const MASK: i64 = (1i64 << 48) - 1;

/// `Random.seedUniquifier`: successive `new Random()` calls get different seeds even when
/// the clock has not moved.
static SEED_UNIQUIFIER: AtomicI64 = AtomicI64::new(8682522807148012);

/// See the module documentation.
#[derive(Debug)]
pub struct JavaRandom {
    seed: AtomicI64,
}

impl JavaRandom {
    /// `new Random()`: `this(seedUniquifier() ^ System.nanoTime())`.
    pub fn new() -> JavaRandom {
        let uniq = loop {
            let current = SEED_UNIQUIFIER.load(Ordering::Relaxed);
            let next = current.wrapping_mul(1181783497276652981);
            if SEED_UNIQUIFIER.compare_exchange(current, next, Ordering::Relaxed, Ordering::Relaxed).is_ok() {
                break next;
            }
        };
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos() as i64).unwrap_or(0);
        JavaRandom::with_seed(uniq ^ nanos)
    }

    /// `new Random(seed)`
    pub fn with_seed(seed: i64) -> JavaRandom {
        JavaRandom { seed: AtomicI64::new((seed ^ MULTIPLIER) & MASK) }
    }

    /// `next(bits)`
    fn next(&self, bits: u32) -> i32 {
        let mut old = self.seed.load(Ordering::Relaxed);
        loop {
            let next = old.wrapping_mul(MULTIPLIER).wrapping_add(ADDEND) & MASK;
            match self.seed.compare_exchange_weak(old, next, Ordering::Relaxed, Ordering::Relaxed) {
                Ok(_) => return ((next as u64) >> (48 - bits)) as i32,
                Err(cur) => old = cur,
            }
        }
    }

    /// `nextInt()`
    pub fn next_int(&self) -> i32 {
        self.next(32)
    }
}

impl Default for JavaRandom {
    fn default() -> Self {
        JavaRandom::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_jdk_sequence() {
        // new Random(42).nextInt() x3 on the JDK
        let r = JavaRandom::with_seed(42);
        assert_eq!(r.next_int(), -1170105035);
        assert_eq!(r.next_int(), 234785527);
        assert_eq!(r.next_int(), -1360544799);
    }
}
