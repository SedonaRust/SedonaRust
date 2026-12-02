//
// Port of src/kits/inet/native/sha1/inet_sha1.[hc]:
//
//  Description:
//      This file implements the Secure Hashing Algorithm 1 as
//      defined in FIPS PUB 180-1 published April 17, 1995.
//      (the code straight from RFC 3174)
//
//  Caveats:
//      SHA-1 is designed to work with messages less than 2^64 bits
//      long.
//

pub const SHA_SUCCESS: i32 = 0;
/// Null pointer parameter
pub const SHA_NULL: i32 = 1;
/// input data too long
pub const SHA_INPUT_TOO_LONG: i32 = 2;
/// called Input after Result
pub const SHA_STATE_ERROR: i32 = 3;

pub const SHA1_HASH_SIZE: usize = 20;

/*
 *  This structure will hold context information for the SHA-1
 *  hashing operation
 */
pub struct Sha1Context {
    /// Message Digest
    intermediate_hash: [u32; SHA1_HASH_SIZE / 4],
    /// Message length in bits
    length_low: u32,
    /// Message length in bits
    length_high: u32,
    /// Index into message block array
    message_block_index: usize,
    /// 512-bit message blocks
    message_block: [u8; 64],
    /// Is the digest computed?
    computed: bool,
    /// Is the message digest corrupted?
    corrupted: i32,
}

impl Default for Sha1Context {
    fn default() -> Self {
        Self::new()
    }
}

impl Sha1Context {
    /*
     *  SHA1Reset
     *
     *  Description:
     *      This function will initialize the SHA1Context in preparation
     *      for computing a new SHA1 message digest.
     */
    pub fn new() -> Sha1Context {
        Sha1Context {
            length_low: 0,
            length_high: 0,
            message_block_index: 0,
            intermediate_hash: [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0],
            message_block: [0; 64],
            computed: false,
            corrupted: 0,
        }
    }

    /*
     *  SHA1Result
     *
     *  Description:
     *      This function will return the 160-bit message digest into the
     *      Message_Digest array  provided by the caller.
     *      NOTE: The first octet of hash is stored in the 0th element,
     *            the last octet of hash in the 19th element.
     */
    pub fn result(&mut self, message_digest: &mut [u8; SHA1_HASH_SIZE]) -> i32 {
        if self.corrupted != 0 {
            return self.corrupted;
        }

        if !self.computed {
            self.pad_message();
            /* message may be sensitive, clear it out */
            self.message_block = [0; 64];
            self.length_low = 0; /* and clear length */
            self.length_high = 0;
            self.computed = true;
        }

        for (i, byte) in message_digest.iter_mut().enumerate() {
            *byte = (self.intermediate_hash[i >> 2] >> (8 * (3 - (i & 0x03)))) as u8;
        }

        SHA_SUCCESS
    }

    /*
     *  SHA1Input
     *
     *  Description:
     *      This function accepts an array of octets as the next portion
     *      of the message.
     */
    pub fn input(&mut self, message_array: &[u8]) -> i32 {
        if message_array.is_empty() {
            return SHA_SUCCESS;
        }

        if self.computed {
            self.corrupted = SHA_STATE_ERROR;
            return SHA_STATE_ERROR;
        }

        if self.corrupted != 0 {
            return self.corrupted;
        }
        for &byte in message_array {
            if self.corrupted != 0 {
                break;
            }
            self.message_block[self.message_block_index] = byte;
            self.message_block_index += 1;

            self.length_low = self.length_low.wrapping_add(8);
            if self.length_low == 0 {
                self.length_high = self.length_high.wrapping_add(1);
                if self.length_high == 0 {
                    /* Message is too long */
                    self.corrupted = 1;
                }
            }

            if self.message_block_index == 64 {
                self.process_message_block();
            }
        }

        SHA_SUCCESS
    }

    /*
     *  SHA1ProcessMessageBlock
     *
     *  Description:
     *      This function will process the next 512 bits of the message
     *      stored in the Message_Block array.
     *
     *  Comments:
     *      Many of the variable names in this code, especially the
     *      single character names, were used because those were the
     *      names used in the publication.
     */
    fn process_message_block(&mut self) {
        /* Constants defined in SHA-1   */
        const K: [u32; 4] = [0x5A827999, 0x6ED9EBA1, 0x8F1BBCDC, 0xCA62C1D6];
        let mut w = [0u32; 80]; /* Word sequence               */

        /*
         *  Initialize the first 16 words in the array W
         */
        for t in 0..16 {
            w[t] = u32::from_be_bytes([
                self.message_block[t * 4],
                self.message_block[t * 4 + 1],
                self.message_block[t * 4 + 2],
                self.message_block[t * 4 + 3],
            ]);
        }

        for t in 16..80 {
            w[t] = (w[t - 3] ^ w[t - 8] ^ w[t - 14] ^ w[t - 16]).rotate_left(1);
        }

        let [mut a, mut b, mut c, mut d, mut e] = self.intermediate_hash;

        for (t, &wt) in w.iter().enumerate() {
            let (f, k) = match t {
                0..=19 => ((b & c) | ((!b) & d), K[0]),
                20..=39 => (b ^ c ^ d, K[1]),
                40..=59 => ((b & c) | (b & d) | (c & d), K[2]),
                _ => (b ^ c ^ d, K[3]),
            };
            let temp = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(wt).wrapping_add(k);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }

        for (h, v) in self.intermediate_hash.iter_mut().zip([a, b, c, d, e]) {
            *h = h.wrapping_add(v);
        }

        self.message_block_index = 0;
    }

    /*
     *  SHA1PadMessage
     *
     *  Description:
     *      According to the standard, the message must be padded to an even
     *      512 bits.  The first padding bit must be a '1'.  The last 64
     *      bits represent the length of the original message.  All bits in
     *      between should be 0.  This function will pad the message
     *      according to those rules by filling the Message_Block array
     *      accordingly.  It will also call the ProcessMessageBlock function
     *      provided appropriately.  When it returns, it can be assumed that
     *      the message digest has been computed.
     */
    fn pad_message(&mut self) {
        /*
         *  Check to see if the current message block is too small to hold
         *  the initial padding bits and length.  If so, we will pad the
         *  block, process it, and then continue padding into a second
         *  block.
         */
        let index = self.message_block_index;
        self.message_block[index] = 0x80;
        self.message_block[index + 1..].fill(0);
        if index > 55 {
            self.process_message_block();
            self.message_block[..56].fill(0);
        }

        /*
         *  Store the message length as the last 8 octets
         */
        self.message_block[56..60].copy_from_slice(&self.length_high.to_be_bytes());
        self.message_block[60..64].copy_from_slice(&self.length_low.to_be_bytes());

        self.process_message_block();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sha1(parts: &[&[u8]]) -> String {
        let mut cx = Sha1Context::new();
        for p in parts {
            assert_eq!(cx.input(p), SHA_SUCCESS);
        }
        let mut digest = [0u8; 20];
        assert_eq!(cx.result(&mut digest), SHA_SUCCESS);
        digest.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")
    }

    /// The test vectors of RFC 3174 (its sha1test.c).
    #[test]
    fn rfc3174_vectors() {
        assert_eq!(sha1(&[b"abc"]), "A9 99 3E 36 47 06 81 6A BA 3E 25 71 78 50 C2 6C 9C D0 D8 9D");
        assert_eq!(
            sha1(&[b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"]),
            "84 98 3E 44 1C 3B D2 6E BA AE 4A A1 F9 51 29 E5 E5 46 70 F1"
        );
        let a = vec![b'a'; 1_000_000];
        assert_eq!(sha1(&[&a]), "34 AA 97 3C D4 C4 DA A4 F6 1E EB 2B DB AD 27 31 65 34 01 6F");
        let d = b"0123456701234567012345670123456701234567012345670123456701234567";
        assert_eq!(sha1(&[d.as_slice(); 10]), "DE A3 56 A2 CD DD 90 C7 A7 EC ED C5 EB B5 63 93 4F 46 04 52");
        assert_eq!(sha1(&[]), "DA 39 A3 EE 5E 6B 4B 0D 32 55 BF EF 95 60 18 90 AF D8 07 09");
    }

    #[test]
    fn input_after_result_is_a_state_error() {
        let mut cx = Sha1Context::new();
        let mut digest = [0u8; 20];
        cx.input(b"abc");
        cx.result(&mut digest);
        assert_eq!(cx.input(b"x"), SHA_STATE_ERROR);
        assert_eq!(cx.result(&mut [0u8; 20]), SHA_STATE_ERROR);
    }
}
