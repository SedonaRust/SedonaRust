//! `String.toLowerCase(Locale)` of JDK 21 (`StringLatin1` / `StringUTF16.toLowerCase` and
//! `java.lang.ConditionalSpecialCasing`), for the call sites whose original uses the default
//! locale (`String.toLowerCase()`).
//!
//! For a locale whose language is `tr`, `az` or `lt` the JDK applies the locale-sensitive
//! rules of `SpecialCasing.txt`:
//!
//! * `tr` / `az`: `I` becomes dotless `ı` unless a combining dot above (U+0307) follows it
//!   (only marks of a combining class other than 0 and 230 between them); such a dot after
//!   an `I` is dropped; `İ` (U+0130) becomes `i`.
//! * `lt`: `I`, `J` and `Į` keep an explicit dot above (U+0307) when another accent above
//!   (combining class 230) follows; `Ì`, `Í` and `Ĩ` become `i` + U+0307 + their accent.
//!
//! Every other character, and every character in other locales, is lower-cased as
//! `str::to_lowercase` does: `İ` becomes `i` + U+0307 as in the JDK.  Difference from the
//! JDK, documented rather than reproduced: the final-sigma rule (`Σ` -> `ς`) is Rust's
//! (Unicode's case-ignorable context), not the JDK's `BreakIterator` word-boundary test, and
//! the Unicode version is Rust's.

use super::locale::Locale;

/// `str.toLowerCase(locale)`
pub fn to_lower_case(s: &str, locale: &Locale) -> String {
    let lang = locale.language.as_str();
    let (turkic, lithuanian) = (lang == "tr" || lang == "az", lang == "lt");
    if !turkic && !lithuanian {
        return s.to_lowercase();
    }
    // Walk `s` and Rust's lower-cased form side by side: every character other than 'Σ'
    // lower-cases on its own (`char::to_lowercase`), and for 'Σ' the lower-cased form
    // tells which sigma Rust's context rule picked.
    let lowered = s.to_lowercase();
    let mut lowered_at = 0;
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    for (i, &c) in chars.iter().enumerate() {
        let plain: String = if c == 'Σ' {
            lowered[lowered_at..].chars().next().map(String::from).unwrap_or_default()
        } else {
            c.to_lowercase().collect()
        };
        lowered_at += plain.len();
        let special: Option<&str> = if turkic {
            match c {
                '\u{0130}' => Some("i"),
                '\u{0307}' if is_after_i(&chars, i) => Some(""),
                'I' if !is_before_dot(&chars, i) => Some("\u{0131}"),
                _ => None,
            }
        } else {
            match c {
                'I' if is_more_above(&chars, i) => Some("i\u{0307}"),
                'J' if is_more_above(&chars, i) => Some("j\u{0307}"),
                '\u{012E}' if is_more_above(&chars, i) => Some("\u{012F}\u{0307}"),
                '\u{00CC}' => Some("i\u{0307}\u{0300}"),
                '\u{00CD}' => Some("i\u{0307}\u{0301}"),
                '\u{0128}' => Some("i\u{0307}\u{0303}"),
                _ => None,
            }
        };
        out.push_str(special.unwrap_or(&plain));
    }
    out
}

/// `String.toLowerCase()`: lower-case with the rules of the default locale.
pub fn to_lower_case_default(s: &str) -> String {
    to_lower_case(s, Locale::get_default())
}

/// `ConditionalSpecialCasing.isAfterI`: an `I` precedes, with only marks of a combining
/// class other than 0 and 230 in between.
fn is_after_i(chars: &[char], index: usize) -> bool {
    for &ch in chars[..index].iter().rev() {
        if ch == 'I' {
            return true;
        }
        let cc = combining_class(ch);
        if cc == Class::Zero || cc == Class::Above {
            return false;
        }
    }
    false
}

/// `ConditionalSpecialCasing.isBeforeDot`: a U+0307 follows, with only marks of a
/// combining class other than 0 and 230 in between.
fn is_before_dot(chars: &[char], index: usize) -> bool {
    for &ch in &chars[index + 1..] {
        if ch == '\u{0307}' {
            return true;
        }
        let cc = combining_class(ch);
        if cc == Class::Zero || cc == Class::Above {
            return false;
        }
    }
    false
}

/// `ConditionalSpecialCasing.isMoreAbove`: a mark of combining class 230 follows, with no
/// class 0 character in between.
fn is_more_above(chars: &[char], index: usize) -> bool {
    for &ch in &chars[index + 1..] {
        match combining_class(ch) {
            Class::Above => return true,
            Class::Zero => return false,
            Class::Other => {}
        }
    }
    false
}

/// The canonical combining class, as far as the conditions above need it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Class {
    Zero,
    /// 230 (`COMBINING_CLASS_ABOVE`)
    Above,
    Other,
}

fn combining_class(ch: char) -> Class {
    let cp = ch as u32;
    match NONZERO_CLASSES.binary_search_by(|&(lo, hi, _)| {
        if hi < cp {
            std::cmp::Ordering::Less
        } else if lo > cp {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Equal
        }
    }) {
        Ok(i) if NONZERO_CLASSES[i].2 => Class::Above,
        Ok(_) => Class::Other,
        Err(_) => Class::Zero,
    }
}

/// The code point ranges whose canonical combining class is not 0, and whether it is 230,
/// from JDK 21.0.10 (`jdk.internal.icu.lang.UCharacter.getCombiningClass`, the data
/// `Normalizer.getCombiningClass` reads).
const NONZERO_CLASSES: &[(u32, u32, bool)] = &[
    (0x0300, 0x0314, true),
    (0x0315, 0x033C, false),
    (0x033D, 0x0344, true),
    (0x0345, 0x0345, false),
    (0x0346, 0x0346, true),
    (0x0347, 0x0349, false),
    (0x034A, 0x034C, true),
    (0x034D, 0x034E, false),
    (0x0350, 0x0352, true),
    (0x0353, 0x0356, false),
    (0x0357, 0x0357, true),
    (0x0358, 0x035A, false),
    (0x035B, 0x035B, true),
    (0x035C, 0x0362, false),
    (0x0363, 0x036F, true),
    (0x0483, 0x0487, true),
    (0x0591, 0x0591, false),
    (0x0592, 0x0595, true),
    (0x0596, 0x0596, false),
    (0x0597, 0x0599, true),
    (0x059A, 0x059B, false),
    (0x059C, 0x05A1, true),
    (0x05A2, 0x05A7, false),
    (0x05A8, 0x05A9, true),
    (0x05AA, 0x05AA, false),
    (0x05AB, 0x05AC, true),
    (0x05AD, 0x05AE, false),
    (0x05AF, 0x05AF, true),
    (0x05B0, 0x05BD, false),
    (0x05BF, 0x05BF, false),
    (0x05C1, 0x05C2, false),
    (0x05C4, 0x05C4, true),
    (0x05C5, 0x05C5, false),
    (0x05C7, 0x05C7, false),
    (0x0610, 0x0617, true),
    (0x0618, 0x061A, false),
    (0x064B, 0x0652, false),
    (0x0653, 0x0654, true),
    (0x0655, 0x0656, false),
    (0x0657, 0x065B, true),
    (0x065C, 0x065C, false),
    (0x065D, 0x065E, true),
    (0x065F, 0x065F, false),
    (0x0670, 0x0670, false),
    (0x06D6, 0x06DC, true),
    (0x06DF, 0x06E2, true),
    (0x06E3, 0x06E3, false),
    (0x06E4, 0x06E4, true),
    (0x06E7, 0x06E8, true),
    (0x06EA, 0x06EA, false),
    (0x06EB, 0x06EC, true),
    (0x06ED, 0x06ED, false),
    (0x0711, 0x0711, false),
    (0x0730, 0x0730, true),
    (0x0731, 0x0731, false),
    (0x0732, 0x0733, true),
    (0x0734, 0x0734, false),
    (0x0735, 0x0736, true),
    (0x0737, 0x0739, false),
    (0x073A, 0x073A, true),
    (0x073B, 0x073C, false),
    (0x073D, 0x073D, true),
    (0x073E, 0x073E, false),
    (0x073F, 0x0741, true),
    (0x0742, 0x0742, false),
    (0x0743, 0x0743, true),
    (0x0744, 0x0744, false),
    (0x0745, 0x0745, true),
    (0x0746, 0x0746, false),
    (0x0747, 0x0747, true),
    (0x0748, 0x0748, false),
    (0x0749, 0x074A, true),
    (0x07EB, 0x07F1, true),
    (0x07F2, 0x07F2, false),
    (0x07F3, 0x07F3, true),
    (0x07FD, 0x07FD, false),
    (0x0816, 0x0819, true),
    (0x081B, 0x0823, true),
    (0x0825, 0x0827, true),
    (0x0829, 0x082D, true),
    (0x0859, 0x085B, false),
    (0x0898, 0x0898, true),
    (0x0899, 0x089B, false),
    (0x089C, 0x089F, true),
    (0x08CA, 0x08CE, true),
    (0x08CF, 0x08D3, false),
    (0x08D4, 0x08E1, true),
    (0x08E3, 0x08E3, false),
    (0x08E4, 0x08E5, true),
    (0x08E6, 0x08E6, false),
    (0x08E7, 0x08E8, true),
    (0x08E9, 0x08E9, false),
    (0x08EA, 0x08EC, true),
    (0x08ED, 0x08F2, false),
    (0x08F3, 0x08F5, true),
    (0x08F6, 0x08F6, false),
    (0x08F7, 0x08F8, true),
    (0x08F9, 0x08FA, false),
    (0x08FB, 0x08FF, true),
    (0x093C, 0x093C, false),
    (0x094D, 0x094D, false),
    (0x0951, 0x0951, true),
    (0x0952, 0x0952, false),
    (0x0953, 0x0954, true),
    (0x09BC, 0x09BC, false),
    (0x09CD, 0x09CD, false),
    (0x09FE, 0x09FE, true),
    (0x0A3C, 0x0A3C, false),
    (0x0A4D, 0x0A4D, false),
    (0x0ABC, 0x0ABC, false),
    (0x0ACD, 0x0ACD, false),
    (0x0B3C, 0x0B3C, false),
    (0x0B4D, 0x0B4D, false),
    (0x0BCD, 0x0BCD, false),
    (0x0C3C, 0x0C3C, false),
    (0x0C4D, 0x0C4D, false),
    (0x0C55, 0x0C56, false),
    (0x0CBC, 0x0CBC, false),
    (0x0CCD, 0x0CCD, false),
    (0x0D3B, 0x0D3C, false),
    (0x0D4D, 0x0D4D, false),
    (0x0DCA, 0x0DCA, false),
    (0x0E38, 0x0E3A, false),
    (0x0E48, 0x0E4B, false),
    (0x0EB8, 0x0EBA, false),
    (0x0EC8, 0x0ECB, false),
    (0x0F18, 0x0F19, false),
    (0x0F35, 0x0F35, false),
    (0x0F37, 0x0F37, false),
    (0x0F39, 0x0F39, false),
    (0x0F71, 0x0F72, false),
    (0x0F74, 0x0F74, false),
    (0x0F7A, 0x0F7D, false),
    (0x0F80, 0x0F80, false),
    (0x0F82, 0x0F83, true),
    (0x0F84, 0x0F84, false),
    (0x0F86, 0x0F87, true),
    (0x0FC6, 0x0FC6, false),
    (0x1037, 0x1037, false),
    (0x1039, 0x103A, false),
    (0x108D, 0x108D, false),
    (0x135D, 0x135F, true),
    (0x1714, 0x1715, false),
    (0x1734, 0x1734, false),
    (0x17D2, 0x17D2, false),
    (0x17DD, 0x17DD, true),
    (0x18A9, 0x18A9, false),
    (0x1939, 0x1939, false),
    (0x193A, 0x193A, true),
    (0x193B, 0x193B, false),
    (0x1A17, 0x1A17, true),
    (0x1A18, 0x1A18, false),
    (0x1A60, 0x1A60, false),
    (0x1A75, 0x1A7C, true),
    (0x1A7F, 0x1A7F, false),
    (0x1AB0, 0x1AB4, true),
    (0x1AB5, 0x1ABA, false),
    (0x1ABB, 0x1ABC, true),
    (0x1ABD, 0x1ABD, false),
    (0x1ABF, 0x1AC0, false),
    (0x1AC1, 0x1AC2, true),
    (0x1AC3, 0x1AC4, false),
    (0x1AC5, 0x1AC9, true),
    (0x1ACA, 0x1ACA, false),
    (0x1ACB, 0x1ACE, true),
    (0x1B34, 0x1B34, false),
    (0x1B44, 0x1B44, false),
    (0x1B6B, 0x1B6B, true),
    (0x1B6C, 0x1B6C, false),
    (0x1B6D, 0x1B73, true),
    (0x1BAA, 0x1BAB, false),
    (0x1BE6, 0x1BE6, false),
    (0x1BF2, 0x1BF3, false),
    (0x1C37, 0x1C37, false),
    (0x1CD0, 0x1CD2, true),
    (0x1CD4, 0x1CD9, false),
    (0x1CDA, 0x1CDB, true),
    (0x1CDC, 0x1CDF, false),
    (0x1CE0, 0x1CE0, true),
    (0x1CE2, 0x1CE8, false),
    (0x1CED, 0x1CED, false),
    (0x1CF4, 0x1CF4, true),
    (0x1CF8, 0x1CF9, true),
    (0x1DC0, 0x1DC1, true),
    (0x1DC2, 0x1DC2, false),
    (0x1DC3, 0x1DC9, true),
    (0x1DCA, 0x1DCA, false),
    (0x1DCB, 0x1DCC, true),
    (0x1DCD, 0x1DD0, false),
    (0x1DD1, 0x1DF5, true),
    (0x1DF6, 0x1DFA, false),
    (0x1DFB, 0x1DFB, true),
    (0x1DFC, 0x1DFD, false),
    (0x1DFE, 0x1DFE, true),
    (0x1DFF, 0x1DFF, false),
    (0x20D0, 0x20D1, true),
    (0x20D2, 0x20D3, false),
    (0x20D4, 0x20D7, true),
    (0x20D8, 0x20DA, false),
    (0x20DB, 0x20DC, true),
    (0x20E1, 0x20E1, true),
    (0x20E5, 0x20E6, false),
    (0x20E7, 0x20E7, true),
    (0x20E8, 0x20E8, false),
    (0x20E9, 0x20E9, true),
    (0x20EA, 0x20EF, false),
    (0x20F0, 0x20F0, true),
    (0x2CEF, 0x2CF1, true),
    (0x2D7F, 0x2D7F, false),
    (0x2DE0, 0x2DFF, true),
    (0x302A, 0x302F, false),
    (0x3099, 0x309A, false),
    (0xA66F, 0xA66F, true),
    (0xA674, 0xA67D, true),
    (0xA69E, 0xA69F, true),
    (0xA6F0, 0xA6F1, true),
    (0xA806, 0xA806, false),
    (0xA82C, 0xA82C, false),
    (0xA8C4, 0xA8C4, false),
    (0xA8E0, 0xA8F1, true),
    (0xA92B, 0xA92D, false),
    (0xA953, 0xA953, false),
    (0xA9B3, 0xA9B3, false),
    (0xA9C0, 0xA9C0, false),
    (0xAAB0, 0xAAB0, true),
    (0xAAB2, 0xAAB3, true),
    (0xAAB4, 0xAAB4, false),
    (0xAAB7, 0xAAB8, true),
    (0xAABE, 0xAABF, true),
    (0xAAC1, 0xAAC1, true),
    (0xAAF6, 0xAAF6, false),
    (0xABED, 0xABED, false),
    (0xFB1E, 0xFB1E, false),
    (0xFE20, 0xFE26, true),
    (0xFE27, 0xFE2D, false),
    (0xFE2E, 0xFE2F, true),
    (0x101FD, 0x101FD, false),
    (0x102E0, 0x102E0, false),
    (0x10376, 0x1037A, true),
    (0x10A0D, 0x10A0D, false),
    (0x10A0F, 0x10A0F, true),
    (0x10A38, 0x10A38, true),
    (0x10A39, 0x10A3A, false),
    (0x10A3F, 0x10A3F, false),
    (0x10AE5, 0x10AE5, true),
    (0x10AE6, 0x10AE6, false),
    (0x10D24, 0x10D27, true),
    (0x10EAB, 0x10EAC, true),
    (0x10EFD, 0x10EFF, false),
    (0x10F46, 0x10F47, false),
    (0x10F48, 0x10F4A, true),
    (0x10F4B, 0x10F4B, false),
    (0x10F4C, 0x10F4C, true),
    (0x10F4D, 0x10F50, false),
    (0x10F82, 0x10F82, true),
    (0x10F83, 0x10F83, false),
    (0x10F84, 0x10F84, true),
    (0x10F85, 0x10F85, false),
    (0x11046, 0x11046, false),
    (0x11070, 0x11070, false),
    (0x1107F, 0x1107F, false),
    (0x110B9, 0x110BA, false),
    (0x11100, 0x11102, true),
    (0x11133, 0x11134, false),
    (0x11173, 0x11173, false),
    (0x111C0, 0x111C0, false),
    (0x111CA, 0x111CA, false),
    (0x11235, 0x11236, false),
    (0x112E9, 0x112EA, false),
    (0x1133B, 0x1133C, false),
    (0x1134D, 0x1134D, false),
    (0x11366, 0x1136C, true),
    (0x11370, 0x11374, true),
    (0x11442, 0x11442, false),
    (0x11446, 0x11446, false),
    (0x1145E, 0x1145E, true),
    (0x114C2, 0x114C3, false),
    (0x115BF, 0x115C0, false),
    (0x1163F, 0x1163F, false),
    (0x116B6, 0x116B7, false),
    (0x1172B, 0x1172B, false),
    (0x11839, 0x1183A, false),
    (0x1193D, 0x1193E, false),
    (0x11943, 0x11943, false),
    (0x119E0, 0x119E0, false),
    (0x11A34, 0x11A34, false),
    (0x11A47, 0x11A47, false),
    (0x11A99, 0x11A99, false),
    (0x11C3F, 0x11C3F, false),
    (0x11D42, 0x11D42, false),
    (0x11D44, 0x11D45, false),
    (0x11D97, 0x11D97, false),
    (0x11F41, 0x11F42, false),
    (0x16AF0, 0x16AF4, false),
    (0x16B30, 0x16B36, true),
    (0x16FF0, 0x16FF1, false),
    (0x1BC9E, 0x1BC9E, false),
    (0x1D165, 0x1D169, false),
    (0x1D16D, 0x1D172, false),
    (0x1D17B, 0x1D182, false),
    (0x1D185, 0x1D189, true),
    (0x1D18A, 0x1D18B, false),
    (0x1D1AA, 0x1D1AD, true),
    (0x1D242, 0x1D244, true),
    (0x1E000, 0x1E006, true),
    (0x1E008, 0x1E018, true),
    (0x1E01B, 0x1E021, true),
    (0x1E023, 0x1E024, true),
    (0x1E026, 0x1E02A, true),
    (0x1E08F, 0x1E08F, true),
    (0x1E130, 0x1E136, true),
    (0x1E2AE, 0x1E2AE, true),
    (0x1E2EC, 0x1E2EF, true),
    (0x1E4EC, 0x1E4EE, false),
    (0x1E4EF, 0x1E4EF, true),
    (0x1E8D0, 0x1E8D6, false),
    (0x1E944, 0x1E949, true),
    (0x1E94A, 0x1E94A, false),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_rules() {
        let tr = Locale::new("tr", "", "TR", "");
        let az = Locale::new("az", "", "", "");
        let lt = Locale::new("lt", "", "LT", "");
        let en = Locale::us();
        // expected values printed by JDK 21.0.10's String.toLowerCase(Locale)
        let cases: &[(&str, &str, &str, &str)] = &[
            // input, en, tr/az, lt
            ("IBM", "ibm", "\u{0131}bm", "ibm"),
            ("\u{0130}stanbul", "i\u{0307}stanbul", "istanbul", "i\u{0307}stanbul"),
            ("I\u{0307}x", "i\u{0307}x", "ix", "i\u{0307}\u{0307}x"),
            ("I\u{0316}\u{0307}", "i\u{0316}\u{0307}", "i\u{0316}", "i\u{0307}\u{0316}\u{0307}"),
            ("I\u{0301}\u{0307}", "i\u{0301}\u{0307}", "\u{0131}\u{0301}\u{0307}", "i\u{0307}\u{0301}\u{0307}"),
            ("\u{0307}I", "\u{0307}i", "\u{0307}\u{0131}", "\u{0307}i"),
            ("J\u{0300}\u{012E}\u{0301}", "j\u{0300}\u{012F}\u{0301}", "j\u{0300}\u{012F}\u{0301}", "j\u{0307}\u{0300}\u{012F}\u{0307}\u{0301}"),
            ("\u{00CC}\u{00CD}\u{0128}", "\u{00EC}\u{00ED}\u{0129}", "\u{00EC}\u{00ED}\u{0129}", "i\u{0307}\u{0300}i\u{0307}\u{0301}i\u{0307}\u{0303}"),
            ("\u{039F}\u{0394}\u{039F}\u{03A3}", "\u{03BF}\u{03B4}\u{03BF}\u{03C2}", "\u{03BF}\u{03B4}\u{03BF}\u{03C2}", "\u{03BF}\u{03B4}\u{03BF}\u{03C2}"),
            ("Acme", "acme", "acme", "acme"),
        ];
        for (input, e_en, e_tr, e_lt) in cases {
            assert_eq!(to_lower_case(input, &en), *e_en, "en {input:?}");
            assert_eq!(to_lower_case(input, &tr), *e_tr, "tr {input:?}");
            assert_eq!(to_lower_case(input, &az), *e_tr, "az {input:?}");
            assert_eq!(to_lower_case(input, &lt), *e_lt, "lt {input:?}");
        }
    }

    #[test]
    fn classes() {
        assert_eq!(combining_class('a'), Class::Zero);
        assert_eq!(combining_class('\u{0300}'), Class::Above);
        assert_eq!(combining_class('\u{0307}'), Class::Above);
        assert_eq!(combining_class('\u{0316}'), Class::Other);
        assert_eq!(combining_class('\u{0328}'), Class::Other);
        assert!(NONZERO_CLASSES.windows(2).all(|w| w[0].1 < w[1].0));
    }
}
