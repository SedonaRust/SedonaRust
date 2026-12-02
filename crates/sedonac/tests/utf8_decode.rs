//! `Tokenizer.readFile(Location, InputStream)` decodes UTF-8 like Java's
//! `InputStreamReader(UTF-8)`, including the malformed-input replacement lengths.
//!
//! `tests/data/parser/utf8.txt` was produced by `tests/java/GenUtf8.java`, which runs the
//! original `Tokenizer.readFile` from `reference/sedona/lib/sedonac.jar`.

use std::path::Path;

use sedonac::compiler::Compiler;
use sedonac::compiler_exception::CompilerError;
use sedonac::location::Location;
use sedonac::parser::tokenizer::decode_utf8_java;
use sedonac::parser::Tokenizer;

fn unhex(s: &str) -> Vec<u8> {
    if s == "-" {
        return Vec::new();
    }
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect()
}

#[test]
fn utf8_decode_matches_java() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/parser/utf8.txt");
    let text = std::fs::read_to_string(path).unwrap();
    let mut n = 0;
    for line in text.lines() {
        let (input, expected) = line.split_once(' ').unwrap();
        let input = unhex(input);
        let expected: Vec<u16> = if expected == "-" {
            Vec::new()
        } else {
            (0..expected.len() / 4)
                .map(|i| u16::from_str_radix(&expected[4 * i..4 * i + 4], 16).unwrap())
                .collect()
        };
        let loc = Location::new(Some("x"), 0, 0);
        let got = Tokenizer::read_stream(&loc, &mut &input[..]).unwrap();
        assert_eq!(got, expected, "input {:02x?}", &input[..input.len().min(64)]);
        assert_eq!(decode_utf8_java(&input), expected);
        n += 1;
    }
    assert!(n > 4000);
}

/// The reviewer's case: an encoded surrogate in a string literal is one U+FFFD, so the
/// column of a later error matches the original (`3:17` there; line 1 here).
#[test]
fn encoded_surrogate_is_one_char() {
    let src = b"  Str s = \"a\xED\xA0\x80b\" #";
    let buf = Tokenizer::read_stream(&Location::new(Some("B.sedona"), 0, 0), &mut &src[..]).unwrap();
    assert_eq!(buf.iter().filter(|&&c| c == 0xFFFD).count(), 1);
    let mut c = Compiler::new();
    let mut t = Tokenizer::new(Some(&c), "B.sedona", buf);
    match t.tokenize(&mut c) {
        Err(CompilerError::Compiler(e)) => {
            assert_eq!(e.msg, "Unexpected token '#'");
            assert_eq!(e.location.unwrap().to_string(), "B.sedona:1:17");
        }
        other => panic!("expected error, got {:?}", other.map(|t| t.len())),
    }
}
