//
// Original Work:
//   Copyright (c) 2006, Brian Frank and Andy Frank
//
// Derivative Work:
//   Copyright (c) 2007 Tridium, Inc.
//   Licensed under the Academic Free License version 3.0
//
// History:
//   16 Aug 06  Brian Frank  Creation
//

//! Port of `sedonac.parser.Tokenizer`.

use super::token::{self, Token, TokenValue};
use crate::compiler::Compiler;
use crate::compiler_exception::{CResult, CompilerError, CompilerException};
use crate::location::Location;
use sedona::util::{java, text_util, Exception};
use sedona::Buf;
use std::io::Read;
use std::path::Path;

/// Tokenizer for sedona program parser.
///
/// The buffer is UTF-16 code units, like the Java `char[]`, so columns count the same way.
/// The original keeps a `Compiler` (for `err` and the doc flag); here `tokenize` takes it.
#[derive(Debug, Clone)]
pub struct Tokenizer {
    pub filename: String,
    pub buf: Vec<u16>,
    pub pos: usize,
    /// current char, -1 at end
    pub cur: i32,
    /// next char, -1 at end
    pub peek: i32,
    pub line: i32,
    pub col: i32,
    /// keep doc comments (`compiler.doc || compiler.md`)
    pub doc: bool,
}

/// `(char)c` in a Java string concatenation.  A lone surrogate cannot be held by a Rust
/// string; it prints as `?`, which is what Java's UTF-8 output encoder writes for it.
fn jchar(c: i32) -> char {
    char::from_u32((c as u16) as u32).unwrap_or('?')
}

/// Decode UTF-8 the way `new InputStreamReader(in, "UTF-8")` does (JDK `sun.nio.cs.UTF_8`
/// decoder, malformed input replaced by U+FFFD).  The replacement *lengths* differ from
/// `String::from_utf8_lossy`: e.g. an encoded surrogate `ED A0 80` is one U+FFFD in Java
/// (three in Rust), and any truncated sequence at end of input is a single U+FFFD
/// (`CharsetDecoder.decode` with `endOfInput` reports the remaining bytes as one malformed
/// run).  Mirrors `UTF_8.Decoder.decodeArrayLoop` and `malformedN`; `StreamDecoder`'s
/// 8192-byte chunking does not change the result.
pub fn decode_utf8_java(src: &[u8]) -> Vec<u16> {
    const REPL: u16 = 0xFFFD;
    let not_cont = |b: u8| (b & 0xc0) != 0x80;
    let mut out = Vec::with_capacity(src.len());
    let sl = src.len();
    let mut sp = 0;
    while sp < sl {
        let b1 = src[sp];
        let rem = sl - sp;
        if b1 < 0x80 {
            out.push(b1 as u16);
            sp += 1;
        } else if (0xc2..=0xdf).contains(&b1) {
            // 2 bytes, 11 bits: 110xxxxx 10xxxxxx (C0/C1 are overlong: malformed below)
            if rem < 2 {
                // underflow at end of input: the rest is one malformed run
                out.push(REPL);
                break;
            }
            let b2 = src[sp + 1];
            if not_cont(b2) {
                out.push(REPL);
                sp += 1;
                continue;
            }
            out.push(((b1 as u16 & 0x1f) << 6) | (b2 as u16 & 0x3f));
            sp += 2;
        } else if (0xe0..=0xef).contains(&b1) {
            // 3 bytes, 16 bits: 1110xxxx 10xxxxxx 10xxxxxx
            let mal3_2 = |b2: u8| (b1 == 0xe0 && (b2 & 0xe0) == 0x80) || not_cont(b2);
            if rem < 3 {
                if rem > 1 && mal3_2(src[sp + 1]) {
                    out.push(REPL);
                    sp += 1;
                    continue;
                }
                out.push(REPL);
                break;
            }
            let (b2, b3) = (src[sp + 1], src[sp + 2]);
            if mal3_2(b2) || not_cont(b3) {
                // malformedN(3)
                out.push(REPL);
                sp += if mal3_2(b2) { 1 } else { 2 };
                continue;
            }
            let c = (((b1 as u32 & 0x0f) << 12) | ((b2 as u32 & 0x3f) << 6) | (b3 as u32 & 0x3f)) as u16;
            out.push(if (0xd800..=0xdfff).contains(&c) { REPL } else { c });
            sp += 3;
        } else if (0xf0..=0xf7).contains(&b1) {
            // 4 bytes, 21 bits: 11110xxx 10xxxxxx 10xxxxxx 10xxxxxx
            let mal4_2 = |b2: u8| {
                (b1 == 0xf0 && !(0x90..=0xbf).contains(&b2))
                    || (b1 == 0xf4 && (b2 & 0xf0) != 0x80)
                    || not_cont(b2)
            };
            if rem < 4 {
                if b1 > 0xf4 || (rem > 1 && mal4_2(src[sp + 1])) {
                    out.push(REPL);
                    sp += 1;
                    continue;
                }
                if rem > 2 && not_cont(src[sp + 2]) {
                    out.push(REPL);
                    sp += 2;
                    continue;
                }
                out.push(REPL);
                break;
            }
            let (b2, b3, b4) = (src[sp + 1], src[sp + 2], src[sp + 3]);
            let uc = ((b1 as u32 & 0x07) << 18)
                | ((b2 as u32 & 0x3f) << 12)
                | ((b3 as u32 & 0x3f) << 6)
                | (b4 as u32 & 0x3f);
            if not_cont(b2) || not_cont(b3) || not_cont(b4) || !(0x10000..=0x10ffff).contains(&uc) {
                // malformedN(4)
                out.push(REPL);
                sp += if b1 > 0xf4 || mal4_2(b2) {
                    1
                } else if not_cont(b3) {
                    2
                } else {
                    3
                };
                continue;
            }
            let v = uc - 0x10000;
            out.push(0xd800 | (v >> 10) as u16);
            out.push(0xdc00 | (v & 0x3ff) as u16);
            sp += 4;
        } else {
            out.push(REPL);
            sp += 1;
        }
    }
    out
}

/// A Java `StringBuffer` of UTF-16 code units turned into a `String`.
fn utf16_to_string(s: &[u16]) -> String {
    String::from_utf16_lossy(s)
}

impl Tokenizer {
    ////////////////////////////////////////////////////////////////
    // Read File
    ////////////////////////////////////////////////////////////////

    /// `Tokenizer.readFile(File)`: read a source file (UTF-8, malformed input replaced).
    /// A missing file throws `CompilerException("Source file not found")` *without*
    /// recording it with `err` (the original constructs it directly).
    pub fn read_file(f: &Path) -> CResult<Vec<u16>> {
        let loc = Location::from_file(Some(f));
        // FileInputStream: a missing file or a directory is a FileNotFoundException
        let not_found = |reason: &str| {
            CompilerError::Compiler(CompilerException::with_cause(
                "Source file not found",
                Some(loc.clone()),
                Some(format!("java.io.FileNotFoundException: {} ({})", f.to_string_lossy(), reason)),
            ))
        };
        if f.is_dir() {
            return Err(not_found("Is a directory"));
        }
        let mut file = match std::fs::File::open(f) {
            Ok(file) => file,
            Err(e) => {
                let reason = match e.kind() {
                    std::io::ErrorKind::NotFound => "No such file or directory",
                    std::io::ErrorKind::PermissionDenied => "Permission denied",
                    _ => "No such file or directory",
                };
                return Err(not_found(reason));
            }
        };
        Tokenizer::read_stream(&loc, &mut file)
    }

    /// `Tokenizer.readFile(Location, InputStream)`: the stream decoded as UTF-8 (malformed
    /// input replaced, a BOM kept, like `InputStreamReader`).
    pub fn read_stream(loc: &Location, input: &mut dyn Read) -> CResult<Vec<u16>> {
        let mut bytes = Vec::new();
        if let Err(e) = input.read_to_end(&mut bytes) {
            return Err(CompilerError::Compiler(CompilerException::with_cause(
                "Cannot read source file",
                Some(loc.clone()),
                Some(format!("java.io.IOException: {}", e)),
            )));
        }
        Ok(decode_utf8_java(&bytes))
    }

    ////////////////////////////////////////////////////////////////
    // Constructor
    ////////////////////////////////////////////////////////////////

    /// `new Tokenizer(compiler, filename, buf)`; `compiler` may be absent (tests), which
    /// turns doc comments off.
    pub fn new(compiler: Option<&Compiler>, filename: &str, buf: Vec<u16>) -> Tokenizer {
        let doc = compiler.map(|c| c.doc || c.md).unwrap_or(false);
        let mut t = Tokenizer { filename: filename.to_string(), buf, pos: 0, cur: 0, peek: 0, line: 1, col: -1, doc };
        // consume(); consume();  (cannot hit end-of-file: cur starts at 0)
        t.advance();
        t.advance();
        t
    }

    /// The character-advancing part of `consume()` (without the end-of-file check).
    fn advance(&mut self) -> i32 {
        let result = self.cur;
        self.cur = self.peek;
        self.peek = if self.pos < self.buf.len() {
            let c = self.buf[self.pos] as i32;
            self.pos += 1;
            c
        } else {
            -1
        };
        if self.cur == '\n' as i32 {
            self.line += 1;
            self.col = 0;
        } else {
            self.col += 1;
        }
        result
    }

    ////////////////////////////////////////////////////////////////
    // Main
    ////////////////////////////////////////////////////////////////

    /// `tokenize()`: the whole buffer, ending with an `EOF` token.
    pub fn tokenize(&mut self, c: &mut Compiler) -> CResult<Vec<Token>> {
        let mut acc: Vec<Token> = Vec::with_capacity(1024);
        loop {
            if let Some(tok) = self.next(c, &mut acc)? {
                let eof = tok.type_ == token::EOF;
                acc.push(tok);
                if eof {
                    break;
                }
            }
        }
        Ok(acc)
    }

    /// Read one token and return it, or read a series of tokens and append them to the acc
    /// list and return null.
    fn next(&mut self, c: &mut Compiler, acc: &mut Vec<Token>) -> CResult<Option<Token>> {
        loop {
            let (cur, peek) = (self.cur, self.peek);

            // whitespace
            if is_space(cur) {
                self.consume(c)?;
                continue;
            }

            // comments
            if cur == '/' as i32 && peek == '/' as i32 {
                self.line_comment(c)?;
                continue;
            }
            if cur == '/' as i32 && peek == '*' as i32 {
                self.block_comment(c)?;
                continue;
            }
            if cur == '*' as i32 && peek == '*' as i32 {
                if self.doc {
                    return Ok(Some(self.doc_comment(c)?));
                } else {
                    self.line_comment(c)?;
                }
                continue;
            }

            // identifier
            if is_id_start(cur) {
                return Ok(Some(self.id_or_keyword(c)?));
            }

            // number
            if is_digit(cur) {
                return Ok(Some(self.number_literal(c)?));
            }

            // char literal
            if cur == '\'' as i32 {
                return Ok(Some(self.char_literal(c)?));
            }

            // str literal
            if cur == '"' as i32 {
                self.str_literal(c, acc)?;
                return Ok(None);
            }

            // symbol
            if let Some(symbol) = self.symbol(c)? {
                return Ok(Some(symbol));
            }

            // eof of file
            if cur < 0 {
                return Ok(Some(Token::new(self.location(), token::EOF)));
            }

            return Err(self.err(c, &format!("Unexpected token '{}'", jchar(cur))).into());
        }
    }

    ////////////////////////////////////////////////////////////////
    // Productions
    ////////////////////////////////////////////////////////////////

    /// Return identifier token.
    fn id_or_keyword(&mut self, c: &mut Compiler) -> CResult<Token> {
        let loc = self.location();
        let mut s: Vec<u16> = vec![self.cur as u16];
        self.consume(c)?;
        while is_id_char(self.cur) {
            s.push(self.consume(c)? as u16);
        }
        let str = utf16_to_string(&s);

        let keyword = Token::from_keyword(&str);
        if keyword > 0 {
            Ok(Token::new(loc, keyword))
        } else {
            Ok(Token::with_value(loc, token::ID, TokenValue::Str(str)))
        }
    }

    /// Return number literal.
    fn number_literal(&mut self, c: &mut Compiler) -> CResult<Token> {
        let loc = self.location();
        let mut is_float = false;
        let mut is_hex = false;
        let mut is_wide = false; // L/long or D/double

        // check hex
        if self.cur == '0' as i32 && self.peek == 'x' as i32 {
            self.consume(c)?;
            self.consume(c)?;
            if self.cur == '[' as i32 {
                return self.buf_literal(c, loc);
            }
            is_hex = true;
            if !is_digit(self.cur) && !is_hex_char(self.cur) {
                return Err(self.err(c, "Invalid hex literal").into());
            }
        }

        // read number into string buffer
        let mut s = String::new();
        while is_digit(self.cur)
            || self.cur == '.' as i32
            || self.cur == '_' as i32
            || self.cur == 'E' as i32
            || self.cur == 'e' as i32
            || (is_hex && is_hex_char(self.cur))
        {
            if self.cur == '_' as i32 {
                self.consume(c)?;
                continue;
            }
            if self.cur == '.' as i32 {
                if is_hex {
                    return Err(self.err(c, "Invalid hex literal").into());
                }
                is_float = true;
            }
            if !is_hex && (self.cur == 'E' as i32 || self.cur == 'e' as i32) {
                is_float = true;
                s.push(jchar(self.consume(c)?));
                let exp = self.exponential_part(c)?;
                s.push_str(&exp);
                break;
            }
            s.push(jchar(self.consume(c)?));
        }
        let str = s;

        let mut time: i64 = -1;
        if !is_hex {
            let (cur, peek) = (self.cur, self.peek);
            if cur == 'n' as i32 && peek == 's' as i32 {
                self.consume(c)?;
                self.consume(c)?;
                time = 1;
            } else if cur == 'm' as i32 && peek == 's' as i32 {
                self.consume(c)?;
                self.consume(c)?;
                time = 1_000_000;
            } else if cur == 's' as i32 && peek == 'e' as i32 {
                self.consume(c)?;
                self.consume(c)?;
                if self.cur != 'c' as i32 {
                    return Err(self.err(c, "Expected 'sec' in Time literal").into());
                }
                self.consume(c)?;
                time = 1_000_000_000;
            } else if cur == 'm' as i32 && peek == 'i' as i32 {
                self.consume(c)?;
                self.consume(c)?;
                if self.cur != 'n' as i32 {
                    return Err(self.err(c, "Expected 'min' in Time literal").into());
                }
                self.consume(c)?;
                time = 60_000_000_000;
            } else if cur == 'h' as i32 && peek == 'r' as i32 {
                self.consume(c)?;
                self.consume(c)?;
                time = 3_600_000_000_000;
            } else if cur == 'd' as i32 && peek == 'a' as i32 {
                self.consume(c)?;
                self.consume(c)?;
                if self.cur != 'y' as i32 || self.peek != 's' as i32 {
                    return Err(self.err(c, "Expected 'days' in Time literal").into());
                }
                self.consume(c)?;
                self.consume(c)?;
                time = 86_400_000_000_000;
            }
        }
        match self.cur {
            x if x == 'f' as i32 || x == 'F' as i32 => {
                self.consume(c)?;
                is_float = true;
            }
            x if x == 'd' as i32 || x == 'D' as i32 => {
                self.consume(c)?;
                is_float = true;
                is_wide = true;
            }
            x if x == 'l' as i32 || x == 'L' as i32 => {
                self.consume(c)?;
                is_wide = true;
                if is_float {
                    let msg = format!("Type mismatch. Cannot convert from floating point number to long: {}L", str);
                    let loc = self.location();
                    return Err(c.err_loc(&msg, Some(loc)).into());
                }
            }
            _ => {}
        }

        // parse into int or float; a CompilerException is rethrown, any other exception
        // becomes "Invalid number"
        match self.number_value(c, loc, &str, time, is_float, is_hex, is_wide) {
            Ok(tok) => Ok(tok),
            Err(NumErr::Compiler(e)) => Err(e),
            Err(NumErr::Java(_)) => {
                let loc = self.location();
                Err(c.err_loc(&format!("Invalid number: {}", str), Some(loc)).into())
            }
        }
    }

    /// The `try` block of `numberLiteral`.
    #[allow(clippy::too_many_arguments)]
    fn number_value(
        &mut self,
        c: &mut Compiler,
        loc: Location,
        str: &str,
        mut time: i64,
        is_float: bool,
        is_hex: bool,
        is_wide: bool,
    ) -> Result<Token, NumErr> {
        // if time
        if time >= 0 {
            if is_float {
                time = ((time as f64) * java::parse_double(str)?) as i64;
                return Ok(Token::with_value(loc, token::TIME_LITERAL, TokenValue::Long(time)));
            } else {
                time = time.wrapping_mul(java::parse_long(str)?);
                return Ok(Token::with_value(loc, token::TIME_LITERAL, TokenValue::Long(time)));
            }
        }

        // float/double literal
        if is_float {
            if is_wide {
                return Ok(Token::with_value(loc, token::DOUBLE_LITERAL, TokenValue::Double(java::parse_double(str)?)));
            } else {
                return Ok(Token::with_value(loc, token::FLOAT_LITERAL, TokenValue::Float(java::parse_float(str)?)));
            }
        }

        // parse as long and check range
        let x: i64;
        let len = java::string_length(str);
        if is_hex {
            if len > 16 || (!is_wide && len > 8) {
                let l = self.location();
                return Err(NumErr::Compiler(c.err_loc(&format!("Invalid range for int/long: 0x{}", str), Some(l)).into()));
            }
            x = text_util::parse_hex_long(str)?;
            if !is_wide && x > 0xffff_ffff {
                let l = self.location();
                return Err(NumErr::Compiler(c.err_loc(&format!("Invalid range for int: 0x{}", str), Some(l)).into()));
            }
        } else {
            x = java::parse_long(str)?;
            if !is_wide && (x < i32::MIN as i64 || (i32::MAX as i64 + 1) < x) {
                let l = self.location();
                return Err(NumErr::Compiler(c.err_loc(&format!("Invalid range for int: {}", str), Some(l)).into()));
            }
        }

        // int/long literal
        if is_wide {
            Ok(Token::with_value(loc, token::LONG_LITERAL, TokenValue::Long(x)))
        } else {
            Ok(Token::with_value(loc, token::INT_LITERAL, TokenValue::Int(x as i32)))
        }
    }

    /// Parse the Exponential part of a number that is in scientific notation.
    /// Assumes the 'E' or 'e' has already been consumed.
    fn exponential_part(&mut self, c: &mut Compiler) -> CResult<String> {
        let mut sb = String::new();
        while self.cur == '_' as i32 {
            self.consume(c)?;
        }
        if self.cur == '+' as i32 || self.cur == '-' as i32 {
            sb.push(jchar(self.consume(c)?));
        }
        while self.cur == '_' as i32 || is_digit(self.cur) {
            if self.cur == '_' as i32 {
                self.consume(c)?;
                continue;
            }
            sb.push(jchar(self.consume(c)?));
        }
        Ok(sb)
    }

    /// Return char literal.
    fn char_literal(&mut self, c: &mut Compiler) -> CResult<Token> {
        let loc = self.location();
        self.consume(c)?;

        let ch = if self.cur == '\\' as i32 {
            self.escape(c)?
        } else {
            let ch = self.cur;
            self.consume(c)?;
            ch
        };
        if self.cur != '\'' as i32 {
            let msg = format!("Invalid character literal {}", self.cur);
            return Err(self.err(c, &msg).into());
        }
        self.consume(c)?;
        Ok(Token::with_value(loc, token::INT_LITERAL, TokenValue::Int(ch)))
    }

    /// Return string literal.
    fn str_literal(&mut self, c: &mut Compiler, acc: &mut Vec<Token>) -> CResult<()> {
        let mut loc = self.location();
        self.consume(c)?;
        let mut s: Vec<u16> = Vec::new();
        let mut interpolated = false;
        loop {
            if self.cur == '"' as i32 {
                self.consume(c)?;
                break;
            }
            if self.cur == '\n' as i32 {
                return Err(self.err(c, "Unexpected end of string literal").into());
            }
            if self.cur == '$' as i32 {
                // if we have detected an interpolated string, then
                // insert opening paren to treat whole string atomically
                if !interpolated {
                    interpolated = true;
                    acc.push(Token::new(self.location(), token::LPAREN));
                }

                // process interpolated string, it returns null
                // if at end of string literal
                let str = utf16_to_string(&s);
                if !self.str_interpolation(c, loc.clone(), acc, str)? {
                    acc.push(Token::new(self.location(), token::RPAREN));
                    return Ok(());
                }

                s.clear();
                loc = self.location();
            } else if self.cur == '\\' as i32 {
                s.push(self.escape(c)? as u16);
            } else {
                s.push(self.cur as u16);
                self.consume(c)?;
            }
        }

        acc.push(Token::with_value(loc, token::STR_LITERAL, TokenValue::Str(utf16_to_string(&s))));

        // if interpolated then we add rparen to treat whole atomically
        if interpolated {
            acc.push(Token::new(self.location(), token::RPAREN));
        }
        Ok(())
    }

    /// When we hit a $ inside a string it indicates an embedded
    /// expression.  We make this look like a stream of tokens
    /// such that:
    ///   "a ${b} c" -> ("a " + (b) + " c")
    /// Return true if more in the string literal.
    fn str_interpolation(&mut self, c: &mut Compiler, loc: Location, acc: &mut Vec<Token>, s: String) -> CResult<bool> {
        self.consume(c)?; // $
        acc.push(Token::with_value(loc, token::STR_LITERAL, TokenValue::Str(s)));
        acc.push(Token::new(self.location(), token::PLUS));

        // if { we allow an expression b/w {...}
        if self.cur == '{' as i32 {
            acc.push(Token::new(self.location(), token::LPAREN));
            self.consume(c)?;
            loop {
                if self.cur == '"' as i32 {
                    return Err(self.err(c, "Unexpected end of string, missing }").into());
                }
                // next() returns null for a nested string literal: tok.type is an NPE
                let tok = self.next(c, acc)?.ok_or_else(npe)?;
                if tok.type_ == token::RBRACE {
                    break;
                }
                acc.push(tok);
            }
            acc.push(Token::new(self.location(), token::RPAREN));
        }
        // else also allow a single identifier with
        // dotted accessors x, x.y, x.y.z
        else {
            let tok = self.next(c, acc)?.ok_or_else(npe)?;
            if tok.type_ != token::ID {
                return Err(self.err(c, "Expected identifier after $").into());
            }
            acc.push(tok);
            loop {
                if self.cur != '.' as i32 {
                    break;
                }
                // cur is '.', so next() returns the DOT token, never null (Java would add
                // a null without dereferencing it); the npe() here is unreachable
                let dot = self.next(c, acc)?.ok_or_else(npe)?; // dot
                acc.push(dot);
                let tok = self.next(c, acc)?.ok_or_else(npe)?;
                if tok.type_ != token::ID {
                    return Err(self.err(c, "Expected identifier").into());
                }
                acc.push(tok);
            }
        }

        // if at end of string, all done
        if self.cur == '"' as i32 {
            self.consume(c)?;
            return Ok(false);
        }

        // add plus and return true to keep chugging
        acc.push(Token::new(self.location(), token::PLUS));
        Ok(true)
    }

    /// Parse escape sequence.
    fn escape(&mut self, c: &mut Compiler) -> CResult<i32> {
        if self.cur != '\\' as i32 {
            crate::namespace::throw("java.lang.IllegalStateException", "");
        }
        self.consume(c)?;
        let r = match self.cur {
            x if x == '0' as i32 => 0,
            x if x == 'n' as i32 => '\n' as i32,
            x if x == 'r' as i32 => '\r' as i32,
            x if x == 't' as i32 => '\t' as i32,
            x if x == '"' as i32 => '"' as i32,
            x if x == '\'' as i32 => '\'' as i32,
            x if x == '\\' as i32 => '\\' as i32,
            x if x == '$' as i32 => '$' as i32,
            other => {
                let msg = format!("Invalid escape sequence {}", jchar(other));
                return Err(self.err(c, &msg).into());
            }
        };
        self.consume(c)?;
        Ok(r)
    }

    /// Return bytes literal 0x[...] (we've already consumed 0x).
    fn buf_literal(&mut self, c: &mut Compiler, loc: Location) -> CResult<Token> {
        let mut buf = Buf::new();
        if self.consume(c)? != '[' as i32 {
            crate::namespace::throw("java.lang.IllegalStateException", "");
        }
        while self.cur != ']' as i32 {
            if is_space(self.cur) {
                self.consume(c)?;
                continue;
            }
            if self.cur == '/' as i32 && self.peek == '/' as i32 {
                self.line_comment(c)?;
                continue;
            }
            if self.cur == '/' as i32 && self.peek == '*' as i32 {
                self.block_comment(c)?;
                continue;
            }
            if self.cur == '*' as i32 && self.peek == '*' as i32 {
                self.line_comment(c)?;
                continue;
            }

            let hi = self.nibble(c)?;
            let lo = self.nibble(c)?;
            buf.u1((hi << 4) | lo);
        }
        self.consume(c)?;

        Ok(Token::with_value(loc, token::BUF_LITERAL, TokenValue::Buf(buf)))
    }

    fn nibble(&mut self, c: &mut Compiler) -> CResult<i32> {
        if is_digit(self.cur) || is_hex_char(self.cur) {
            let ch = jchar(self.consume(c)?);
            Ok(text_util::hex_char_to_int(ch)?)
        } else {
            Err(self.err(c, "Expected hex digit").into())
        }
    }

    /// Return symbol token or null.
    fn symbol(&mut self, c: &mut Compiler) -> CResult<Option<Token>> {
        let loc = self.location();
        let ch = match char::from_u32(self.cur as u32) {
            Some(ch) if self.cur >= 0 => ch,
            _ => return Ok(None),
        };
        // `consume(); if (cur == x) { consume(); return a; } ...` helpers
        macro_rules! tok {
            ($t:expr) => {
                return Ok(Some(Token::new(loc, $t)))
            };
        }
        macro_rules! if_next {
            ($ch:expr, $t:expr) => {
                if self.cur == $ch as i32 {
                    self.consume(c)?;
                    tok!($t);
                }
            };
        }
        match ch {
            '.' => {
                self.consume(c)?;
                tok!(token::DOT)
            }
            ',' => {
                self.consume(c)?;
                tok!(token::COMMA)
            }
            ';' => {
                self.consume(c)?;
                tok!(token::SEMICOLON)
            }
            ':' => {
                self.consume(c)?;
                if_next!(':', token::DOUBLE_COLON);
                if_next!('=', token::PROP_ASSIGN);
                tok!(token::COLON)
            }
            '+' => {
                self.consume(c)?;
                if_next!('+', token::INCREMENT);
                if_next!('=', token::ASSIGN_PLUS);
                tok!(token::PLUS)
            }
            '-' => {
                self.consume(c)?;
                if_next!('-', token::DECREMENT);
                if_next!('=', token::ASSIGN_MINUS);
                if_next!('>', token::ARROW);
                tok!(token::MINUS)
            }
            '*' => {
                self.consume(c)?;
                if_next!('=', token::ASSIGN_STAR);
                tok!(token::STAR)
            }
            '/' => {
                self.consume(c)?;
                if_next!('=', token::ASSIGN_SLASH);
                tok!(token::SLASH)
            }
            '%' => {
                self.consume(c)?;
                if_next!('=', token::ASSIGN_PERCENT);
                tok!(token::PERCENT)
            }
            '&' => {
                self.consume(c)?;
                if_next!('&', token::DOUBLE_AMP);
                if_next!('=', token::ASSIGN_AMP);
                tok!(token::AMP)
            }
            '|' => {
                self.consume(c)?;
                if_next!('|', token::DOUBLE_PIPE);
                if_next!('=', token::ASSIGN_PIPE);
                tok!(token::PIPE)
            }
            '^' => {
                self.consume(c)?;
                if_next!('=', token::ASSIGN_CARET);
                tok!(token::CARET)
            }
            '?' => {
                self.consume(c)?;
                if_next!('.', token::SAFE_NAV);
                if_next!(':', token::ELVIS);
                tok!(token::QUESTION)
            }
            '!' => {
                self.consume(c)?;
                if_next!('=', token::NOT_EQ);
                tok!(token::BANG)
            }
            '~' => {
                self.consume(c)?;
                tok!(token::TILDE)
            }
            '<' => {
                self.consume(c)?;
                if self.cur == '<' as i32 {
                    self.consume(c)?;
                    if_next!('=', token::ASSIGN_LSHIFT);
                    tok!(token::LSHIFT);
                }
                if_next!('=', token::LT_EQ);
                tok!(token::LT)
            }
            '>' => {
                self.consume(c)?;
                if self.cur == '>' as i32 {
                    self.consume(c)?;
                    if_next!('=', token::ASSIGN_RSHIFT);
                    tok!(token::RSHIFT);
                }
                if_next!('=', token::GT_EQ);
                tok!(token::GT)
            }
            '{' => {
                self.consume(c)?;
                tok!(token::LBRACE)
            }
            '}' => {
                self.consume(c)?;
                tok!(token::RBRACE)
            }
            '[' => {
                self.consume(c)?;
                tok!(token::LBRACKET)
            }
            ']' => {
                self.consume(c)?;
                tok!(token::RBRACKET)
            }
            '(' => {
                self.consume(c)?;
                tok!(token::LPAREN)
            }
            ')' => {
                self.consume(c)?;
                tok!(token::RPAREN)
            }
            '=' => {
                self.consume(c)?;
                if_next!('=', token::EQ);
                tok!(token::ASSIGN)
            }
            '@' => {
                self.consume(c)?;
                tok!(token::AT)
            }
            _ => Ok(None),
        }
    }

    /// Skip // line comment
    fn line_comment(&mut self, c: &mut Compiler) -> CResult<()> {
        self.consume(c)?; // first slash
        self.consume(c)?; // second slash
        while self.cur != '\n' as i32 && self.cur > 0 {
            self.consume(c)?;
        }
        self.consume(c)?; // newline
        Ok(())
    }

    /// Skip slash/start block comment
    fn block_comment(&mut self, c: &mut Compiler) -> CResult<()> {
        let mut depth = 1;
        self.consume(c)?; // slash
        self.consume(c)?; // star
        while self.cur > 0 {
            if self.cur == '*' as i32 && self.peek == '/' as i32 {
                depth -= 1;
                if depth <= 0 {
                    break;
                }
            }
            if self.cur == '/' as i32 && self.peek == '*' as i32 {
                depth += 1;
            }
            self.consume(c)?;
        }
        self.consume(c)?; // star
        self.consume(c)?; // slash
        Ok(())
    }

    /// Return a ** sedona doc comment.
    fn doc_comment(&mut self, c: &mut Compiler) -> CResult<Token> {
        let loc = self.location();
        while self.cur == '*' as i32 {
            self.consume(c)?;
        }
        if self.cur == ' ' as i32 {
            self.consume(c)?;
        }

        // parse comment
        let mut s: Vec<u16> = Vec::new();
        while self.cur > 0 {
            // add to buffer and advance
            let ch = self.cur;
            s.push(ch as u16);
            self.consume(c)?;

            // if not at newline, then loop
            if ch != '\n' as i32 {
                continue;
            }

            // we at a newline, check for leading whitespace(0+)/star(2+)/whitespace(1)
            while self.cur == ' ' as i32 || self.cur == '\t' as i32 {
                self.consume(c)?;
            }
            if self.cur != '*' as i32 || self.peek != '*' as i32 {
                break;
            }
            while self.cur == '*' as i32 {
                self.consume(c)?;
            }
            if self.cur == ' ' as i32 || self.cur == '\t' as i32 {
                self.consume(c)?;
            }
        }

        let doc = java::trim(&utf16_to_string(&s)).to_string();
        Ok(Token::with_value(loc, token::DOC_COMMENT, TokenValue::Str(doc)))
    }

    ////////////////////////////////////////////////////////////////
    // Utils
    ////////////////////////////////////////////////////////////////

    /// `err(msg)`: record an error at the current location.
    pub fn err(&self, c: &mut Compiler, msg: &str) -> CompilerException {
        c.err_loc(msg, Some(self.location()))
    }

    /// Current location.
    pub fn location(&self) -> Location {
        Location::new(Some(&self.filename), self.line, self.col)
    }

    ////////////////////////////////////////////////////////////////
    // Read
    ////////////////////////////////////////////////////////////////

    /// Consume next character and return it.
    fn consume(&mut self, c: &mut Compiler) -> CResult<i32> {
        if self.cur < 0 {
            return Err(self.err(c, "Unexpected end of file").into());
        }
        Ok(self.advance())
    }
}

/// The NullPointerException `tok.type` throws in `strInterpolation` when `next()` returned
/// null (a nested string literal).  `tok` is local slot 4 at all three sites (sedonac.jar
/// has no LocalVariableTable), so JDK 14+ helpful NPE text names it `<local4>`.
fn npe() -> CompilerError {
    CompilerError::Java(Exception::new(
        "java.lang.NullPointerException",
        "Cannot read field \"type\" because \"<local4>\" is null",
    ))
}

/// The exceptions inside `numberLiteral`'s `try`: a `CompilerException` is rethrown,
/// anything else becomes "Invalid number".
enum NumErr {
    Compiler(CompilerError),
    Java(#[allow(dead_code)] Exception),
}

impl From<Exception> for NumErr {
    fn from(e: Exception) -> Self {
        NumErr::Java(e)
    }
}

////////////////////////////////////////////////////////////////
// Table
////////////////////////////////////////////////////////////////

const ID_START: u8 = 0x01;
const ID_CHAR: u8 = 0x02;
const SPACE: u8 = 0x04;
const DIGIT: u8 = 0x08;
const HEX: u8 = 0x10;

const CHAR_MAP: [u8; 128] = {
    let mut m = [0u8; 128];
    let mut i = b'A';
    while i <= b'Z' {
        m[i as usize] = ID_START | ID_CHAR;
        i += 1;
    }
    i = b'a';
    while i <= b'z' {
        m[i as usize] = ID_START | ID_CHAR;
        i += 1;
    }
    i = b'0';
    while i <= b'9' {
        m[i as usize] = ID_CHAR | DIGIT;
        i += 1;
    }
    i = b'a';
    while i <= b'f' {
        m[i as usize] |= HEX;
        i += 1;
    }
    i = b'A';
    while i <= b'F' {
        m[i as usize] |= HEX;
        i += 1;
    }
    m[b'_' as usize] = ID_START | ID_CHAR;
    m[b' ' as usize] = SPACE;
    m[b'\t' as usize] = SPACE;
    m[b'\n' as usize] = SPACE;
    m[b'\r' as usize] = SPACE;
    m
};

fn has(c: i32, flag: u8) -> bool {
    c > 0 && c < 128 && (CHAR_MAP[c as usize] & flag) != 0
}

fn is_id_start(c: i32) -> bool {
    has(c, ID_START)
}
fn is_id_char(c: i32) -> bool {
    has(c, ID_CHAR)
}
fn is_digit(c: i32) -> bool {
    has(c, DIGIT)
}
fn is_hex_char(c: i32) -> bool {
    has(c, HEX)
}
fn is_space(c: i32) -> bool {
    has(c, SPACE)
}

#[cfg(test)]
mod tests {
    use super::Tokenizer;
    use crate::compiler::Compiler;
    use crate::compiler_exception::CompilerError;

    fn java_error(src: &str) -> String {
        let mut c = Compiler::new();
        let mut t = Tokenizer::new(Some(&c), "test", src.encode_utf16().collect());
        match t.tokenize(&mut c) {
            Err(CompilerError::Java(e)) => e.to_java_string(),
            Err(e) => panic!("not a Java exception: {}", e),
            Ok(_) => panic!("tokenized"),
        }
    }

    /// `tok.type` on the null that next() returns for a nested string literal: JDK 21's
    /// helpful NPE message (as printed by the original).
    #[test]
    fn str_interpolation_null_token_npe_message() {
        let msg = "java.lang.NullPointerException: Cannot read field \"type\" because \"<local4>\" is null";
        assert_eq!(java_error("x = {\"b$\"} y = \"\""), msg);
        assert_eq!(java_error("\"${ x \"y\" }\""), msg);
    }
}
