//! Port of `sedona.util.Base64`: encode and decode binary data in Base 64.
//!
//! This is the original's own implementation, ported line by line because its handling of
//! malformed input (skipped characters, early padding) is observable.

use super::{Exception, Result};

const ENCODE_TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

const PAD: u8 = b'=';

/// Encode the specified string (its UTF-8 bytes).
pub fn encode_str(s: &str) -> String {
    encode(s.as_bytes())
}

/// Encode the specified byte array without line breaks.
pub fn encode(buf: &[u8]) -> String {
    encode_lines(buf, -1)
}

/// Encode the specified byte array.
///
/// `linelen` is the number of characters per line in the output, -1 indicates no line
/// breaks.
pub fn encode_lines(buf: &[u8], linelen: i32) -> String {
    let mut pos = 0;
    let mut sbuf = String::with_capacity(buf.len() * 4 / 3 + 4);
    let mut bytes_remaining = buf.len();
    let mut index = 0;
    while bytes_remaining >= 3 {
        let i0 = buf[index] >> 2;
        let i1 = ((buf[index] & 0x3) << 4) + (buf[index + 1] >> 4);
        let i2 = ((buf[index + 1] & 0xF) << 2) + (buf[index + 2] >> 6);
        let i3 = buf[index + 2] & 0x3f;
        pos = append(&mut sbuf, ENCODE_TABLE[i0 as usize], linelen, pos);
        pos = append(&mut sbuf, ENCODE_TABLE[i1 as usize], linelen, pos);
        pos = append(&mut sbuf, ENCODE_TABLE[i2 as usize], linelen, pos);
        pos = append(&mut sbuf, ENCODE_TABLE[i3 as usize], linelen, pos);
        bytes_remaining -= 3;
        index += 3;
    }

    if bytes_remaining > 0 {
        let mut remainder = [0u8; 3];
        remainder[..bytes_remaining].copy_from_slice(&buf[index..index + bytes_remaining]);

        let last_out = if bytes_remaining == 1 { 2 } else { 3 };
        let i0 = remainder[0] >> 2;
        let i1 = ((remainder[0] & 0x3) << 4) + (remainder[1] >> 4);
        let i2 = ((remainder[1] & 0xF) << 2) + (remainder[2] >> 6);
        pos = append(&mut sbuf, ENCODE_TABLE[i0 as usize], linelen, pos);
        if last_out > 1 {
            pos = append(&mut sbuf, ENCODE_TABLE[i1 as usize], linelen, pos);
        }
        if last_out > 2 {
            pos = append(&mut sbuf, ENCODE_TABLE[i2 as usize], linelen, pos);
        }
        let pad_count = 4 - last_out;
        for _ in 0..pad_count {
            pos = append(&mut sbuf, PAD, linelen, pos);
        }
    }

    sbuf
}

/// Append a character to the specified buffer inserting line breaks if necessary to conform
/// to the linelen.
fn append(sbuf: &mut String, ch: u8, linelen: i32, mut pos: i32) -> i32 {
    if linelen != -1 {
        if pos == linelen {
            sbuf.push('\n');
            pos = 0;
        }
        pos += 1;
    }
    sbuf.push(ch as char);
    pos
}

/// Decode the specified source string.
///
/// Characters outside the alphabet are skipped (in the original's peculiar way), decoding
/// stops at the first group containing padding, and fewer than four trailing characters are
/// ignored.  Errors mirror the exceptions of the original: `IllegalStateException` for
/// "Unexpected end of input." and `StringIndexOutOfBoundsException` when skipping runs off
/// the end of the string.
pub fn decode(src: &str) -> Result<Vec<u8>> {
    let src: Vec<u16> = src.encode_utf16().collect();
    let char_at = |i: usize| -> Result<u16> {
        src.get(i).copied().ok_or_else(|| {
            Exception::new(
                "java.lang.StringIndexOutOfBoundsException",
                format!("Index {} out of bounds for length {}", i, src.len()),
            )
        })
    };
    let mut res = Vec::with_capacity(src.len() * 6 / 8);
    let mut index = 0usize;
    let mut bytes_remaining = src.len();
    while bytes_remaining >= 4 {
        let mut val = [0i32; 4];
        for (k, v) in val.iter_mut().enumerate() {
            *v = get_val(char_at(index + k)?);
            while *v == -2 && bytes_remaining > 0 {
                index += 1;
                bytes_remaining -= 1;
                if bytes_remaining > 0 {
                    *v = get_val(char_at(index + k)?);
                }
            }
            if bytes_remaining == 0 {
                return Err(Exception::illegal_state("Unexpected end of input."));
            }
        }

        let mut group: i32 = 0;
        let mut pad_count = 0;
        for (k, &v) in val.iter().enumerate() {
            if v != -1 {
                group |= v << (18 - 6 * k as i32);
            } else {
                pad_count += 1;
            }
        }

        res.push(((group & 0xFF0000) >> 16) as u8);
        if val[2] != -1 {
            res.push(((group & 0xFF00) >> 8) as u8);
            if val[3] != -1 {
                res.push((group & 0xFF) as u8);
            }
        }

        if pad_count > 0 {
            bytes_remaining = 0;
        } else {
            bytes_remaining -= 4;
        }
        index += 4;
    }
    Ok(res)
}

/// Decode the specified source string to a string (UTF-8, malformed input replaced).
pub fn decode_to_string(s: &str) -> Result<String> {
    Ok(String::from_utf8_lossy(&decode(s)?).into_owned())
}

/// Get the value for the specified character.  If the character is the pad character, -1 is
/// returned; -2 for anything outside the alphabet.
fn get_val(ch: u16) -> i32 {
    if ch == PAD as u16 {
        return -1;
    }
    let val = ch as i32;
    if (65..=90).contains(&val) {
        val - 65
    } else if (97..=122).contains(&val) {
        val - 71
    } else if (48..=57).contains(&val) {
        val + 4
    } else if val == 43 {
        62
    } else if val == 47 {
        63
    } else {
        -2
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc4648_vectors() {
        let cases = [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foob", "Zm9vYg=="), ("fooba", "Zm9vYmE="), ("foobar", "Zm9vYmFy")];
        for (plain, enc) in cases {
            assert_eq!(encode_str(plain), enc);
            assert_eq!(decode(enc).unwrap(), plain.as_bytes());
            assert_eq!(decode_to_string(enc).unwrap(), plain);
        }
    }

    #[test]
    fn line_breaks() {
        assert_eq!(encode_lines(b"foobar", 4), "Zm9v\nYmFy");
        assert_eq!(encode_lines(b"foobar", 3), "Zm9\nvYm\nFy");
        assert_eq!(encode_lines(b"fo", 2), "Zm\n8=");
    }

    #[test]
    fn quirks() {
        // fewer than four chars left: ignored
        assert_eq!(decode("Zg").unwrap(), b"");
        assert_eq!(decode("Zm9vYg").unwrap(), b"foo");
        // skipping junk runs off the end of the string
        assert_eq!(decode("Zm9*").unwrap_err().class, "java.lang.StringIndexOutOfBoundsException");
        // a skipped character between groups
        assert_eq!(decode("Zm9v\nYmFy").unwrap(), b"foobar");
        assert_eq!(decode("****").unwrap_err().to_java_string(), "java.lang.IllegalStateException: Unexpected end of input.");
        // junk followed by enough data is skipped
        assert_eq!(decode("*Zm9vYmFy").unwrap(), b"foobar");
    }
}
