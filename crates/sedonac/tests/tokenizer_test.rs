//! Port of `sedonac/test/TokenizerTest.java`.
//!
//! Same checks in the same order; the number of verifies must match the Java run recorded
//! in `testdata/golden/sedonac-test.out` (`TokenizerTest.test [281 verifies]`).

use sedona::Buf;
use sedonac::compiler::Compiler;
use sedonac::compiler_exception::CResult;
use sedonac::parser::token::{self, Token, TokenValue};
use sedonac::parser::Tokenizer;

#[derive(Default)]
struct Verifier {
    verified: usize,
}

impl Verifier {
    #[track_caller]
    fn verify(&mut self, cond: bool) {
        assert!(cond, "verify failed");
        self.verified += 1;
    }

    #[track_caller]
    fn verify_eq<T: PartialEq + std::fmt::Debug>(&mut self, a: T, b: T) {
        assert_eq!(a, b);
        self.verified += 1;
    }

    fn tokenize_result(&self, s: &str) -> CResult<Vec<Token>> {
        let mut c = Compiler::new();
        let mut t = Tokenizer::new(Some(&c), "test", s.encode_utf16().collect());
        t.tokenize(&mut c)
    }

    #[track_caller]
    fn tokenize(&self, s: &str) -> Vec<Token> {
        match self.tokenize_result(s) {
            Ok(t) => t,
            Err(e) => panic!("tokenize {:?}: {}", s, e),
        }
    }

    #[track_caller]
    fn verify_bad(&mut self, s: &str) {
        let r = self.tokenize_result(s);
        if let Ok(t) = &r {
            println!("ERROR: {}", t[0]);
        }
        self.verify(r.is_err());
    }

    #[track_caller]
    fn verify_id(&mut self, s: &str) {
        let t = self.tokenize(s).remove(0);
        self.verify_eq(t.type_, token::ID);
        self.verify_eq(t.value.to_string(), s.to_string());
    }

    #[track_caller]
    fn verify_str(&mut self, s: &str, expected: &str) {
        let t = self.tokenize(&format!("\"{}\"", s)).remove(0);
        self.verify_eq(t.type_, token::STR_LITERAL);
        match &t.value {
            TokenValue::Str(v) => self.verify_eq(v.as_str(), expected),
            other => panic!("not a string: {:?}", other),
        }
    }

    #[track_caller]
    fn verify_int(&mut self, s: &str, expected: i32) {
        let t = self.tokenize(s).remove(0);
        self.verify_eq(t.type_, token::INT_LITERAL);
        match t.value {
            TokenValue::Int(v) => self.verify_eq(v, expected),
            other => panic!("not an int: {:?}", other),
        }
    }

    #[track_caller]
    fn verify_long(&mut self, s: &str, expected: i64) {
        let t = self.tokenize(s).remove(0);
        self.verify_eq(t.type_, token::LONG_LITERAL);
        match t.value {
            TokenValue::Long(v) => self.verify_eq(v, expected),
            other => panic!("not a long: {:?}", other),
        }
    }

    #[track_caller]
    fn verify_float(&mut self, s: &str, expected: f32) {
        let t = self.tokenize(s).remove(0);
        self.verify_eq(t.type_, token::FLOAT_LITERAL);
        match t.value {
            // Float.equals compares floatToIntBits
            TokenValue::Float(v) => self.verify_eq(v.to_bits(), expected.to_bits()),
            other => panic!("not a float: {:?}", other),
        }
    }

    #[track_caller]
    fn verify_double(&mut self, s: &str, expected: f64) {
        let t = self.tokenize(s).remove(0);
        self.verify_eq(t.type_, token::DOUBLE_LITERAL);
        match t.value {
            TokenValue::Double(v) => self.verify_eq(v.to_bits(), expected.to_bits()),
            other => panic!("not a double: {:?}", other),
        }
    }

    #[track_caller]
    fn verify_time(&mut self, s: &str, expected: i64) {
        let t = self.tokenize(s).remove(0);
        self.verify_eq(t.type_, token::TIME_LITERAL);
        match t.value {
            TokenValue::Long(v) => self.verify_eq(v, expected),
            other => panic!("not a time: {:?}", other),
        }
    }

    #[track_caller]
    fn verify_buf(&mut self, s: &str, expected: &[u8]) {
        let toks = self.tokenize(s);
        let t = &toks[0];
        self.verify_eq(t.type_, token::BUF_LITERAL);
        let actual: &Buf = match &t.value {
            TokenValue::Buf(b) => b,
            other => panic!("not a buf: {:?}", other),
        };
        self.verify_eq(actual.size(), expected.len());
        for i in 0..actual.size() {
            self.verify_eq(actual.as_slice()[i], expected[i]);
        }
    }

    #[track_caller]
    fn verify_symbol(&mut self, type_: i32, s: &str) {
        let t = self.tokenize(s).remove(0);
        self.verify_eq(t.type_, type_);
        self.verify_eq(t.to_string(), s.to_string());
    }

    #[track_caller]
    fn verify_tokens(&mut self, s: &str, ids: &[i32]) {
        let toks = self.tokenize(s);
        self.verify_eq(toks.len() - 1, ids.len());
        for (i, id) in ids.iter().enumerate() {
            self.verify_eq(toks[i].type_, *id);
        }
        self.verify_eq(toks[toks.len() - 1].type_, token::EOF);
    }
}

#[test]
fn tokenizer_test() {
    let mut v = Verifier::default();

    // id literals
    v.verify_id("a");
    v.verify_id("x010");

    // int literals
    v.verify_int("0", 0);
    v.verify_int("2", 2);
    v.verify_int("123", 123);
    v.verify_int("123456789", 123456789);
    v.verify_int("0xab", 0xab);
    v.verify_int("0x1234ABCD", 0x1234ABCD);
    v.verify_int("0xffffffff", 0xffffffffu32 as i32);
    v.verify_int("0xf0ffffff", 0xf0ffffffu32 as i32);
    v.verify_int("0x7fffffff", 0x7fffffff);
    v.verify_int("2147483647", 2147483647);
    v.verify_int("'x'", 'x' as i32);
    v.verify_int("'!'", '!' as i32);
    v.verify_int("'\n'", '\n' as i32);
    v.verify_int("'\r'", '\r' as i32);
    v.verify_int("'\t'", '\t' as i32);
    v.verify_int("'\0'", 0);
    v.verify_int("'\\\\'", '\\' as i32);
    v.verify_int("'\"'", '"' as i32);
    v.verify_int("'\\''", '\'' as i32);
    v.verify_bad("0x1aabbccdd");
    v.verify_bad("0xaabbccdd_00112233");
    v.verify_bad("2147483649");

    // long literals
    v.verify_long("0L", 0);
    v.verify_long("66l", 66);
    v.verify_long("1234567890L", 1234567890);
    v.verify_long("1234567890_000L", 1234567890000);
    v.verify_long("0xaabbccddl", 0xaabbccdd);
    v.verify_long("0xaabbccdd_00112233L", 0xaabbccdd00112233u64 as i64);
    v.verify_bad("398387493938383983954943943L");
    v.verify_bad("0x1_aabbccdd_00112233L");

    // float literals
    v.verify_float("0f", 0.0);
    v.verify_float("0e0", 0.0);
    v.verify_float("0e10000", 0.0);
    v.verify_float("2f", 2.0);
    v.verify_float("0.0", 0.0);
    v.verify_float("0.0e0", 0.0);
    v.verify_float("0.2", 0.2);
    v.verify_float("2e-1", 0.2);
    v.verify_float("0.2e-1", 0.02);
    v.verify_float("200f", 200.0);
    v.verify_float("2e2", 200.0);
    v.verify_float("2e+2", 200.0);
    v.verify_float("12345.0088", 12345.0088);
    v.verify_float("1_0e__1__", 100.0);
    v.verify_float("1e2f", 100.0);
    v.verify_float("1.2e1", 12.0);

    // double literals
    v.verify_double("0d", 0.0);
    v.verify_double("0e0d", 0.0);
    v.verify_double("0e100d", 0.0);
    v.verify_double("2D", 2.0);
    v.verify_double("0.0d", 0.0);
    v.verify_double("0.0e0d", 0.0);
    v.verify_double("0.2d", 0.2);
    v.verify_double("2e-1d", 0.2);
    v.verify_double("200D", 200.0);
    v.verify_double("2e2d", 200.0);
    v.verify_double("2e+2d", 200.0);
    v.verify_double("12345.0088D", 12345.0088);
    v.verify_double("1.23450088e4D", 12345.0088);

    // time literals
    v.verify_time("0ns", 0);
    v.verify_time("0min", 0);
    v.verify_time("0ns", 0);
    v.verify_time("5ns", 5);
    v.verify_time("1ms", 1000 * 1000);
    v.verify_time("1sec", 1000 * 1000 * 1000);
    v.verify_time("1min", 60 * 1000 * 1000 * 1000);
    v.verify_time("1hr", 60 * 60 * 1000 * 1000 * 1000);
    v.verify_time("0.5ms", 500 * 1000);
    v.verify_time("3.2ms", 3200 * 1000);
    v.verify_time("0.001sec", 1000 * 1000);
    v.verify_time("0.25min", 15 * 1000 * 1000 * 1000);
    v.verify_time("24hr", 24 * 60 * 60 * 1000 * 1000 * 1000);
    v.verify_time("876000hr", 876000 * 60 * 60 * 1000 * 1000 * 1000); // 100yr
    v.verify_time("1days", 24 * 60 * 60 * 1000 * 1000 * 1000); // 1day
    v.verify_time("0.5days", 12 * 60 * 60 * 1000 * 1000 * 1000); // 1/2yr
    v.verify_time("30days", 30 * 24 * 60 * 60 * 1000 * 1000 * 1000); // 1day
    v.verify_time("36500days", 876000 * 60 * 60 * 1000 * 1000 * 1000); // 100yr

    // string literals
    v.verify_str("", "");
    v.verify_str("x", "x");
    v.verify_str("\\\"hi\\\"", "\"hi\"");
    v.verify_str("\\\\", "\\");
    v.verify_str("hello world", "hello world");
    v.verify_str("hello\\nworld", "hello\nworld");
    v.verify_str("{\\t\\n\\r\\0}", "{\t\n\r\0}");

    // bytes literals
    v.verify_buf("0x[]", &[]);
    v.verify_buf("0x[ ]", &[]);
    v.verify_buf("0x[00]", &[0]);
    v.verify_buf("0x[0001]", &[0, 1]);
    v.verify_buf("0x[0001]", &[0, 1]);
    v.verify_buf("0x[cafe BABE]", &[0xca, 0xfe, 0xba, 0xbe]);
    v.verify_buf("0x[0123 4567 89ab cd ef]", &[0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef]);

    // symbols
    v.verify_symbol(token::DOT, ".");
    v.verify_symbol(token::COMMA, ",");
    v.verify_symbol(token::SEMICOLON, ";");
    v.verify_symbol(token::COLON, ":");
    v.verify_symbol(token::PLUS, "+");
    v.verify_symbol(token::MINUS, "-");
    v.verify_symbol(token::STAR, "*");
    v.verify_symbol(token::SLASH, "/");
    v.verify_symbol(token::PERCENT, "%");
    v.verify_symbol(token::AMP, "&");
    v.verify_symbol(token::PIPE, "|");
    v.verify_symbol(token::DOUBLE_AMP, "&&");
    v.verify_symbol(token::DOUBLE_PIPE, "||");
    v.verify_symbol(token::CARET, "^");
    v.verify_symbol(token::QUESTION, "?");
    v.verify_symbol(token::BANG, "!");
    v.verify_symbol(token::TILDE, "~");
    v.verify_symbol(token::LSHIFT, "<<");
    v.verify_symbol(token::RSHIFT, ">>");
    v.verify_symbol(token::EQ, "==");
    v.verify_symbol(token::NOT_EQ, "!=");
    v.verify_symbol(token::GT, ">");
    v.verify_symbol(token::GT_EQ, ">=");
    v.verify_symbol(token::LT, "<");
    v.verify_symbol(token::LT_EQ, "<=");
    v.verify_symbol(token::INCREMENT, "++");
    v.verify_symbol(token::DECREMENT, "--");
    v.verify_symbol(token::ARROW, "->");
    v.verify_symbol(token::LBRACE, "{");
    v.verify_symbol(token::RBRACE, "}");
    v.verify_symbol(token::LBRACKET, "[");
    v.verify_symbol(token::RBRACKET, "]");
    v.verify_symbol(token::LPAREN, "(");
    v.verify_symbol(token::RPAREN, ")");
    v.verify_symbol(token::ASSIGN, "=");

    // keywords
    let t = v.tokenize("class")[0].type_;
    v.verify_eq(t, token::CLASS);
    let t = v.tokenize("int")[0].type_;
    v.verify_eq(t, token::INT);
    let t = v.tokenize("while")[0].type_;
    v.verify_eq(t, token::WHILE);

    // comments
    v.verify_tokens("8 /* 1 2 3 */ 6f", &[token::INT_LITERAL, token::FLOAT_LITERAL]);
    v.verify_tokens("hi // 1 2 \n \"3\"+u", &[token::ID, token::STR_LITERAL, token::PLUS, token::ID]);

    // testdata/golden/sedonac-test.out: "-- sedonac.test.TokenizerTest.test [281 verifies]"
    assert_eq!(v.verified, 281);
}
