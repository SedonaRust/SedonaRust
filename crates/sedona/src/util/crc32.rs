//! `java.util.zip.CRC32` (IEEE 802.3, reflected, polynomial 0xEDB88320).
//!
//! Implemented here (30 lines) instead of pulling a crate; used by `Buf.hashCode` and by the
//! zip container written by `XWriter.setZipped`.

const fn make_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut n = 0;
    while n < 256 {
        let mut c = n as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            k += 1;
        }
        table[n] = c;
        n += 1;
    }
    table
}

static TABLE: [u32; 256] = make_table();

/// Incremental CRC-32 with the `java.util.zip.CRC32` API.
#[derive(Debug, Clone)]
pub struct Crc32 {
    crc: u32,
}

impl Default for Crc32 {
    fn default() -> Self {
        Self::new()
    }
}

impl Crc32 {
    pub fn new() -> Self {
        Crc32 { crc: 0 }
    }

    /// `CRC32.update(byte[])`
    pub fn update(&mut self, bytes: &[u8]) {
        let mut c = !self.crc;
        for &b in bytes {
            c = TABLE[((c ^ b as u32) & 0xFF) as usize] ^ (c >> 8);
        }
        self.crc = !c;
    }

    /// `CRC32.getValue()` (always in `0..=0xFFFF_FFFF`).
    pub fn value(&self) -> u32 {
        self.crc
    }

    /// `CRC32.reset()`
    pub fn reset(&mut self) {
        self.crc = 0;
    }
}

/// CRC-32 of a whole byte slice.
pub fn crc32(bytes: &[u8]) -> u32 {
    let mut c = Crc32::new();
    c.update(bytes);
    c.value()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_values() {
        assert_eq!(crc32(b""), 0);
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b"The quick brown fox jumps over the lazy dog"), 0x414F_A339);
        let mut c = Crc32::new();
        c.update(b"1234");
        c.update(b"56789");
        assert_eq!(c.value(), 0xCBF4_3926);
        c.reset();
        assert_eq!(c.value(), 0);
    }
}
