//! JDK semantics that leak into Sedona's file formats and tool output.
//!
//! The original is a Java program and several of its outputs are whatever the JDK produces:
//! `Float.toString` in IR files and `.sax` files, `Integer.toHexString` in XML escapes,
//! `String.hashCode` wherever a `HashMap` order reaches an output, and so on.  These helpers
//! reproduce those behaviours (as of Java 21, the JDK the golden files were made with) so the
//! other crates do not each reinvent them.
//!
//! Implemented here rather than taken from a crate: Rust's own float formatting already finds
//! the shortest round-tripping digits, and Java's rules on top of that (at least two digits,
//! `E` notation thresholds, the accepted input grammar including hex floats) are specific
//! enough that no crate provides them.

use super::{Exception, Result};
use std::cmp::Ordering;

////////////////////////////////////////////////////////////////
// Float.toString / Double.toString
////////////////////////////////////////////////////////////////

/// `java.lang.Float.toString(float)`.
///
/// Rules (JDK 19+, "Raffaello Giulietti" algorithm):
/// * `NaN`, `Infinity`, `-Infinity`, `0.0`, `-0.0`;
/// * otherwise the shortest decimal that rounds to the value, **but with at least two
///   digits**, picking the one closest to the true value (so `Float.MIN_VALUE` is `1.4E-45`,
///   not `1.0E-45`);
/// * `1e-3 <= |v| < 1e7` is printed in plain notation with at least one fraction digit,
///   everything else in computerized scientific notation `d.dddE[-]n`.
pub fn float_to_string(v: f32) -> String {
    if v.is_nan() {
        return "NaN".to_string();
    }
    let neg = v.is_sign_negative();
    let a = v.abs();
    let body = if a.is_infinite() {
        "Infinity".to_string()
    } else if a == 0.0 {
        "0.0".to_string()
    } else {
        let (digits, exp) = java_digits(&format!("{:e}", a), |prec| format!("{:.*e}", prec, a), 120, |s| {
            s.parse::<f32>().map(|x| x == a).unwrap_or(false)
        });
        layout(&digits, exp)
    };
    if neg {
        format!("-{}", body)
    } else {
        body
    }
}

/// `java.lang.Double.toString(double)`; see [`float_to_string`] for the rules.
pub fn double_to_string(v: f64) -> String {
    if v.is_nan() {
        return "NaN".to_string();
    }
    let neg = v.is_sign_negative();
    let a = v.abs();
    let body = if a.is_infinite() {
        "Infinity".to_string()
    } else if a == 0.0 {
        "0.0".to_string()
    } else {
        let (digits, exp) = java_digits(&format!("{:e}", a), |prec| format!("{:.*e}", prec, a), 780, |s| {
            s.parse::<f64>().map(|x| x == a).unwrap_or(false)
        });
        layout(&digits, exp)
    };
    if neg {
        format!("-{}", body)
    } else {
        body
    }
}

/// Split Rust's `{:e}` output (`1.2345e-5`, `1e10`) into its digit string and exponent.
fn split_sci(s: &str) -> (String, i32) {
    let (mant, exp) = s.split_once('e').unwrap_or((s, "0"));
    let digits: String = mant.chars().filter(|c| c.is_ascii_digit()).collect();
    (digits, exp.parse::<i32>().unwrap_or(0))
}

/// Turn Rust's shortest digits into Java's.
///
/// `shortest` is the `{:e}` rendering, `exact(p)` the correctly rounded rendering with `p`
/// fraction digits (`{:.pe}`), `max_digits` an upper bound for the number of significant
/// digits of the exact decimal expansion, and `roundtrips` tells whether a candidate string
/// parses back to the value.  Returns the digits (at least one, no trailing zeros) and the
/// decimal exponent of the first digit.
///
/// Two rules differ from Rust's:
/// * Java wants at least two digits and, when one would do, picks the two digit decimal
///   closest to the value;
/// * when the value lies exactly half way between two shortest candidates Java takes the
///   one with the even last digit.
fn java_digits(shortest: &str, exact: impl Fn(usize) -> String, max_digits: usize, roundtrips: impl Fn(&str) -> bool) -> (String, i32) {
    let (digits, exp) = split_sci(shortest);
    if digits.len() != 1 {
        return break_tie(digits, exp, &exact, max_digits, &roundtrips);
    }

    // One digit is enough to identify the value, but Java selects among the *two* digit
    // decimals that round to the value the one closest to it.  The correctly rounded two
    // digit decimal is the closest overall; when it rounds to the value it is the answer.
    let two = exact(1);
    let (two_digits, two_exp) = split_sci(&two);
    let trim = |d: String, e: i32| -> (String, i32) {
        let t = d.trim_end_matches('0');
        (if t.is_empty() { "0".to_string() } else { t.to_string() }, e)
    };
    if roundtrips(&two) {
        return trim(two_digits, two_exp);
    }

    // Otherwise the rounding interval is lopsided (the value is a power of two) and the
    // closest two digit decimal fell just outside it; the neighbour on the other side of
    // the value is then the closest one inside.
    if let Ok(n) = two_digits.parse::<i32>() {
        for delta in [-1, 1] {
            let (mut m, mut e) = (n + delta, two_exp);
            if m < 10 {
                m = 99;
                e -= 1;
            } else if m > 99 {
                m = 10;
                e += 1;
            }
            let cand = format!("{}.{}e{}", m / 10, m % 10, e);
            if roundtrips(&cand) {
                return trim(format!("{}", m), e);
            }
        }
    }
    (digits, exp)
}

/// If the value is exactly half way between `digits` and a neighbouring decimal of the
/// same length, return whichever of the two has an even last digit (provided it rounds to
/// the value); otherwise return `digits` unchanged.
fn break_tie(digits: String, exp: i32, exact: &impl Fn(usize) -> String, max_digits: usize, roundtrips: &impl Fn(&str) -> bool) -> (String, i32) {
    let n = digits.len();
    // a tie means the exact expansion is n digits, a 5, and nothing else; look at a few
    // more digits first and at all of them only if that looks like a tie
    let is_tie = |text: &str| -> Option<String> {
        let (d, e) = split_sci(text);
        if e != exp || d.len() <= n || d.as_bytes()[n] != b'5' || d.bytes().skip(n + 1).any(|c| c != b'0') {
            return None;
        }
        Some(d[..n].to_string())
    };
    if is_tie(&exact(n + 20)).is_none() {
        return (digits, exp);
    }
    let low = match is_tie(&exact(max_digits.max(n + 20))) {
        Some(low) => low,
        None => return (digits, exp),
    };
    // low is the candidate below the value, low + 1 the one above
    let low_even = (low.as_bytes()[n - 1] - b'0') % 2 == 0;
    let chosen = if low_even {
        low
    } else {
        // add one to the digit string (the last digit is odd and at most 9: a carry would
        // make it end in 0, which would not be a shortest candidate)
        let mut b = low.into_bytes();
        let last = b.len() - 1;
        if b[last] == b'9' {
            return (digits, exp);
        }
        b[last] += 1;
        String::from_utf8(b).unwrap_or_default()
    };
    if chosen == digits || chosen.is_empty() {
        return (digits, exp);
    }
    let cand = format!("{}.{}e{}", &chosen[..1], &chosen[1..], exp);
    if roundtrips(&cand) {
        (chosen, exp)
    } else {
        (digits, exp)
    }
}

/// Lay out digits `d1 d2 .. dn` with value `d1.d2..dn * 10^exp` the way Java does.
fn layout(digits: &str, exp: i32) -> String {
    let n = digits.len() as i32;
    let mut s = String::with_capacity(digits.len() + 8);
    if (-3..7).contains(&exp) {
        if exp >= 0 {
            // integer part is the first exp+1 digits
            let int_len = exp + 1;
            if n <= int_len {
                s.push_str(digits);
                for _ in n..int_len {
                    s.push('0');
                }
                s.push_str(".0");
            } else {
                s.push_str(&digits[..int_len as usize]);
                s.push('.');
                s.push_str(&digits[int_len as usize..]);
            }
        } else {
            s.push_str("0.");
            for _ in 0..(-exp - 1) {
                s.push('0');
            }
            s.push_str(digits);
        }
    } else {
        s.push_str(&digits[..1]);
        s.push('.');
        if n > 1 {
            s.push_str(&digits[1..]);
        } else {
            s.push('0');
        }
        s.push('E');
        s.push_str(&exp.to_string());
    }
    s
}

////////////////////////////////////////////////////////////////
// Float.parseFloat / Double.parseDouble
////////////////////////////////////////////////////////////////

/// `java.lang.Float.parseFloat(String)`.
///
/// Accepts exactly what the JDK accepts: surrounding whitespace (anything `<= ' '`), an
/// optional sign, `NaN`, `Infinity`, decimal literals with optional exponent, hexadecimal
/// floating point literals, and an optional `f`/`F`/`d`/`D` suffix.  The result is correctly
/// rounded.  Errors are `NumberFormatException` with the JDK's message.
pub fn parse_float(s: &str) -> Result<f32> {
    match scan_float(s)? {
        Scanned::Nan => Ok(f32::NAN),
        Scanned::Inf(neg) => Ok(if neg { f32::NEG_INFINITY } else { f32::INFINITY }),
        Scanned::Decimal(text) => text.parse::<f32>().map_err(|_| nfe(s)),
        Scanned::Hex { neg, mant, sticky, exp } => {
            let bits = round_binary(mant, sticky, exp, 24, 127) as u32;
            let v = f32::from_bits(bits);
            Ok(if neg { -v } else { v })
        }
    }
}

/// `java.lang.Double.parseDouble(String)`; see [`parse_float`].
pub fn parse_double(s: &str) -> Result<f64> {
    match scan_float(s)? {
        Scanned::Nan => Ok(f64::NAN),
        Scanned::Inf(neg) => Ok(if neg { f64::NEG_INFINITY } else { f64::INFINITY }),
        Scanned::Decimal(text) => text.parse::<f64>().map_err(|_| nfe(s)),
        Scanned::Hex { neg, mant, sticky, exp } => {
            let bits = round_binary(mant, sticky, exp, 53, 1023);
            let v = f64::from_bits(bits);
            Ok(if neg { -v } else { v })
        }
    }
}

enum Scanned {
    Nan,
    Inf(bool),
    /// A literal in the grammar Rust's `str::parse` accepts.
    Decimal(String),
    /// value = mant * 2^exp, `sticky` when non-zero bits were dropped below `mant`
    Hex { neg: bool, mant: u128, sticky: bool, exp: i64 },
}

fn nfe(s: &str) -> Exception {
    Exception::number_format(format!("For input string: \"{}\"", trim(s)))
}

/// Validate against `FloatingDecimal.readJavaFormatString`.
fn scan_float(orig: &str) -> Result<Scanned> {
    let s = trim(orig);
    if s.is_empty() {
        return Err(Exception::number_format("empty String"));
    }
    let b = s.as_bytes();
    let mut i = 0;
    let mut neg = false;
    match b[0] {
        b'-' => {
            neg = true;
            i += 1;
        }
        b'+' => i += 1,
        _ => {}
    }
    let rest = &s[i..];
    if rest.is_empty() {
        return Err(nfe(orig));
    }
    if rest.starts_with('N') {
        return if rest == "NaN" { Ok(Scanned::Nan) } else { Err(nfe(orig)) };
    }
    if rest.starts_with('I') {
        return if rest == "Infinity" { Ok(Scanned::Inf(neg)) } else { Err(nfe(orig)) };
    }
    let rb = rest.as_bytes();
    if rb.len() > 1 && rb[0] == b'0' && (rb[1] == b'x' || rb[1] == b'X') {
        return scan_hex(orig, &rest[2..], neg);
    }

    // decimal: digits [. digits] [(e|E) [sign] digits] [fFdD]
    let mut j = 0;
    let mut ndigits = 0;
    let mut seen_point = false;
    while j < rb.len() {
        match rb[j] {
            b'0'..=b'9' => ndigits += 1,
            b'.' => {
                if seen_point {
                    return Err(Exception::number_format("multiple points"));
                }
                seen_point = true;
            }
            _ => break,
        }
        j += 1;
    }
    if ndigits == 0 {
        return Err(nfe(orig));
    }
    let mant_end = j;
    let mut exp_text = String::new();
    if j < rb.len() && (rb[j] == b'e' || rb[j] == b'E') {
        j += 1;
        if j < rb.len() && (rb[j] == b'-' || rb[j] == b'+') {
            if rb[j] == b'-' {
                exp_text.push('-');
            }
            j += 1;
        }
        let start = j;
        while j < rb.len() && rb[j].is_ascii_digit() {
            j += 1;
        }
        if j == start {
            return Err(nfe(orig));
        }
        exp_text.push_str(&rest[start..j]);
    }
    if j < rb.len() {
        let last = j == rb.len() - 1;
        if !(last && matches!(rb[j], b'f' | b'F' | b'd' | b'D')) {
            return Err(nfe(orig));
        }
    }
    let mut text = String::with_capacity(rest.len() + 2);
    if neg {
        text.push('-');
    }
    text.push_str(&rest[..mant_end]);
    if !exp_text.is_empty() {
        text.push('e');
        text.push_str(&exp_text);
    }
    Ok(Scanned::Decimal(text))
}

/// Hex floating point literal after the `0x`:
/// `(hex+ .? | hex* . hex+) (p|P) [sign] digit+ [fFdD]`
fn scan_hex(orig: &str, rest: &str, neg: bool) -> Result<Scanned> {
    let rb = rest.as_bytes();
    let mut j = 0;
    let mut mant: u128 = 0;
    let mut sticky = false;
    let mut exp: i64 = 0;
    let mut int_digits = 0;
    let mut frac_digits = 0;
    let mut seen_point = false;
    while j < rb.len() {
        let c = rb[j];
        if c == b'.' {
            if seen_point {
                return Err(nfe(orig));
            }
            seen_point = true;
        } else if let Some(d) = (c as char).to_digit(16) {
            if seen_point {
                frac_digits += 1;
            } else {
                int_digits += 1;
            }
            if mant >> 120 == 0 {
                mant = (mant << 4) | d as u128;
                if seen_point {
                    exp -= 4;
                }
            } else {
                // out of room: remember that something non-zero was dropped
                if d != 0 {
                    sticky = true;
                }
                if !seen_point {
                    exp += 4;
                }
            }
        } else {
            break;
        }
        j += 1;
    }
    if int_digits + frac_digits == 0 || (seen_point && int_digits == 0 && frac_digits == 0) {
        return Err(nfe(orig));
    }
    if j >= rb.len() || !(rb[j] == b'p' || rb[j] == b'P') {
        return Err(nfe(orig));
    }
    j += 1;
    let mut exp_neg = false;
    if j < rb.len() && (rb[j] == b'-' || rb[j] == b'+') {
        exp_neg = rb[j] == b'-';
        j += 1;
    }
    let start = j;
    let mut e: i64 = 0;
    while j < rb.len() && rb[j].is_ascii_digit() {
        e = e.saturating_mul(10).saturating_add((rb[j] - b'0') as i64).min(1 << 40);
        j += 1;
    }
    if j == start {
        return Err(nfe(orig));
    }
    if j < rb.len() {
        let last = j == rb.len() - 1;
        if !(last && matches!(rb[j], b'f' | b'F' | b'd' | b'D')) {
            return Err(nfe(orig));
        }
    }
    exp += if exp_neg { -e } else { e };
    Ok(Scanned::Hex { neg, mant, sticky, exp })
}

/// Round `mant * 2^exp` (plus a sticky bit) to the nearest IEEE value with `prec` bits of
/// precision and exponent bias `bias`, ties to even; returns the bit pattern of the
/// (positive) result.
fn round_binary(mant: u128, sticky: bool, exp: i64, prec: u32, bias: i64) -> u64 {
    let frac_bits = (prec - 1) as i64;
    let exp_bits = if prec == 24 { 8 } else { 11 };
    let inf: u64 = ((1u64 << exp_bits) - 1) << frac_bits;
    if mant == 0 {
        return 0;
    }
    let bitlen = 128 - mant.leading_zeros() as i64;
    let top = exp + bitlen - 1; // exponent of the leading bit
    let emin = -(bias - 1) - frac_bits; // exponent of the lowest subnormal bit
    let q = (top - frac_bits).max(emin); // exponent of the result's lowest bit
    let shift = q - exp;
    let mut m: u128;
    if shift <= 0 {
        // exact: shift left (bitlen <= prec here so this cannot overflow)
        m = mant << (-shift) as u32;
    } else if shift > 127 {
        // far below the smallest subnormal
        return 0;
    } else {
        let sh = shift as u32;
        m = mant >> sh;
        let rem = mant & ((1u128 << sh) - 1);
        let half = 1u128 << (sh - 1);
        let round_up = rem > half || (rem == half && (sticky || (m & 1) == 1));
        if round_up {
            m += 1;
        }
    }
    let mut q = q;
    if m >> prec != 0 {
        m >>= 1;
        q += 1;
    }
    if m >> frac_bits == 0 {
        // subnormal (or zero)
        return m as u64;
    }
    let biased = q - emin + 1;
    if biased >= (1i64 << exp_bits) - 1 {
        return inf;
    }
    ((biased as u64) << frac_bits) | (m as u64 & ((1u64 << frac_bits) - 1))
}

////////////////////////////////////////////////////////////////
// Integer / Long
////////////////////////////////////////////////////////////////

/// `Integer.toHexString(int)`: unsigned, lower case, no padding.
pub fn int_to_hex_string(i: i32) -> String {
    format!("{:x}", i as u32)
}

/// `Long.toHexString(long)`: unsigned, lower case, no padding.
pub fn long_to_hex_string(i: i64) -> String {
    format!("{:x}", i as u64)
}

/// The characters `Character.digit(char, 36)` gives a value for, as `(first, last, value
/// of first)` ranges of consecutive values: the Unicode decimal digits (`Nd`) of the BMP,
/// and the ASCII and fullwidth Latin letters.  Generated from the JDK 21 runtime.
const DIGIT_RANGES: [(u16, u16, u32); 41] = [
    (0x0030, 0x0039, 0),
    (0x0041, 0x005a, 10),
    (0x0061, 0x007a, 10),
    (0x0660, 0x0669, 0),
    (0x06f0, 0x06f9, 0),
    (0x07c0, 0x07c9, 0),
    (0x0966, 0x096f, 0),
    (0x09e6, 0x09ef, 0),
    (0x0a66, 0x0a6f, 0),
    (0x0ae6, 0x0aef, 0),
    (0x0b66, 0x0b6f, 0),
    (0x0be6, 0x0bef, 0),
    (0x0c66, 0x0c6f, 0),
    (0x0ce6, 0x0cef, 0),
    (0x0d66, 0x0d6f, 0),
    (0x0de6, 0x0def, 0),
    (0x0e50, 0x0e59, 0),
    (0x0ed0, 0x0ed9, 0),
    (0x0f20, 0x0f29, 0),
    (0x1040, 0x1049, 0),
    (0x1090, 0x1099, 0),
    (0x17e0, 0x17e9, 0),
    (0x1810, 0x1819, 0),
    (0x1946, 0x194f, 0),
    (0x19d0, 0x19d9, 0),
    (0x1a80, 0x1a89, 0),
    (0x1a90, 0x1a99, 0),
    (0x1b50, 0x1b59, 0),
    (0x1bb0, 0x1bb9, 0),
    (0x1c40, 0x1c49, 0),
    (0x1c50, 0x1c59, 0),
    (0xa620, 0xa629, 0),
    (0xa8d0, 0xa8d9, 0),
    (0xa900, 0xa909, 0),
    (0xa9d0, 0xa9d9, 0),
    (0xa9f0, 0xa9f9, 0),
    (0xaa50, 0xaa59, 0),
    (0xabf0, 0xabf9, 0),
    (0xff10, 0xff19, 0),
    (0xff21, 0xff3a, 10),
    (0xff41, 0xff5a, 10),
];

/// `Character.digit(char, radix)` for a UTF-16 code unit: its value in `radix` (2..=36),
/// `None` if it is not a digit of that radix.  Surrogates are never digits, so a
/// supplementary character (such as U+1D7CE) is not one either, as in `parseInt`.
pub fn char_digit(c: u16, radix: u32) -> Option<u32> {
    let i = DIGIT_RANGES.partition_point(|&(_, last, _)| last < c);
    let (first, _, value) = *DIGIT_RANGES.get(i)?;
    if c < first {
        return None;
    }
    let d = value + (c - first) as u32;
    (d < radix).then_some(d)
}

/// `Integer.parseInt(String)`: optional `+`/`-` then decimal digits (any Unicode decimal
/// digits of the BMP, as `Character.digit` accepts them), no whitespace.
pub fn parse_int(s: &str) -> Result<i32> {
    parse_int_radix(s, 10)
}

/// `Long.parseLong(String)`.
pub fn parse_long(s: &str) -> Result<i64> {
    parse_long_radix(s, 10)
}

fn nfe_radix(s: &str, radix: u32) -> Exception {
    if radix == 10 {
        nfe_plain(s)
    } else {
        Exception::number_format(format!("For input string: \"{}\" under radix {}", s, radix))
    }
}

/// `Long.parseLong(String, int radix)` restricted to `min..=max`: optional `+`/`-`, then
/// one or more digits of the radix as `Character.digit` reads them (UTF-16 code unit by
/// code unit).
fn parse_radix(s: &str, radix: u32, min: i64, max: i64) -> Result<i64> {
    let err = || nfe_radix(s, radix);
    let units: Vec<u16> = s.encode_utf16().collect();
    let (neg, digits) = match units.first() {
        Some(&0x2d) => (true, &units[1..]),
        Some(&0x2b) => (false, &units[1..]),
        _ => (false, &units[..]),
    };
    if digits.is_empty() {
        return Err(err());
    }
    // accumulate negatively, as the JDK does, so that MIN_VALUE parses
    let mut acc: i128 = 0;
    for &c in digits {
        let d = char_digit(c, radix).ok_or_else(err)?;
        acc = acc * radix as i128 - d as i128;
        if acc < min as i128 {
            return Err(err());
        }
    }
    if !neg {
        acc = -acc;
        if acc > max as i128 {
            return Err(err());
        }
    }
    Ok(acc as i64)
}

/// `Integer.parseInt(String, int radix)`.
pub fn parse_int_radix(s: &str, radix: u32) -> Result<i32> {
    parse_radix(s, radix, i32::MIN as i64, i32::MAX as i64).map(|v| v as i32)
}

/// `Long.parseLong(String, int radix)`.
pub fn parse_long_radix(s: &str, radix: u32) -> Result<i64> {
    parse_radix(s, radix, i64::MIN, i64::MAX)
}

/// The shared front half of `Integer.decode` / `Long.decode`: sign, then `0x` / `0X` / `#`
/// (hex) or a leading `0` (octal).  Returns the string to hand to `parseXxx` (sign
/// re-attached) and the radix.
fn decode_prefix(nm: &str) -> Result<(String, u32)> {
    if nm.is_empty() {
        return Err(Exception::number_format("Zero length string"));
    }
    let (negative, mut rest) = match nm.as_bytes()[0] {
        b'-' => (true, &nm[1..]),
        b'+' => (false, &nm[1..]),
        _ => (false, nm),
    };
    let mut radix = 10;
    if rest.starts_with("0x") || rest.starts_with("0X") {
        rest = &rest[2..];
        radix = 16;
    } else if rest.starts_with('#') {
        rest = &rest[1..];
        radix = 16;
    } else if rest.starts_with('0') && rest.len() > 1 {
        rest = &rest[1..];
        radix = 8;
    }
    if rest.starts_with('-') || rest.starts_with('+') {
        return Err(Exception::number_format("Sign character in wrong position"));
    }
    Ok((if negative { format!("-{}", rest) } else { rest.to_string() }, radix))
}

/// `Integer.decode(String)`: decimal, `0x` / `0X` / `#` hexadecimal or `0` octal, with an
/// optional leading sign.
pub fn decode_int(nm: &str) -> Result<i32> {
    let (constant, radix) = decode_prefix(nm)?;
    parse_int_radix(&constant, radix)
}

/// `Long.decode(String)`.
pub fn decode_long(nm: &str) -> Result<i64> {
    let (constant, radix) = decode_prefix(nm)?;
    parse_long_radix(&constant, radix)
}

fn nfe_plain(s: &str) -> Exception {
    Exception::number_format(format!("For input string: \"{}\"", s))
}

////////////////////////////////////////////////////////////////
// String
////////////////////////////////////////////////////////////////

/// `String.hashCode()`: `s[0]*31^(n-1) + ... + s[n-1]` over UTF-16 code units, wrapping.
pub fn string_hash_code(s: &str) -> i32 {
    let mut h: i32 = 0;
    for u in s.encode_utf16() {
        h = h.wrapping_mul(31).wrapping_add(u as i32);
    }
    h
}

/// `String.length()`: the number of UTF-16 code units.
pub fn string_length(s: &str) -> usize {
    if s.is_ascii() {
        s.len()
    } else {
        s.encode_utf16().count()
    }
}

/// `String.compareTo(String)`: lexicographic over UTF-16 code units.  Only the sign of the
/// Java result is preserved.
pub fn compare_to(a: &str, b: &str) -> Ordering {
    if a.is_ascii() && b.is_ascii() {
        return a.as_bytes().cmp(b.as_bytes());
    }
    a.encode_utf16().cmp(b.encode_utf16())
}

/// `String.trim()`: strips every char `<= ' '` from both ends (not Unicode whitespace).
pub fn trim(s: &str) -> &str {
    s.trim_matches(|c: char| c <= ' ')
}

/// `String.substring(begin, end)` with UTF-16 indices.  Indices past the end are clamped; a
/// surrogate pair cut in half is dropped.
pub fn substring(s: &str, begin: usize, end: usize) -> String {
    if s.is_ascii() {
        let end = end.min(s.len());
        let begin = begin.min(end);
        return s[begin..end].to_string();
    }
    let units: Vec<u16> = s.encode_utf16().collect();
    let end = end.min(units.len());
    let begin = begin.min(end);
    char::decode_utf16(units[begin..end].iter().copied()).filter_map(|r| r.ok()).collect()
}

/// `Character.isWhitespace(char)`.
pub fn is_whitespace(c: char) -> bool {
    match c as u32 {
        0x09..=0x0D | 0x1C..=0x1F => true,
        0x20 | 0x1680 | 0x2000..=0x2006 | 0x2008..=0x200A | 0x2028 | 0x2029 | 0x205F | 0x3000 => true,
        _ => false,
    }
}

/// `Character.isDigit(char)` restricted to what the port needs (ASCII digits).
pub fn is_ascii_digit(c: char) -> bool {
    c.is_ascii_digit()
}

/// `String.valueOf(boolean)`.
pub fn bool_to_string(b: bool) -> &'static str {
    if b {
        "true"
    } else {
        "false"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Values checked against the JDK 21 runtime (`Integer.parseInt("\u0661\u0662")` is 12).
    #[test]
    fn unicode_digits() {
        assert_eq!(parse_int("\u{661}\u{662}").unwrap(), 12);
        assert_eq!(parse_int("-\u{ff11}0").unwrap(), -10);
        assert_eq!(parse_int_radix("\u{ff11}", 16).unwrap(), 1);
        assert_eq!(parse_int_radix("\u{ff41}", 16).unwrap(), 10);
        assert_eq!(parse_long("\u{966}\u{967}\u{968}").unwrap(), 12);
        assert_eq!(parse_int("\u{1d7ce}").unwrap_err().to_java_string(), "java.lang.NumberFormatException: For input string: \"\u{1d7ce}\"");
        assert!(parse_int("\u{ff41}").is_err());
        assert_eq!(char_digit(0x2f, 10), None);
        assert_eq!(char_digit(0x3a, 10), None);
        assert_eq!(char_digit(0x5a, 36), Some(35));
        assert_eq!(char_digit(0x5a, 35), None);
        assert_eq!(char_digit(0xffff, 36), None);
        assert_eq!(parse_int("2147483647").unwrap(), i32::MAX);
        assert_eq!(parse_int("-2147483648").unwrap(), i32::MIN);
        assert!(parse_int("2147483648").is_err() && parse_int("+").is_err() && parse_int("").is_err());
        assert_eq!(crate::util::Version::parse("\u{661}.0").unwrap().to_string(), "1.0");
    }

    #[test]
    fn float_specials() {
        assert_eq!(float_to_string(f32::NAN), "NaN");
        assert_eq!(float_to_string(f32::INFINITY), "Infinity");
        assert_eq!(float_to_string(f32::NEG_INFINITY), "-Infinity");
        assert_eq!(float_to_string(0.0), "0.0");
        assert_eq!(float_to_string(-0.0), "-0.0");
        assert_eq!(double_to_string(f64::NAN), "NaN");
        assert_eq!(double_to_string(f64::INFINITY), "Infinity");
        assert_eq!(double_to_string(f64::NEG_INFINITY), "-Infinity");
        assert_eq!(double_to_string(0.0), "0.0");
        assert_eq!(double_to_string(-0.0), "-0.0");
    }

    #[test]
    fn float_layout() {
        assert_eq!(float_to_string(1.0), "1.0");
        assert_eq!(float_to_string(-1.5), "-1.5");
        assert_eq!(float_to_string(100.0), "100.0");
        assert_eq!(float_to_string(1.0e7), "1.0E7");
        assert_eq!(float_to_string(9999999.0), "9999999.0");
        assert_eq!(float_to_string(1.0e10), "1.0E10");
        assert_eq!(float_to_string(1.0e-3), "0.001");
        assert_eq!(float_to_string(9.999e-4), "9.999E-4");
        assert_eq!(float_to_string(1.0e-5), "1.0E-5");
        assert_eq!(float_to_string(0.1), "0.1");
        assert_eq!(float_to_string(3.4028235e38), "3.4028235E38");
        assert_eq!(float_to_string(123456.79), "123456.79");
        assert_eq!(float_to_string(f32::MIN_POSITIVE), "1.1754944E-38");
        assert_eq!(double_to_string(1.0), "1.0");
        assert_eq!(double_to_string(1.0e7), "1.0E7");
        assert_eq!(double_to_string(1234567.125), "1234567.125");
        assert_eq!(double_to_string(1.0e-3), "0.001");
        assert_eq!(double_to_string(0.1 + 0.2), "0.30000000000000004");
        assert_eq!(double_to_string(1.0e23), "1.0E23");
        assert_eq!(double_to_string(2.0e23), "2.0E23");
        assert_eq!(double_to_string(f64::MAX), "1.7976931348623157E308");
        assert_eq!(double_to_string(f64::MIN_POSITIVE), "2.2250738585072014E-308");
        assert_eq!(double_to_string(-123.456e-20), "-1.23456E-18");
    }

    #[test]
    fn two_digit_rule() {
        // one digit would identify these, Java still prints the closest two digit decimal
        assert_eq!(float_to_string(f32::from_bits(1)), "1.4E-45");
        assert_eq!(float_to_string(f32::from_bits(2)), "2.8E-45");
        assert_eq!(double_to_string(f64::from_bits(1)), "4.9E-324");
        assert_eq!(double_to_string(f64::from_bits(2)), "9.9E-324");
        assert_eq!(double_to_string(f64::from_bits(3)), "1.5E-323");
    }

    #[test]
    fn parse_decimal() {
        assert_eq!(parse_float("1.5").unwrap(), 1.5);
        assert_eq!(parse_float("  -1.5f ").unwrap(), -1.5);
        assert_eq!(parse_float("1e3").unwrap(), 1000.0);
        assert_eq!(parse_float("1.E3D").unwrap(), 1000.0);
        assert_eq!(parse_float(".5").unwrap(), 0.5);
        assert_eq!(parse_float("+5.").unwrap(), 5.0);
        assert!(parse_float("NaN").unwrap().is_nan());
        assert!(parse_float("-NaN").unwrap().is_nan());
        assert_eq!(parse_float("Infinity").unwrap(), f32::INFINITY);
        assert_eq!(parse_float("-Infinity").unwrap(), f32::NEG_INFINITY);
        assert_eq!(parse_float("1e100").unwrap(), f32::INFINITY);
        assert_eq!(parse_double("1e-400").unwrap(), 0.0);
        assert!(parse_float("-0").unwrap().is_sign_negative());
        for bad in ["", " ", ".", "+", "-", "1e", "1e+", "1.2.3", "nan", "inf", "infinity", "1 2", "1ff", "0x", "0x1", "0x.p1", "abc", "1_0", "--1"] {
            assert!(parse_float(bad).is_err(), "{:?}", bad);
            assert!(parse_double(bad).is_err(), "{:?}", bad);
        }
        assert_eq!(parse_float("").unwrap_err().to_java_string(), "java.lang.NumberFormatException: empty String");
        assert_eq!(parse_float(" x ").unwrap_err().message(), "For input string: \"x\"");
    }

    #[test]
    fn parse_hex() {
        assert_eq!(parse_double("0x1p0").unwrap(), 1.0);
        assert_eq!(parse_double("0x1.8p1").unwrap(), 3.0);
        assert_eq!(parse_double("-0X.8P1").unwrap(), -1.0);
        assert_eq!(parse_double("0x1.p-1").unwrap(), 0.5);
        assert_eq!(parse_double("0x1.fffffffffffffp1023").unwrap(), f64::MAX);
        assert_eq!(parse_double("0x1p1024").unwrap(), f64::INFINITY);
        assert_eq!(parse_double("0x1p-1074").unwrap(), f64::from_bits(1));
        assert_eq!(parse_double("0x1p-1075").unwrap(), 0.0);
        assert_eq!(parse_double("0x1.8p-1075").unwrap(), f64::from_bits(1));
        assert_eq!(parse_float("0x1.fffffep127").unwrap(), f32::MAX);
        assert_eq!(parse_float("0x1.ffffffp127").unwrap(), f32::INFINITY);
        assert_eq!(parse_float("0x1p-149f").unwrap(), f32::from_bits(1));
        assert_eq!(parse_float("0x1.000001p0").unwrap(), 1.0);
        assert_eq!(parse_float("0x1.000003p0").unwrap(), f32::from_bits(0x3f800002));
    }

    #[test]
    fn strings() {
        assert_eq!(int_to_hex_string(-1), "ffffffff");
        assert_eq!(int_to_hex_string(255), "ff");
        assert_eq!(string_hash_code(""), 0);
        assert_eq!(string_hash_code("hello"), 99162322);
        assert_eq!(string_hash_code("sedona::Component"), {
            let mut h: i32 = 0;
            for b in "sedona::Component".bytes() {
                h = h.wrapping_mul(31).wrapping_add(b as i32);
            }
            h
        });
        assert_eq!(trim(" \t a b \n\u{0}"), "a b");
        assert_eq!(trim("\u{a0}a"), "\u{a0}a");
        assert_eq!(string_length("a\u{1F600}"), 3);
        assert_eq!(substring("hello", 1, 3), "el");
        assert_eq!(substring("h\u{e9}llo", 1, 3), "\u{e9}l");
        assert!(is_whitespace(' ') && is_whitespace('\t') && is_whitespace('\u{1f}'));
        assert!(!is_whitespace('\u{a0}') && !is_whitespace('\u{2007}') && !is_whitespace('a'));
        assert_eq!(compare_to("a", "b"), Ordering::Less);
        assert_eq!(parse_int("+12").unwrap(), 12);
        assert!(parse_int(" 12").is_err());
    }
}
