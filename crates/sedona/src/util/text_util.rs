//! Port of `sedona.util.TextUtil`.
//!
//! Java strings are sequences of UTF-16 code units and the original's widths, indices and
//! truncations count those units; the functions here do the same (see [`super::java`]).
//!
//! JDK dependency: `kb()` uses `new DecimalFormat("#.#kb")`.  The needed subset (at most one
//! fraction digit, HALF_EVEN) is implemented in [`kb`] with exact integer arithmetic.

use super::java;
use super::{Exception, Result};
use std::cmp::Ordering;
use std::fmt::Display;

////////////////////////////////////////////////////////////////
// Byte Conversions
////////////////////////////////////////////////////////////////

/// Byte to decimal string.
pub fn byte_to_string(b: i32) -> String {
    b.to_string()
}

/// Byte to two character hex string (only the low 8 bits of `b` are used).
pub fn byte_to_hex_string(b: i32) -> String {
    format!("{:02x}", b & 0xFF)
}

/// Translate the byte into an ASCII char if it is printable.  If not return the given
/// unprintable char.
pub fn byte_to_char(b: i32, unprintable: char) -> char {
    if !(32..=126).contains(&b) {
        unprintable
    } else {
        b as u8 as char
    }
}

/// A 32-bit integer to a hex string, but guarantee that the string is eight chars long by
/// padding with leading zeros.
pub fn int_to_hex_string(i: i32) -> String {
    int_to_hex_string_min(i, 8)
}

/// A 32-bit integer to a hex string, but guarantee that the string is `min_chars` chars
/// long by padding with leading zeros.  A `min_chars` outside 1..=8 means 8.
pub fn int_to_hex_string_min(i: i32, min_chars: i32) -> String {
    let min_chars = if !(1..=8).contains(&min_chars) { 8 } else { min_chars as usize };
    format!("{:0width$x}", i as u32, width = min_chars)
}

/// Return hex string of bytes.
pub fn to_hex_string(b: &[u8]) -> String {
    let mut s = String::with_capacity(b.len() * 2);
    for &x in b {
        s.push_str(&byte_to_hex_string(x as i32));
    }
    s
}

////////////////////////////////////////////////////////////////
// Character Conversions
////////////////////////////////////////////////////////////////

/// Convert a character to a digit.  For example the char '3' will return 3.
pub fn char_to_int(c: char) -> Result<i32> {
    let x = c as i32 - '0' as i32;
    if !(0..=9).contains(&x) {
        return Err(Exception::illegal_argument(format!("'{}'", c)));
    }
    Ok(x)
}

/// Convert the given hex character to a digit.  For instance '0' -> 0, 'A' -> 10,
/// 'f' -> 15.
pub fn hex_char_to_int(c: char) -> Result<i32> {
    match c.to_digit(16) {
        Some(x) if c.is_ascii() => Ok(x as i32),
        _ => Err(Exception::illegal_argument(format!("'{}'", c))),
    }
}

/// Check if all the characters in a given string are hexadecimal, i.e [0-9], [A-F], [a-f].
pub fn is_hex(s: &str) -> bool {
    s.chars().all(|c| c.is_ascii_hexdigit())
}

/// Parse a hexadecimal string into a long.  This method deals with unsigned longs (which
/// java.lang.Long doesn't).  More than 16 digits silently overflow, as in the original.
pub fn parse_hex_long(s: &str) -> Result<i64> {
    let mut x: i64 = 0;
    for c in s.chars() {
        x = (x << 4).wrapping_add(hex_char_to_int(c)? as i64);
    }
    Ok(x)
}

////////////////////////////////////////////////////////////////
// Literals
////////////////////////////////////////////////////////////////

/// Get s as a Java/C string literal (without the quotes).
pub fn to_literal(s: &str) -> Result<String> {
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '\0' => out.push_str("\\0"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '$' => out.push_str("\\$"),
            _ => {
                if c < ' ' {
                    return Err(Exception::illegal_state("Escape sequences not implemented"));
                }
                out.push(c);
            }
        }
    }
    Ok(out)
}

/// Unescape the specified string literal.
pub fn from_literal(s: &str) -> Result<String> {
    if !s.contains('\\') {
        return Ok(s.to_string());
    }
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('0') => out.push('\0'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('\\') => out.push('\\'),
            Some('"') => out.push('"'),
            Some('$') => out.push('$'),
            Some(_) => return Err(Exception::illegal_state(format!("Unknown escape sequence: {}", s))),
            None => {
                let len = java::string_length(s);
                return Err(Exception::new(
                    "java.lang.StringIndexOutOfBoundsException",
                    format!("Index {} out of bounds for length {}", len, len),
                ));
            }
        }
    }
    Ok(out)
}

////////////////////////////////////////////////////////////////
// Padding
////////////////////////////////////////////////////////////////

/// Get a string which is a number of spaces (empty if `num` is negative).
pub fn get_spaces(num: i32) -> String {
    if num <= 0 {
        String::new()
    } else {
        " ".repeat(num as usize)
    }
}

/// Pad to the right.
pub fn pad(s: &str, width: i32) -> String {
    pad_right(s, width)
}

/// Pad the given string with spaces to the right so that it is the given width.  If
/// s.length() is greater than width, s is returned.
pub fn pad_right(s: &str, width: i32) -> String {
    let len = java::string_length(s) as i32;
    if len >= width {
        return s.to_string();
    }
    let mut buf = String::with_capacity(width as usize);
    buf.push_str(s);
    buf.push_str(&get_spaces(width - len));
    buf
}

/// Pad the given string with spaces to the left so that it is the given width.  If
/// s.length() is greater than width, s is returned.
pub fn pad_left(s: &str, width: i32) -> String {
    let len = java::string_length(s) as i32;
    if len >= width {
        return s.to_string();
    }
    let mut buf = String::with_capacity(width as usize);
    buf.push_str(&get_spaces(width - len));
    buf.push_str(s);
    buf
}

/// Ensure that the given string is no more than 'max' characters long.
pub fn truncate(s: &str, max: usize) -> String {
    if java::string_length(s) > max {
        java::substring(s, 0, max)
    } else {
        s.to_string()
    }
}

////////////////////////////////////////////////////////////////
// Case Conversions
////////////////////////////////////////////////////////////////

/// Do an ASCII only upper case conversion.  Case conversion with Locale can result in
/// unexpected side effects.
pub fn to_upper_case_char(c: char) -> char {
    c.to_ascii_uppercase()
}

/// Do an ASCII only lower case conversion.  Case conversion with Locale can result in
/// unexpected side effects.
pub fn to_lower_case_char(c: char) -> char {
    c.to_ascii_lowercase()
}

/// Do an ASCII only upper case conversion.
pub fn to_upper_case(s: &str) -> String {
    s.to_ascii_uppercase()
}

/// Do an ASCII only lower case conversion.
pub fn to_lower_case(s: &str) -> String {
    s.to_ascii_lowercase()
}

/// Capitalize a string using java bean conventions.  For instance "fooBar" becomes
/// "FooBar", for use such as "getFooBar".
///
/// The original throws `ArrayIndexOutOfBoundsException` for the empty string; here the
/// empty string is returned unchanged.
pub fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) => {
            let mut out = String::with_capacity(s.len());
            out.push(to_upper_case_char(c));
            out.push_str(chars.as_str());
            out
        }
        None => String::new(),
    }
}

/// Decapitalize a string using java bean conventions.  For instance "FooBar" becomes
/// "fooBar".  (Empty string: see [`capitalize`].)
pub fn decapitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) => {
            let mut out = String::with_capacity(s.len());
            out.push(to_lower_case_char(c));
            out.push_str(chars.as_str());
            out
        }
        None => String::new(),
    }
}

/// Comparator for two strings with ASCII case insensitivity (the original's
/// `caseInsensitiveComparator`): compares the ASCII-lowercased strings by UTF-16 code unit.
pub fn case_insensitive_compare(a: &str, b: &str) -> Ordering {
    java::compare_to(&to_lower_case(a), &to_lower_case(b))
}

////////////////////////////////////////////////////////////////
// Class
////////////////////////////////////////////////////////////////

/// Get the simple classname without the package name, and if an array type, then strip off
/// the trailing semicolon.
///
/// The original throws `StringIndexOutOfBoundsException` when nothing follows the last dot;
/// here the empty string is returned.
pub fn get_class_name(class_name: &str) -> String {
    let mut name = match class_name.rfind('.') {
        Some(x) => &class_name[x + 1..],
        None => class_name,
    };
    if name.ends_with(';') {
        name = &name[..name.len() - 1];
    }
    name.to_string()
}

/// Get the package name from a fully qualified classname, `None` if no package is
/// specified.
pub fn get_package_name(class_name: &str) -> Option<String> {
    class_name.rfind('.').map(|x| class_name[..x].to_string())
}

////////////////////////////////////////////////////////////////
// Misc
////////////////////////////////////////////////////////////////

/// Return string for number of bytes, e.g. `   1.5kb (1536 bytes)`.
pub fn kb(bytes: i32) -> String {
    format!("{} ({} bytes)", pad_left(&format_kb(bytes), 8), bytes)
}

/// `new DecimalFormat("#.#kb").format(bytes / 1024.0)`: at most one fraction digit rounded
/// HALF_EVEN (`0.5kb`, `1kb`, `120.6kb`), and `-0kb` for negative values that round to
/// zero.
fn format_kb(bytes: i32) -> String {
    let neg = bytes < 0;
    let n = (bytes as i64).unsigned_abs();
    // tenths of a kb, rounded half-even; n/1024 is exact in binary so this is what
    // DecimalFormat computes from the double
    let scaled = n * 10;
    let mut tenths = scaled / 1024;
    let rem = scaled % 1024;
    if rem > 512 || (rem == 512 && tenths % 2 == 1) {
        tenths += 1;
    }
    let int_part = tenths / 10;
    let frac = tenths % 10;
    let mut s = String::new();
    if neg {
        s.push('-');
    }
    s.push_str(&int_part.to_string());
    if frac != 0 {
        s.push('.');
        s.push_str(&frac.to_string());
    }
    s.push_str("kb");
    s
}

////////////////////////////////////////////////////////////////
// perl-like stuff
////////////////////////////////////////////////////////////////

/// Parse a string into an array, using a given delimiter.  The empty string gives an empty
/// array; otherwise empty pieces (leading, trailing, repeated delimiters) are kept.
pub fn split(s: &str, delim: char) -> Vec<String> {
    if s.is_empty() {
        return Vec::new();
    }
    s.split(delim).map(|x| x.to_string()).collect()
}

/// Parse a string into an array, using a given delimiter, and trim the whitespace from ends
/// each string.
pub fn split_and_trim(s: &str, delim: char) -> Vec<String> {
    trim(split(s, delim))
}

/// Join the list of items together with the specified separator.
pub fn join<T: Display>(items: &[T], sep: &str) -> String {
    join_range(items, 0, items.len(), sep)
}

/// Join the list of items together with the specified separator.  Start index is
/// inclusive, end index is exclusive.
pub fn join_range<T: Display>(items: &[T], start_index: usize, end_index: usize, sep: &str) -> String {
    let mut s = String::new();
    for (i, item) in items.iter().enumerate().take(end_index).skip(start_index) {
        if i > start_index {
            s.push_str(sep);
        }
        s.push_str(&item.to_string());
    }
    s
}

/// Join an array into a string, using a given delimiter.
pub fn join_char<T: Display>(v: &[T], delim: char) -> String {
    let mut buf = [0u8; 4];
    join(v, delim.encode_utf8(&mut buf))
}

/// Trim all the Strings in the specified array (`String.trim()` semantics: every char
/// `<= ' '` is stripped from both ends).
pub fn trim(mut list: Vec<String>) -> Vec<String> {
    for s in list.iter_mut() {
        let t = java::trim(s);
        if t.len() != s.len() {
            *s = t.to_string();
        }
    }
    list
}

/// Trim the whitespace (`Character.isWhitespace`) from the beginning of a string.
pub fn trim_left(s: &str) -> String {
    s.trim_start_matches(java::is_whitespace).to_string()
}

/// Trim the whitespace (`Character.isWhitespace`) from the end of a string.
pub fn trim_right(s: &str) -> String {
    s.trim_end_matches(java::is_whitespace).to_string()
}

/// Replace, in the given text, all occurences of the old string with the new string.
///
/// An empty `old_str` reproduces the original's behaviour: an empty text becomes `new_str`,
/// anything else fails with `StringIndexOutOfBoundsException`.
pub fn replace(text: &str, old_str: &str, new_str: &str) -> Result<String> {
    if old_str.is_empty() {
        if text.is_empty() {
            return Ok(new_str.to_string());
        }
        return Err(empty_pattern());
    }
    Ok(text.replace(old_str, new_str))
}

/// Returns the index (in UTF-16 code units) within `buffer` of the first occurrence of the
/// specified substring, or -1.
pub fn index_of(buffer: &str, pattern: &str) -> Result<i32> {
    index_of_from(buffer, pattern, 0)
}

/// Returns the index (in UTF-16 code units) within `buffer` of the first occurrence of the
/// specified substring, starting at the specified index.
///
/// There is no restriction on the value of from_index.  If it is negative, it has the same
/// effect as if it were zero: this entire string may be searched.  If it is greater than
/// the length of this string, -1 is returned.  An empty pattern fails the way the original
/// does (`StringIndexOutOfBoundsException`) unless the search range is empty.
pub fn index_of_from(buffer: &str, pattern: &str, from_index: i32) -> Result<i32> {
    let buf: Vec<u16> = buffer.encode_utf16().collect();
    let pat: Vec<u16> = pattern.encode_utf16().collect();
    let z = from_index.max(0) as usize;
    if z >= buf.len() {
        return Ok(-1);
    }
    if pat.is_empty() {
        return Err(empty_pattern());
    }
    if pat.len() > buf.len() - z {
        return Ok(-1);
    }
    Ok(buf[z..].windows(pat.len()).position(|w| w == pat.as_slice()).map(|i| (i + z) as i32).unwrap_or(-1))
}

fn empty_pattern() -> Exception {
    Exception::new("java.lang.StringIndexOutOfBoundsException", "Index 0 out of bounds for length 0")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes() {
        assert_eq!(byte_to_string(-5), "-5");
        assert_eq!(byte_to_hex_string(0), "00");
        assert_eq!(byte_to_hex_string(0xab), "ab");
        assert_eq!(byte_to_hex_string(-1), "ff");
        assert_eq!(byte_to_hex_string(0x1ff), "ff");
        assert_eq!(byte_to_char(65, '.'), 'A');
        assert_eq!(byte_to_char(31, '.'), '.');
        assert_eq!(byte_to_char(127, '.'), '.');
        assert_eq!(byte_to_char(126, '.'), '~');
        assert_eq!(byte_to_char(-1, '?'), '?');
        assert_eq!(int_to_hex_string(0xab), "000000ab");
        assert_eq!(int_to_hex_string(-1), "ffffffff");
        assert_eq!(int_to_hex_string_min(0xab, 4), "00ab");
        assert_eq!(int_to_hex_string_min(0xabcde, 4), "abcde");
        assert_eq!(int_to_hex_string_min(0xab, 0), "000000ab");
        assert_eq!(int_to_hex_string_min(0xab, 9), "000000ab");
        assert_eq!(to_hex_string(&[0, 1, 0xfe]), "0001fe");
    }

    #[test]
    fn chars() {
        assert_eq!(char_to_int('7').unwrap(), 7);
        assert_eq!(char_to_int('a').unwrap_err().to_java_string(), "java.lang.IllegalArgumentException: 'a'");
        assert_eq!(hex_char_to_int('0').unwrap(), 0);
        assert_eq!(hex_char_to_int('A').unwrap(), 10);
        assert_eq!(hex_char_to_int('f').unwrap(), 15);
        assert_eq!(hex_char_to_int('g').unwrap_err().message(), "'g'");
        assert!(is_hex("09afAF") && is_hex(""));
        assert!(!is_hex("0x1"));
        assert_eq!(parse_hex_long("ff").unwrap(), 255);
        assert_eq!(parse_hex_long("ffffffffffffffff").unwrap(), -1);
        assert_eq!(parse_hex_long("").unwrap(), 0);
        assert!(parse_hex_long("xyz").is_err());
    }

    #[test]
    fn literals() {
        assert_eq!(to_literal("a\n\"b\"\\$\0\r\t").unwrap(), "a\\n\\\"b\\\"\\\\\\$\\0\\r\\t");
        assert_eq!(to_literal("\u{1}").unwrap_err().to_java_string(), "java.lang.IllegalStateException: Escape sequences not implemented");
        assert_eq!(from_literal("a\\n\\\"b\\\"\\\\\\$\\0\\r\\t").unwrap(), "a\n\"b\"\\$\0\r\t");
        assert_eq!(from_literal("plain").unwrap(), "plain");
        assert_eq!(from_literal("a\\q").unwrap_err().message(), "Unknown escape sequence: a\\q");
        assert_eq!(from_literal("a\\").unwrap_err().class, "java.lang.StringIndexOutOfBoundsException");
    }

    #[test]
    fn padding() {
        assert_eq!(get_spaces(0), "");
        assert_eq!(get_spaces(-3), "");
        assert_eq!(get_spaces(3), "   ");
        assert_eq!(get_spaces(120).len(), 120);
        assert_eq!(pad("ab", 4), "ab  ");
        assert_eq!(pad_right("abcd", 2), "abcd");
        assert_eq!(pad_left("ab", 4), "  ab");
        assert_eq!(pad_left("ab", -1), "ab");
        assert_eq!(truncate("hello", 3), "hel");
        assert_eq!(truncate("hi", 3), "hi");
    }

    #[test]
    fn cases() {
        assert_eq!(to_upper_case("aZ\u{e9}1"), "AZ\u{e9}1");
        assert_eq!(to_lower_case("aZ\u{c9}1"), "az\u{c9}1");
        assert_eq!(capitalize("fooBar"), "FooBar");
        assert_eq!(decapitalize("FooBar"), "fooBar");
        assert_eq!(capitalize(""), "");
        assert_eq!(case_insensitive_compare("abc", "ABD"), Ordering::Less);
        assert_eq!(case_insensitive_compare("ABC", "abc"), Ordering::Equal);
        assert_eq!(get_class_name("sedona.util.TextUtil"), "TextUtil");
        assert_eq!(get_class_name("[Lsedona.Foo;"), "Foo");
        assert_eq!(get_class_name("Foo"), "Foo");
        assert_eq!(get_package_name("sedona.util.TextUtil").as_deref(), Some("sedona.util"));
        assert_eq!(get_package_name("Foo"), None);
    }

    #[test]
    fn kilobytes() {
        assert_eq!(kb(0), "     0kb (0 bytes)");
        assert_eq!(kb(1024), "     1kb (1024 bytes)");
        assert_eq!(kb(1536), "   1.5kb (1536 bytes)");
        assert_eq!(kb(512), "   0.5kb (512 bytes)");
        assert_eq!(kb(-51), "    -0kb (-51 bytes)");
        assert_eq!(kb(563), "   0.5kb (563 bytes)");
        assert_eq!(kb(564), "   0.6kb (564 bytes)");
        assert_eq!(kb(10), "     0kb (10 bytes)");
        assert_eq!(kb(123456), " 120.6kb (123456 bytes)");
    }

    #[test]
    fn splitting() {
        assert_eq!(split("", ','), Vec::<String>::new());
        assert_eq!(split("abc", ','), vec!["abc"]);
        assert_eq!(split("a,b,,c,", ','), vec!["a", "b", "", "c", ""]);
        assert_eq!(split(",", ','), vec!["", ""]);
        assert_eq!(split_and_trim(" a , b\t,c ", ','), vec!["a", "b", "c"]);
        assert_eq!(join(&["a", "b", "c"], ", "), "a, b, c");
        assert_eq!(join::<String>(&[], ", "), "");
        assert_eq!(join_range(&[1, 2, 3, 4], 1, 3, "-"), "2-3");
        assert_eq!(join_char(&["a", "b"], '/'), "a/b");
        assert_eq!(trim_left(" \t a b "), "a b ");
        assert_eq!(trim_right(" a b \n "), " a b");
        assert_eq!(trim_left("\u{a0}a"), "\u{a0}a");
    }

    #[test]
    fn replacing() {
        assert_eq!(replace("aXbXc", "X", "--").unwrap(), "a--b--c");
        assert_eq!(replace("aaa", "aa", "b").unwrap(), "ba");
        assert_eq!(replace("abc", "x", "y").unwrap(), "abc");
        assert_eq!(replace("aaa", "a", "aa").unwrap(), "aaaaaa");
        assert_eq!(replace("", "", "z").unwrap(), "z");
        assert!(replace("a", "", "z").is_err());
        assert_eq!(index_of("hello world", "o").unwrap(), 4);
        assert_eq!(index_of_from("hello world", "o", 5).unwrap(), 7);
        assert_eq!(index_of_from("hello world", "o", -5).unwrap(), 4);
        assert_eq!(index_of_from("hello", "o", 99).unwrap(), -1);
        assert_eq!(index_of("hello", "xyz").unwrap(), -1);
        assert_eq!(index_of("aab", "ab").unwrap(), 1);
    }
}
