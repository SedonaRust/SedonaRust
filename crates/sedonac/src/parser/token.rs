//
// Copyright (c) 2006 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   16 Aug 06  Brian Frank  Creation
//

//! Port of `sedonac.parser.Token`: tokens for sedona parser.
//!
//! Token types stay `i32` constants (the parser compares `curt == Token.X` everywhere and
//! the keyword table is built from the constants >= 100); the value is a [`TokenValue`].

use crate::ast::expr;
use crate::location::Location;
use crate::namespace::{throw, Namespace, TypeRef};
use sedona::util::{java, text_util, Exception};
use sedona::Buf;
use std::fmt;

////////////////////////////////////////////////////////////////
// Token Types
////////////////////////////////////////////////////////////////

pub const EOF: i32 = 0;
pub const ID: i32 = 1;
pub const DOC_COMMENT: i32 = 2;
pub const INT_LITERAL: i32 = 3;
pub const LONG_LITERAL: i32 = 4;
pub const FLOAT_LITERAL: i32 = 5;
pub const DOUBLE_LITERAL: i32 = 6;
pub const STR_LITERAL: i32 = 7;
pub const TIME_LITERAL: i32 = 8;
pub const BUF_LITERAL: i32 = 9;
pub const DOT: i32 = 10; //  .
pub const COMMA: i32 = 11; //  ,
pub const SEMICOLON: i32 = 12; //  ;
pub const COLON: i32 = 13; //  :
pub const PLUS: i32 = 14; //  +
pub const MINUS: i32 = 15; //  -
pub const STAR: i32 = 16; //  *
pub const SLASH: i32 = 17; //  /
pub const PERCENT: i32 = 18; //  %
pub const AMP: i32 = 19; //  &
pub const PIPE: i32 = 20; //  |
pub const DOUBLE_AMP: i32 = 21; //  &&
pub const DOUBLE_PIPE: i32 = 22; //  ||
pub const DOUBLE_COLON: i32 = 23; //  ::
pub const CARET: i32 = 24; //  ^
pub const QUESTION: i32 = 25; //  ?
pub const BANG: i32 = 26; //  !
pub const TILDE: i32 = 27; //  ~
pub const AT: i32 = 28; //  @
pub const LSHIFT: i32 = 29; //  <<
pub const RSHIFT: i32 = 30; //  >>
pub const EQ: i32 = 31; //  ==
pub const NOT_EQ: i32 = 32; //  !=
pub const GT: i32 = 33; //  >
pub const GT_EQ: i32 = 34; //  >=
pub const LT: i32 = 35; //  <
pub const LT_EQ: i32 = 36; //  <=
pub const INCREMENT: i32 = 37; //  ++
pub const DECREMENT: i32 = 38; //  --
pub const ARROW: i32 = 39; //  ->
pub const LBRACE: i32 = 40; //  {
pub const RBRACE: i32 = 41; //  }
pub const LBRACKET: i32 = 42; //  [
pub const RBRACKET: i32 = 43; //  ]
pub const LPAREN: i32 = 44; //  (
pub const RPAREN: i32 = 45; //  )
pub const ASSIGN: i32 = 46; //  =
pub const ASSIGN_PLUS: i32 = 47; //  +=
pub const ASSIGN_MINUS: i32 = 48; //  -=
pub const ASSIGN_STAR: i32 = 49; //  *=
pub const ASSIGN_SLASH: i32 = 50; //  /=
pub const ASSIGN_PERCENT: i32 = 51; //  %=
pub const ASSIGN_AMP: i32 = 52; //  &=
pub const ASSIGN_PIPE: i32 = 53; //  |=
pub const ASSIGN_CARET: i32 = 54; //  ^=
pub const ASSIGN_LSHIFT: i32 = 55; //  <<=
pub const ASSIGN_RSHIFT: i32 = 56; //  >>=
pub const SAFE_NAV: i32 = 57; //  ?.
pub const ELVIS: i32 = 58; //  ?:
pub const PROP_ASSIGN: i32 = 59; //  :=

pub const ABSTRACT: i32 = 100;
pub const ACTION: i32 = 101;
pub const ASSERT: i32 = 102;
pub const BOOL: i32 = 103;
pub const BREAK: i32 = 104;
pub const BYTE: i32 = 105;
pub const CASE: i32 = 106;
pub const CLASS: i32 = 107;
pub const CONST: i32 = 108;
pub const CONTINUE: i32 = 109;
pub const DEFAULT: i32 = 110;
pub const DEFINE: i32 = 111;
pub const DELETE: i32 = 112;
pub const DOUBLE: i32 = 113;
pub const DO: i32 = 114;
pub const ELSE: i32 = 115;
pub const ENUM: i32 = 116;
pub const EXTENDS: i32 = 117;
pub const FALSE: i32 = 118;
pub const FINAL: i32 = 119;
pub const FLOAT: i32 = 120;
pub const FOR: i32 = 121;
pub const FOREACH: i32 = 122;
pub const FUNCTION: i32 = 123;
pub const GOTO: i32 = 124;
pub const IF: i32 = 125;
pub const INLINE: i32 = 126;
pub const INT: i32 = 127;
pub const INTERNAL: i32 = 128;
pub const LONG: i32 = 129;
pub const NATIVE: i32 = 130;
pub const NEW: i32 = 131;
pub const NULL: i32 = 132;
pub const OVERRIDE: i32 = 133;
pub const PRIVATE: i32 = 134;
pub const PROPERTY: i32 = 135;
pub const PROTECTED: i32 = 136;
pub const PUBLIC: i32 = 137;
pub const RETURN: i32 = 138;
pub const SHORT: i32 = 139;
pub const STATIC: i32 = 140;
pub const SUPER: i32 = 141;
pub const SWITCH: i32 = 142;
pub const THIS: i32 = 143;
pub const TRUE: i32 = 144;
pub const VIRTUAL: i32 = 145;
pub const VOID: i32 = 146;
pub const WHILE: i32 = 147;

/// The keywords: every token type constant >= 100, named by its lower-cased constant name
/// (the original builds this table by reflection over its fields).
const KEYWORDS: [(i32, &str); 48] = [
    (ABSTRACT, "abstract"),
    (ACTION, "action"),
    (ASSERT, "assert"),
    (BOOL, "bool"),
    (BREAK, "break"),
    (BYTE, "byte"),
    (CASE, "case"),
    (CLASS, "class"),
    (CONST, "const"),
    (CONTINUE, "continue"),
    (DEFAULT, "default"),
    (DEFINE, "define"),
    (DELETE, "delete"),
    (DOUBLE, "double"),
    (DO, "do"),
    (ELSE, "else"),
    (ENUM, "enum"),
    (EXTENDS, "extends"),
    (FALSE, "false"),
    (FINAL, "final"),
    (FLOAT, "float"),
    (FOR, "for"),
    (FOREACH, "foreach"),
    (FUNCTION, "function"),
    (GOTO, "goto"),
    (IF, "if"),
    (INLINE, "inline"),
    (INT, "int"),
    (INTERNAL, "internal"),
    (LONG, "long"),
    (NATIVE, "native"),
    (NEW, "new"),
    (NULL, "null"),
    (OVERRIDE, "override"),
    (PRIVATE, "private"),
    (PROPERTY, "property"),
    (PROTECTED, "protected"),
    (PUBLIC, "public"),
    (RETURN, "return"),
    (SHORT, "short"),
    (STATIC, "static"),
    (SUPER, "super"),
    (SWITCH, "switch"),
    (THIS, "this"),
    (TRUE, "true"),
    (VIRTUAL, "virtual"),
    (VOID, "void"),
    (WHILE, "while"),
];

/// `Token.value`: `Integer`, `Long`, `Float`, `Double`, `String`, `Buf` or null.
#[derive(Debug, Clone)]
pub enum TokenValue {
    None,
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    Str(String),
    Buf(Buf),
}

impl fmt::Display for TokenValue {
    /// `value.toString()`
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TokenValue::None => f.write_str("null"),
            TokenValue::Int(v) => write!(f, "{}", v),
            TokenValue::Long(v) => write!(f, "{}", v),
            TokenValue::Float(v) => f.write_str(&java::float_to_string(*v)),
            TokenValue::Double(v) => f.write_str(&java::double_to_string(*v)),
            TokenValue::Str(v) => f.write_str(v),
            TokenValue::Buf(v) => write!(f, "{}", v),
        }
    }
}

/// `sedonac.parser.Token`
#[derive(Debug, Clone)]
pub struct Token {
    /// location of token
    pub loc: Location,
    /// type code
    pub type_: i32,
    /// Integer, Float, String, Long, Buf
    pub value: TokenValue,
}

impl Token {
    /// `new Token(loc, type)`
    pub fn new(loc: Location, type_: i32) -> Token {
        Token { loc, type_, value: TokenValue::None }
    }

    /// `new Token(loc, type, value)`
    pub fn with_value(loc: Location, type_: i32, value: TokenValue) -> Token {
        Token { loc, type_, value }
    }

    /// `Token.toKeyword(type)`
    pub fn to_keyword(type_: i32) -> Option<&'static str> {
        KEYWORDS.iter().find(|(t, _)| *t == type_).map(|(_, k)| *k)
    }

    /// `Token.fromKeyword(keyword)`: the type, or -1.
    pub fn from_keyword(keyword: &str) -> i32 {
        KEYWORDS.iter().find(|(_, k)| *k == keyword).map(|(t, _)| *t).unwrap_or(-1)
    }

    pub fn is_id(&self) -> bool {
        self.type_ == ID
    }

    pub fn is_keyword(&self) -> bool {
        Token::to_keyword(self.type_).is_some()
    }

    pub fn is_literal(&self) -> bool {
        matches!(
            self.type_,
            INT_LITERAL | LONG_LITERAL | FLOAT_LITERAL | DOUBLE_LITERAL | STR_LITERAL | TIME_LITERAL | BUF_LITERAL | FALSE | TRUE | NULL
        )
    }

    /// `toUnaryExprId(postfix)`; any other token is an `IllegalStateException`.
    pub fn to_unary_expr_id(&self, postfix: bool) -> i32 {
        match self.type_ {
            MINUS => expr::NEGATE,
            BANG => expr::COND_NOT,
            TILDE => expr::BIT_NOT,
            INCREMENT => {
                if postfix {
                    expr::POST_INCR
                } else {
                    expr::PRE_INCR
                }
            }
            DECREMENT => {
                if postfix {
                    expr::POST_DECR
                } else {
                    expr::PRE_DECR
                }
            }
            _ => throw("java.lang.IllegalStateException", self),
        }
    }

    /// `toBinaryExprId()`; any other token is an `IllegalStateException`.
    pub fn to_binary_expr_id(&self) -> i32 {
        match self.type_ {
            PIPE => expr::BIT_OR,
            CARET => expr::BIT_XOR,
            AMP => expr::BIT_AND,
            EQ => expr::EQ,
            NOT_EQ => expr::NOT_EQ,
            GT => expr::GT,
            GT_EQ => expr::GT_EQ,
            LT => expr::LT,
            LT_EQ => expr::LT_EQ,
            LSHIFT => expr::LSHIFT,
            RSHIFT => expr::RSHIFT,
            STAR => expr::MUL,
            SLASH => expr::DIV,
            PERCENT => expr::MOD,
            PLUS => expr::ADD,
            MINUS => expr::SUB,
            ASSIGN => expr::ASSIGN,
            ASSIGN_PLUS => expr::ASSIGN_ADD,
            ASSIGN_MINUS => expr::ASSIGN_SUB,
            ASSIGN_STAR => expr::ASSIGN_MUL,
            ASSIGN_SLASH => expr::ASSIGN_DIV,
            ASSIGN_PERCENT => expr::ASSIGN_MOD,
            ASSIGN_AMP => expr::ASSIGN_BIT_AND,
            ASSIGN_PIPE => expr::ASSIGN_BIT_OR,
            ASSIGN_CARET => expr::ASSIGN_BIT_XOR,
            ASSIGN_LSHIFT => expr::ASSIGN_LSHIFT,
            ASSIGN_RSHIFT => expr::ASSIGN_RSHIFT,
            ELVIS => expr::ELVIS,
            PROP_ASSIGN => expr::PROP_ASSIGN,
            _ => throw("java.lang.IllegalStateException", self),
        }
    }

    pub fn is_shift(&self) -> bool {
        self.type_ == LSHIFT || self.type_ == RSHIFT
    }

    pub fn is_assign(&self) -> bool {
        matches!(
            self.type_,
            ASSIGN
                | ASSIGN_PLUS
                | ASSIGN_MINUS
                | ASSIGN_STAR
                | ASSIGN_SLASH
                | ASSIGN_PERCENT
                | ASSIGN_AMP
                | ASSIGN_PIPE
                | ASSIGN_CARET
                | ASSIGN_LSHIFT
                | ASSIGN_RSHIFT
                | PROP_ASSIGN
        )
    }

    /// `assignToBinary()`: the operator of a compound assignment.
    pub fn assign_to_binary(&self) -> i32 {
        match self.type_ {
            ASSIGN_PLUS => PLUS,
            ASSIGN_MINUS => MINUS,
            ASSIGN_STAR => STAR,
            ASSIGN_SLASH => SLASH,
            ASSIGN_PERCENT => PERCENT,
            ASSIGN_AMP => AMP,
            ASSIGN_PIPE => PIPE,
            ASSIGN_CARET => CARET,
            ASSIGN_LSHIFT => LSHIFT,
            ASSIGN_RSHIFT => RSHIFT,
            _ => throw("java.lang.IllegalStateException", self),
        }
    }

    /// `typeKeyword(ns)`: the primitive type for a type keyword, else null.
    pub fn type_keyword(&self, ns: &Namespace) -> Option<TypeRef> {
        match self.type_ {
            BOOL => Some(ns.bool_type),
            BYTE => Some(ns.byte_type),
            SHORT => Some(ns.short_type),
            INT => Some(ns.int_type),
            LONG => Some(ns.long_type),
            FLOAT => Some(ns.float_type),
            DOUBLE => Some(ns.double_type),
            VOID => Some(ns.void_type),
            _ => None,
        }
    }

    fn class_cast(&self, to: &str) -> ! {
        throw("java.lang.ClassCastException", format!("{:?} cannot be cast to {}", self.value, to))
    }

    pub fn value_to_int(&self) -> i32 {
        match self.value {
            TokenValue::Int(v) => v,
            _ => self.class_cast("java.lang.Integer"),
        }
    }

    pub fn value_to_long(&self) -> i64 {
        match self.value {
            TokenValue::Long(v) => v,
            _ => self.class_cast("java.lang.Long"),
        }
    }

    pub fn value_to_float(&self) -> f32 {
        match self.value {
            TokenValue::Float(v) => v,
            _ => self.class_cast("java.lang.Float"),
        }
    }

    pub fn value_to_double(&self) -> f64 {
        match self.value {
            TokenValue::Double(v) => v,
            _ => self.class_cast("java.lang.Double"),
        }
    }

    /// `toString()`.  A string literal holding a control character other than `\0 \n \r \t`
    /// makes `TextUtil.toLiteral` throw; that is the `Err`.
    pub fn to_string_checked(&self) -> Result<String, Exception> {
        Ok(match self.type_ {
            ID => self.value.to_string(),
            DOC_COMMENT => "DocComment".to_string(),
            INT_LITERAL => self.value.to_string(),
            LONG_LITERAL => format!("{}L", self.value),
            FLOAT_LITERAL => format!("{}F", self.value),
            DOUBLE_LITERAL => format!("{}D", self.value),
            TIME_LITERAL => format!("{}ns", self.value),
            STR_LITERAL => match &self.value {
                TokenValue::Str(s) => format!("\"{}\"", text_util::to_literal(s)?),
                _ => self.class_cast("java.lang.String"),
            },
            BUF_LITERAL => self.value.to_string(),
            _ => Token::type_to_string(self.type_).unwrap_or("null").to_string(),
        })
    }

    /// `Token.toString(int type)`; `None` where the original returns null.
    pub fn type_to_string(type_: i32) -> Option<&'static str> {
        Some(match type_ {
            EOF => "EOF",
            ID => "Identifier",
            DOC_COMMENT => "DocComment",
            INT_LITERAL => "IntLiteral",
            LONG_LITERAL => "LongLiteral",
            FLOAT_LITERAL => "FloatLiteral",
            DOUBLE_LITERAL => "DoubleLiteral",
            STR_LITERAL => "StrLiteral",
            DOT => ".",
            COMMA => ",",
            SEMICOLON => ";",
            COLON => ":",
            PLUS => "+",
            MINUS => "-",
            STAR => "*",
            SLASH => "/",
            PERCENT => "%",
            AMP => "&",
            PIPE => "|",
            DOUBLE_AMP => "&&",
            DOUBLE_PIPE => "||",
            DOUBLE_COLON => "::",
            CARET => "^",
            QUESTION => "?",
            BANG => "!",
            TILDE => "~",
            AT => "@",
            LSHIFT => "<<",
            RSHIFT => ">>",
            EQ => "==",
            NOT_EQ => "!=",
            GT => ">",
            GT_EQ => ">=",
            LT => "<",
            LT_EQ => "<=",
            INCREMENT => "++",
            DECREMENT => "--",
            ARROW => "->",
            LBRACE => "{",
            RBRACE => "}",
            LBRACKET => "[",
            RBRACKET => "]",
            LPAREN => "(",
            RPAREN => ")",
            ASSIGN => "=",
            ASSIGN_PLUS => "+=",
            ASSIGN_MINUS => "-=",
            ASSIGN_STAR => "*=",
            ASSIGN_SLASH => "/=",
            ASSIGN_PERCENT => "%=",
            ASSIGN_AMP => "&=",
            ASSIGN_PIPE => "|=",
            ASSIGN_CARET => "^=",
            ASSIGN_LSHIFT => "<<=",
            ASSIGN_RSHIFT => ">>=",
            SAFE_NAV => "?.",
            ELVIS => "?:",
            PROP_ASSIGN => ":=",
            _ => return Token::to_keyword(type_),
        })
    }
}

impl fmt::Display for Token {
    /// `toString()` (panics like the original throws, see [`Token::to_string_checked`]).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.to_string_checked() {
            Ok(s) => f.write_str(&s),
            Err(e) => throw(e.class, e.msg.unwrap_or_default()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keywords() {
        assert_eq!(Token::from_keyword("foreach"), FOREACH);
        assert_eq!(Token::from_keyword("Foreach"), -1);
        assert_eq!(Token::to_keyword(WHILE), Some("while"));
        assert_eq!(Token::to_keyword(LBRACE), None);
        for (t, k) in KEYWORDS.iter() {
            assert!(*t >= 100 && *t <= 147);
            assert_eq!(Token::from_keyword(k), *t);
        }
    }

    #[test]
    fn to_string() {
        let loc = Location::default();
        assert_eq!(Token::new(loc.clone(), ASSIGN_LSHIFT).to_string(), "<<=");
        assert_eq!(Token::new(loc.clone(), CLASS).to_string(), "class");
        assert_eq!(Token::with_value(loc.clone(), ID, TokenValue::Str("foo".into())).to_string(), "foo");
        assert_eq!(Token::with_value(loc.clone(), LONG_LITERAL, TokenValue::Long(-3)).to_string(), "-3L");
        assert_eq!(Token::with_value(loc.clone(), FLOAT_LITERAL, TokenValue::Float(1.0)).to_string(), "1.0F");
        assert_eq!(Token::with_value(loc.clone(), TIME_LITERAL, TokenValue::Long(5)).to_string(), "5ns");
        assert_eq!(Token::with_value(loc.clone(), STR_LITERAL, TokenValue::Str("a\"b$".into())).to_string(), "\"a\\\"b\\$\"");
        assert_eq!(Token::new(loc, 99).to_string_checked().unwrap(), "null");
    }
}
