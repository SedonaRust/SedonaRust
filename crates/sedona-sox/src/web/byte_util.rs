//! Port of `sedona.web.ByteUtil`.  Owner: track (b).
//!
//! The original writes through a `PrintWriter`, which swallows I/O errors; the only
//! failure it reports is the `ArrayIndexOutOfBoundsException` of `System.arraycopy` when
//! a row runs outside the array (`offset < 0`, or `offset + length` past its end).  The
//! offsets and lengths are Java `int`s: a negative length dumps nothing.
//!
//! The stdout variants write through `new PrintWriter(System.out)` and only flush it at
//! the end, so when a row fails only what the writer's buffers had already passed on
//! reaches stdout: see [`unflushed_cut`].

use super::out_print;
use sedona::util::{text_util, Exception, Result};
use std::io::Write;

/// Dump a byte array to standard out (nothing for `None`).
pub fn hex_dump(b: Option<&[u8]>) {
    if let Some(b) = b {
        // cannot fail: the whole array is in range
        let _ = hex_dump_range(b, 0, b.len() as i32);
    }
}

/// Dump a slice of a byte array to standard out.
pub fn hex_dump_range(b: &[u8], offset: i32, length: i32) -> Result<()> {
    let mut buf = Vec::new();
    let r = hex_dump_to(&mut buf, Some(b), offset, length);
    match r {
        Ok(()) => out_print(&String::from_utf8_lossy(&buf)),
        Err(_) => out_print(&String::from_utf8_lossy(&buf[..unflushed_cut(buf.len())])),
    }
    r
}

/// How much of `n` chars printed to `new PrintWriter(System.out)` reaches stdout when the
/// writer is never flushed.  The chars go through a `BufferedWriter` (8192 chars), which
/// hands each full buffer to the `OutputStreamWriter`'s encoder; the encoder fills its own
/// 8192-byte buffer and writes it out only when the next chars overflow it.  So after `k`
/// full char buffers, `k - 1` byte buffers have been written (the dump is ASCII: one byte
/// per char).
pub(crate) fn unflushed_cut(n: usize) -> usize {
    const BUF: usize = 8192;
    (n / BUF).saturating_sub(1) * BUF
}

/// `System.arraycopy(b, src_pos, row, 0, len)`'s bounds checks (HotSpot's messages).
fn arraycopy_check(b: &[u8], src_pos: i32, len: i32) -> Result<()> {
    let aioobe = |msg: String| Exception::new("java.lang.ArrayIndexOutOfBoundsException", msg);
    if src_pos < 0 {
        return Err(aioobe(format!("arraycopy: source index {} out of bounds for byte[{}]", src_pos, b.len())));
    }
    let last = (len as u32).wrapping_add(src_pos as u32);
    if last as u64 > b.len() as u64 {
        return Err(aioobe(format!("arraycopy: last source index {} out of bounds for byte[{}]", last, b.len())));
    }
    Ok(())
}

/// Dump a byte array to the given writer: rows of 16 bytes, `off: xxxxxxxx xxxxxxxx ...  chars`.
pub fn hex_dump_to(out: &mut dyn Write, b: Option<&[u8]>, offset: i32, length: i32) -> Result<()> {
    let b = match b {
        Some(b) => b,
        None => return Ok(()),
    };
    let mut i: i32 = 0;
    while i < length {
        // get the row
        let row_len = 16.min(length - i);
        let start = offset.wrapping_add(i);
        arraycopy_check(b, start, row_len)?;
        let row = &b[start as usize..start as usize + row_len as usize];

        let mut line = String::new();
        // print buffer offset
        line.push_str(&text_util::pad_left(&format!("{:x}", start as u32), 3));
        line.push(':');

        // print in hex
        for j in 0..16 {
            if j % 4 == 0 {
                line.push(' ');
            }
            if j >= row.len() {
                line.push_str("  ");
            } else {
                line.push_str(&text_util::byte_to_hex_string(row[j] as i32));
            }
        }
        line.push_str("  ");

        // print in ascii
        for &c in row {
            line.push(text_util::byte_to_char(c as i32, '.'));
        }
        line.push('\n');
        // PrintWriter swallows I/O errors
        let _ = out.write_all(line.as_bytes());
        i += row_len;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::web::capture_stdout;

    /// Measured on the original jar: `hexDump(new byte[40960], 0, 50000)` prints 139264
    /// bytes, then throws; with 4096/5000 it prints nothing.
    #[test]
    fn partial_output_before_aioobe() {
        let (r, out) = capture_stdout(|| hex_dump_range(&[0; 40960], 0, 50000));
        assert_eq!(
            r.unwrap_err().to_java_string(),
            "java.lang.ArrayIndexOutOfBoundsException: arraycopy: last source index 40976 out of bounds for byte[40960]"
        );
        assert_eq!(out.len(), 139264);
        assert!(out.starts_with("  0: 00000000 "));
        let (r, out) = capture_stdout(|| hex_dump_range(&[0; 4096], 0, 5000));
        assert!(r.is_err());
        assert_eq!(out, "");
    }

    #[test]
    fn int_arguments() {
        // a negative length dumps nothing
        let (r, out) = capture_stdout(|| hex_dump_range(&[1, 2, 3], 0, -1));
        assert!(r.is_ok());
        assert_eq!(out, "");
        // a negative offset fails in arraycopy
        let e = hex_dump_to(&mut Vec::new(), Some(&[1, 2, 3]), -1, 2).unwrap_err();
        assert_eq!(e.to_java_string(), "java.lang.ArrayIndexOutOfBoundsException: arraycopy: source index -1 out of bounds for byte[3]");
        // offset + i wraps as a Java int
        let e = hex_dump_to(&mut Vec::new(), Some(&[1, 2, 3]), i32::MAX - 3, 20).unwrap_err();
        assert_eq!(
            e.to_java_string(),
            "java.lang.ArrayIndexOutOfBoundsException: arraycopy: last source index 2147483660 out of bounds for byte[3]"
        );
    }
}
