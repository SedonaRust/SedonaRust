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

//! Port of `sedonac.parser.Parser`.
//!
//! `IrReader` extends `Parser` in Java; in Rust `crate::ir::ir_reader::IrReader` wraps a
//! `Parser` and uses its `pub(crate)` methods, so the token-level helpers below keep the
//! visibility of their `protected` Java counterparts.
//!
//! The Java fields `cur` / `peek` are tokens; here they are indices into `tokens` (the
//! array never changes after `readTokens`), and `cur_token()` / `peek_token()` return them.
//! Where the original reads the `loc` field after consuming tokens (e.g. the location of a
//! `Block` made for an empty loop body, or of a postfix `++`), the port reads it at the
//! same point.

use super::token::{self, Token, TokenValue};
use super::tokenizer::Tokenizer;
use crate::ast::{expr, Block, BlockId, Case, ExprId, FacetDef, LiteralValue, ParamDef, SlotDefId, Stmt, StmtId, StmtKind, TypeDefId};
use crate::compiler::Compiler;
use crate::compiler_exception::{CResult, CompilerError, CompilerException};
use crate::location::Location;
use crate::namespace::{slot, type_ref, ArrayLen, SlotRef, TypeRef};
use sedona::util::Exception;
use std::path::Path;

/// `Parser.ParseTypeException`: thrown inside type parsing, turned into an error (or a
/// "not a type" answer) by `type()` / `tryType()`.
#[derive(Debug, Clone)]
pub(crate) struct ParseTypeException {
    pub msg: String,
    pub loc: Location,
}

/// What `doTryType` / `arrayType` can throw: a `ParseTypeException` or anything else.
enum TypeErr {
    Parse(ParseTypeException),
    Other(CompilerError),
}

impl From<CompilerError> for TypeErr {
    fn from(e: CompilerError) -> Self {
        TypeErr::Other(e)
    }
}

impl From<CompilerException> for TypeErr {
    fn from(e: CompilerException) -> Self {
        TypeErr::Other(CompilerError::Compiler(e))
    }
}

/// `new NullPointerException()` as a thrown Java exception.
fn npe() -> CompilerError {
    CompilerError::Java(Exception::bare("java.lang.NullPointerException"))
}

/// `"..." + token` in a message: `Token.toString()` can throw (a string literal holding a
/// control character); that exception escapes the parser like in Java.
fn tok_str(t: &Token) -> CResult<String> {
    t.to_string_checked().map_err(CompilerError::Java)
}

/// Parser for Sedona source (and, via `IrReader`, IR text).
pub struct Parser<'a> {
    pub c: &'a mut Compiler,
    /// `Parser.filename` (protected in Java and read by nothing there either)
    #[allow(dead_code)]
    pub(crate) filename: Option<String>,
    pub(crate) tokenizer: Tokenizer,
    pub(crate) loc: Location,
    pub(crate) tokens: Vec<Token>,
    pub(crate) pos: usize,
    pub(crate) num_tokens: usize,
    /// index of `cur` in `tokens`
    pub(crate) cur: usize,
    /// index of `peek` in `tokens`
    pub(crate) peek: usize,
    pub(crate) curt: i32,
    pub(crate) peekt: i32,
    pub(crate) cur_is_newline: bool,
    pub(crate) in_void: bool,
}

impl<'a> Parser<'a> {
    /// `new Parser(compiler, File)`: reads the file (see `Tokenizer::read_file`).
    pub fn from_file(c: &'a mut Compiler, file: &Path) -> CResult<Parser<'a>> {
        let filename = Location::file_to_string(Some(file));
        let buf = Tokenizer::read_file(file)?;
        let tokenizer = Tokenizer::new(Some(c), filename.as_deref().unwrap_or("null"), buf);
        Ok(Parser::with_tokenizer(c, filename, tokenizer))
    }

    /// `new Parser(compiler, loc, InputStream)`
    pub fn from_stream(c: &'a mut Compiler, loc: &Location, input: &mut dyn std::io::Read) -> CResult<Parser<'a>> {
        let buf = Tokenizer::read_stream(loc, input)?;
        let tokenizer = Tokenizer::new(Some(c), loc.file.as_deref().unwrap_or("null"), buf);
        Ok(Parser::with_tokenizer(c, loc.file.clone(), tokenizer))
    }

    /// `new Parser(compiler, String source)`: the test constructor (filename "test").
    pub fn from_source(c: &'a mut Compiler, source: &str) -> Parser<'a> {
        let tokenizer = Tokenizer::new(Some(c), "test", source.encode_utf16().collect());
        Parser::with_tokenizer(c, Some("test".to_string()), tokenizer)
    }

    fn with_tokenizer(c: &'a mut Compiler, filename: Option<String>, tokenizer: Tokenizer) -> Parser<'a> {
        Parser {
            c,
            filename,
            tokenizer,
            loc: Location::default(),
            tokens: Vec::new(),
            pos: 0,
            num_tokens: 0,
            cur: 0,
            peek: 0,
            curt: -1,
            peekt: -1,
            cur_is_newline: false,
            in_void: false,
        }
    }

    //////////////////////////////////////////////////////////////////////////
    // Unit
    //////////////////////////////////////////////////////////////////////////

    /// `parse()`: all the type definitions in the source.
    pub fn parse(&mut self) -> CResult<Vec<TypeDefId>> {
        self.read_tokens()?;
        let mut acc = Vec::new();
        while self.curt != token::EOF {
            acc.push(self.type_def()?);
        }
        Ok(acc)
    }

    //////////////////////////////////////////////////////////////////////////
    // TypeDef
    //////////////////////////////////////////////////////////////////////////

    /// `typeDef()`
    pub fn type_def(&mut self) -> CResult<TypeDefId> {
        let loc = self.loc.clone();

        // comment
        let mut doc = None;
        while self.curt == token::DOC_COMMENT {
            doc = Some(self.consume_expected(token::DOC_COMMENT)?.value.to_string());
        }

        // header
        let facets = self.facets()?;
        let flags = self.type_flags()?;
        self.consume_expected(token::CLASS)?;
        let name = self.consume_id()?;
        // new TypeDef(loc, compiler.ast, ...): kit.name is an NPE without a kit
        let kit = self.c.ast.ok_or_else(npe)?;
        let def = self.c.ns.new_type_def(loc, kit, flags, name, facets);
        self.c.ns.ast.type_def_mut(def).doc = doc;
        if self.curt == token::EXTENDS {
            self.consume();
            let base = self.try_type_base()?;
            self.c.ns.ast.type_def_mut(def).base = base;
            if base.is_none() {
                let loc = self.loc.clone();
                self.c.err_loc("'extends' missing base class identifier", Some(loc));
            }
        } else if self.c.ns.ast.type_def(def).qname != "sys::Obj" {
            let obj = self.c.ns.obj_type;
            self.c.ns.ast.type_def_mut(def).base = Some(obj);
        }

        // body
        self.consume_expected(token::LBRACE)?;
        while self.curt != token::RBRACE {
            // parse the field or method
            let slot = self.slot_def(def)?;

            // check for dup name, otherwise add it
            let name = self.c.ns.ast.slot(slot).name.clone();
            if self.c.ns.ast.type_def(def).slots_by_name.contains_key(&name) {
                let loc = self.c.ns.ast.slot(slot).loc().clone();
                self.c.err_loc(&format!("Duplicate slot name '{}'", name), Some(loc));
            } else {
                self.c.ns.add_slot(TypeRef::Def(def), SlotRef::Def(slot));
            }
        }
        self.consume_expected(token::RBRACE)?;
        Ok(def)
    }

    /// `typeFlags()`
    pub(crate) fn type_flags(&mut self) -> CResult<i32> {
        let mut flags = 0;
        let mut protection = false;
        loop {
            match self.curt {
                token::ABSTRACT => flags |= type_ref::ABSTRACT,
                token::CONST => flags |= type_ref::CONST,
                token::FINAL => flags |= type_ref::FINAL,
                token::INTERNAL => {
                    flags |= type_ref::INTERNAL;
                    protection = true;
                }
                token::PUBLIC => {
                    flags |= type_ref::PUBLIC;
                    protection = true;
                }
                _ => break,
            }
            self.consume();
        }
        if !protection {
            flags |= type_ref::PUBLIC;
        }
        Ok(flags)
    }

    //////////////////////////////////////////////////////////////////////////
    // SlotDef
    //////////////////////////////////////////////////////////////////////////

    /// `slotDef(parent)`
    fn slot_def(&mut self, parent: TypeDefId) -> CResult<SlotDefId> {
        // comment
        let mut doc = None;
        while self.curt == token::DOC_COMMENT {
            doc = Some(self.consume_expected(token::DOC_COMMENT)?.value.to_string());
        }

        // slot definition
        let slot = self.do_slot_def(parent)?;
        self.c.ns.ast.slot_mut(slot).doc = doc;
        Ok(slot)
    }

    fn do_slot_def(&mut self, parent: TypeDefId) -> CResult<SlotDefId> {
        let loc = self.loc.clone();

        let facets = self.facets()?;
        let flags = self.slot_flags()?;

        // constructor
        let mark = self.pos;
        let is_parent_name = match &self.cur_token().value {
            TokenValue::Str(s) => *s == self.c.ns.ast.type_def(parent).name,
            _ => false,
        };
        if self.curt == token::ID && is_parent_name && self.peekt == token::LPAREN {
            self.consume_id()?;
            let lparen = self.pos;
            self.consume_expected(token::LPAREN)?;
            let is_ctor = self.curt == token::RPAREN || (self.try_type()?.is_some() && self.cur_token().is_id());
            if is_ctor {
                self.reset(lparen);
                let void = self.c.ns.void_type;
                return self.method_def(loc, parent, flags, slot::INSTANCE_INIT.to_string(), facets, void);
            }
        }
        self.reset(mark);

        // type declaration
        let ty = match self.try_type()? {
            Some(t) => t,
            None => return Err(self.err("Expected field or method definition, invalid type signature").into()),
        };

        // if parens then this an inline field with ctor arguments
        let mut ctor_args = None;
        if self.curt == token::LPAREN {
            if self.c.ns.t(ty).is_array() {
                let loc = self.loc.clone();
                self.c.err_loc("Cannot call constructor on an array field", Some(loc));
            }
            ctor_args = Some(self.call_args()?);
        }

        // field or method name
        let name = self.consume_id()?;

        if self.curt == token::LPAREN {
            self.method_def(loc, parent, flags, name, facets, ty)
        } else {
            self.field_def(loc, parent, flags, name, facets, ty, ctor_args)
        }
    }

    /// `slotFlags()`
    pub(crate) fn slot_flags(&mut self) -> CResult<i32> {
        // parse specified flags
        let loc = self.loc.clone();
        let mut flags = 0;
        let mut protection = false;
        loop {
            match self.curt {
                token::ABSTRACT => flags |= slot::ABSTRACT,
                token::ACTION => flags |= slot::ACTION,
                token::CONST => flags |= slot::CONST,
                token::DEFINE => flags |= slot::DEFINE,
                token::INLINE => flags |= slot::INLINE,
                token::INTERNAL => {
                    flags |= slot::INTERNAL;
                    protection = true;
                }
                token::NATIVE => flags |= slot::NATIVE,
                token::OVERRIDE => flags |= slot::OVERRIDE,
                token::PRIVATE => {
                    flags |= slot::PRIVATE;
                    protection = true;
                }
                token::PROPERTY => flags |= slot::PROPERTY,
                token::PROTECTED => {
                    flags |= slot::PROTECTED;
                    protection = true;
                }
                token::PUBLIC => {
                    flags |= slot::PUBLIC;
                    protection = true;
                }
                token::STATIC => flags |= slot::STATIC,
                token::VIRTUAL => flags |= slot::VIRTUAL,
                _ => break,
            }
            self.consume();
        }

        // abstract implies virtual
        if (flags & slot::ABSTRACT) != 0 {
            if (flags & slot::VIRTUAL) != 0 {
                self.c.err_loc("The 'virtual' modifier is implied by 'abstract'", Some(loc.clone()));
            }
            flags |= slot::VIRTUAL;
        }

        // define implies static
        if (flags & slot::DEFINE) != 0 {
            if (flags & slot::STATIC) != 0 {
                self.c.err_loc("The 'static' modifier is implied by 'define'", Some(loc.clone()));
            }
            flags |= slot::STATIC;
        }

        // action implies public and virtual
        if (flags & slot::ACTION) != 0 {
            if ((flags & slot::VIRTUAL) != 0) && ((flags & slot::ABSTRACT) == 0) {
                self.c.err_loc("The 'virtual' modifier is implied by 'action'", Some(loc.clone()));
            }
            flags |= slot::VIRTUAL;

            if (flags & slot::PUBLIC) != 0 {
                self.c.err_loc("The 'public' modifier is implied by 'action'", Some(loc.clone()));
            }
        }

        // property implies public
        if (flags & slot::PROPERTY) != 0 && (flags & slot::PUBLIC) != 0 {
            self.c.err_loc("The 'public' modifier is implied by 'property'", Some(loc.clone()));
        }

        // property implies inline
        if (flags & slot::PROPERTY) != 0 && (flags & slot::INLINE) != 0 {
            self.c.err_loc("The 'inline' modifier is implied by 'property'", Some(loc.clone()));
        }

        // public is implicits
        if !protection {
            flags |= slot::PUBLIC;
        }

        Ok(flags)
    }

    //////////////////////////////////////////////////////////////////////////
    // FieldDef
    //////////////////////////////////////////////////////////////////////////

    #[allow(clippy::too_many_arguments)]
    fn field_def(
        &mut self,
        loc: Location,
        parent: TypeDefId,
        mut flags: i32,
        name: String,
        facets: Vec<FacetDef>,
        ty: TypeRef,
        ctor_args: Option<Vec<ExprId>>,
    ) -> CResult<SlotDefId> {
        // reference property types are implied inline
        if ((flags & slot::PROPERTY) != 0) && !self.c.ns.t(ty).is_primitive() {
            flags |= slot::INLINE;
        }

        let mut init = None;
        if (self.curt == token::ASSIGN) || (self.curt == token::PROP_ASSIGN) {
            self.consume();
            if self.curt == token::LBRACE {
                if self.peekt == token::DOT {
                    init = Some(self.array_initializer()?);
                } else {
                    init = Some(self.array_literal(flags, ty)?);
                }
            } else {
                let e = self.expr()?;
                self.c.ns.expr_is_null_literal(e, ty); // coerce null to correct type if necessary
                init = Some(e);
            }
        }
        self.end_of_stmt()?;

        // define implies const
        if (flags & slot::DEFINE) != 0 {
            if (flags & slot::CONST) != 0 {
                self.c.err_loc("Cannot use 'const' modifier on define", Some(loc.clone()));
            }
            flags |= slot::CONST;
        }

        Ok(self.c.ns.new_field_def(loc, parent, flags, name, facets, ty, init, ctor_args))
    }

    /// `arrayInitializer()`
    pub(crate) fn array_initializer(&mut self) -> CResult<ExprId> {
        let loc = self.loc.clone();
        let msg = "Expected object array initializer '{...}'";
        self.consume_msg(token::LBRACE, msg)?;
        self.consume_msg(token::DOT, msg)?;
        self.consume_msg(token::DOT, msg)?;
        self.consume_msg(token::DOT, msg)?;
        self.consume_msg(token::RBRACE, msg)?;
        Ok(self.c.ns.new_init_array(loc))
    }

    /// `arrayLiteral(flags, type)`
    pub(crate) fn array_literal(&mut self, flags: i32, ty: TypeRef) -> CResult<ExprId> {
        // verify this is a define
        let loc = self.loc.clone();
        if (flags & slot::DEFINE) == 0 {
            return Err(self.c.err_loc("Array literals only supported on define fields", Some(loc)).into());
        }

        // verify this is an array
        if !self.c.ns.t(ty).is_array() {
            return Err(self.c.err_loc("Cannot use array literal with non-array field", Some(loc)).into());
        }

        // parse array
        let mut acc = Vec::new();
        self.consume_expected(token::LBRACE)?;
        if self.curt == token::COMMA {
            self.consume();
        } else {
            loop {
                let lit = self.literal()?;
                acc.push(self.c.ns.ast.expr(lit).literal_value().clone());
                if self.curt != token::COMMA {
                    break;
                }
                self.consume_expected(token::COMMA)?;
            }
        }
        self.consume_expected(token::RBRACE)?;
        Ok(self.c.ns.new_literal_typed(loc, expr::ARRAY_LITERAL, ty, LiteralValue::Array(acc)))
    }

    //////////////////////////////////////////////////////////////////////////
    // MethodDef
    //////////////////////////////////////////////////////////////////////////

    fn method_def(&mut self, loc: Location, parent: TypeDefId, flags: i32, name: String, facets: Vec<FacetDef>, ret: TypeRef) -> CResult<SlotDefId> {
        self.in_void = self.c.ns.t(ret).is_void();
        let is_static = (flags & slot::STATIC) != 0;
        let params = self.params(is_static)?;

        let code;
        if (flags & (slot::ABSTRACT | slot::NATIVE)) != 0 {
            if self.curt == token::LBRACE {
                return Err(self.err("Abstract and native methods cannot have method bodies").into());
            }
            code = None;
            self.end_of_stmt()?;
        } else {
            if self.curt != token::LBRACE {
                return Err(self.err("Expected method body").into());
            }
            code = Some(self.block()?);
        }

        Ok(self.c.ns.new_method_def(loc, parent, flags, name, facets, ret, params, code))
    }

    fn params(&mut self, is_static: bool) -> CResult<Vec<crate::ast::ParamDefId>> {
        let mut acc = Vec::new();
        self.consume_expected(token::LPAREN)?;
        let mut index = if is_static { 0 } else { 1 };
        if self.curt != token::RPAREN {
            loop {
                let param = self.param(index)?;
                let ty = self.c.ns.ast.param(param).ty;
                index += if self.c.ns.t(ty).is_wide() { 2 } else { 1 };
                acc.push(param);
                if self.curt == token::RPAREN {
                    break;
                }
                self.consume_expected(token::COMMA)?;
            }
        }
        self.consume_expected(token::RPAREN)?;
        Ok(acc)
    }

    fn param(&mut self, index: i32) -> CResult<crate::ast::ParamDefId> {
        let loc = self.loc.clone();
        let ty = self.type_()?;
        let name = self.consume_id()?;
        Ok(self.c.ns.ast.add_param(ParamDef::new(loc, index, ty, name)))
    }

    //////////////////////////////////////////////////////////////////////////
    // Statements
    //////////////////////////////////////////////////////////////////////////

    /// `block()`
    pub fn block(&mut self) -> CResult<BlockId> {
        self.verify(token::LBRACE)?;
        self.stmt_or_block()
    }

    /// `stmtOrBlock()`
    pub fn stmt_or_block(&mut self) -> CResult<BlockId> {
        let block = self.new_block(self.cur_token().loc.clone());
        if self.curt != token::LBRACE {
            let s = self.stmt()?;
            self.c.ns.ast.block_mut(block).add(s);
        } else {
            self.consume_expected(token::LBRACE)?;
            while self.curt != token::RBRACE {
                let s = self.stmt()?;
                self.c.ns.ast.block_mut(block).add(s);
            }
            self.consume_expected(token::RBRACE)?;
        }
        Ok(block)
    }

    fn new_block(&mut self, loc: Location) -> BlockId {
        self.c.ns.ast.add_block(Block::new(loc))
    }

    fn add_stmt(&mut self, loc: Location, kind: StmtKind) -> StmtId {
        self.c.ns.ast.add_stmt(Stmt::new(loc, kind))
    }

    fn stmt(&mut self) -> CResult<StmtId> {
        let _level = crate::java_stack::enter(&crate::java_stack::PARSER_STMT);
        // label: stmt
        let mut label = None;
        if self.curt == token::ID && self.peekt == token::COLON {
            label = Some(self.consume_id()?);
            self.consume_expected(token::COLON)?;
        }

        let stmt = self.do_stmt()?;
        self.c.ns.ast.stmt_mut(stmt).label = label;
        Ok(stmt)
    }

    fn do_stmt(&mut self) -> CResult<StmtId> {
        match self.curt {
            token::RETURN => self.return_stmt(),
            token::IF => self.if_stmt(),
            token::FOR => self.for_stmt(),
            token::FOREACH => self.foreach_stmt(),
            token::WHILE => self.while_stmt(),
            token::DO => self.do_while_stmt(),
            token::BREAK => self.break_stmt(),
            token::CONTINUE => self.continue_stmt(),
            token::ASSERT => self.assert_stmt(),
            token::GOTO => self.goto_stmt(),
            token::SWITCH => self.switch_stmt(),
            _ => self.expr_or_local_def(true),
        }
    }

    fn expr_or_local_def(&mut self, is_end_of_stmt: bool) -> CResult<StmtId> {
        let loc = self.loc.clone();

        // check if we have a potential type followed
        // by a identifier which we assume to be a local
        // variable declaration
        let mark = self.pos;
        let ty = self.try_type()?;
        if let Some(ty) = ty {
            if self.cur_token().is_id() {
                return self.local_def_stmt(ty, is_end_of_stmt);
            }
        }
        self.reset(mark);

        // must be expr statement
        let e = self.expr()?;
        let expr_stmt = self.add_stmt(loc, StmtKind::ExprStmt { expr: e });
        if is_end_of_stmt {
            self.end_of_stmt()?;
        }
        Ok(expr_stmt)
    }

    fn local_def_stmt(&mut self, ty: TypeRef, is_end_of_stmt: bool) -> CResult<StmtId> {
        let loc = self.loc.clone();

        let id = self.consume_id()?;
        let mut init = None;
        if (self.curt == token::ASSIGN) || (self.curt == token::PROP_ASSIGN) {
            self.consume();
            init = Some(self.expr()?);
        }
        if is_end_of_stmt {
            self.end_of_stmt()?;
        }
        Ok(self.c.ns.ast.add_stmt(Stmt::new_local_def(loc, ty, id, init)))
    }

    fn return_stmt(&mut self) -> CResult<StmtId> {
        let loc = self.loc.clone();
        self.consume_expected(token::RETURN)?;
        let mut e = None;
        if !self.in_void {
            e = Some(self.expr()?);
        }
        self.end_of_stmt()?;
        Ok(self.add_stmt(loc, StmtKind::Return { expr: e, foreach_depth: 0 }))
    }

    fn if_stmt(&mut self) -> CResult<StmtId> {
        let loc = self.loc.clone();
        self.consume_expected(token::IF)?;
        self.consume_expected(token::LPAREN)?;
        let cond = self.expr()?;
        self.consume_expected(token::RPAREN)?;
        let true_block = self.stmt_or_block()?;
        let mut false_block = None;
        if self.curt == token::ELSE {
            self.consume_expected(token::ELSE)?;
            false_block = Some(self.stmt_or_block()?);
        }
        Ok(self.add_stmt(loc, StmtKind::If { cond, true_block, false_block }))
    }

    fn while_stmt(&mut self) -> CResult<StmtId> {
        let loc = self.loc.clone();
        self.consume_expected(token::WHILE)?;
        self.consume_expected(token::LPAREN)?;
        let cond = self.expr()?;
        self.consume_expected(token::RPAREN)?;

        let block;
        if self.curt == token::SEMICOLON {
            // no body
            block = self.new_block(self.loc.clone());
            self.consume();
        } else {
            block = self.stmt_or_block()?;
        }

        Ok(self.add_stmt(loc, StmtKind::While { cond: Some(cond), block }))
    }

    fn do_while_stmt(&mut self) -> CResult<StmtId> {
        let loc = self.loc.clone();
        self.consume_expected(token::DO)?;
        let block = self.stmt_or_block()?;
        self.consume_expected(token::WHILE)?;
        self.consume_expected(token::LPAREN)?;
        let cond = self.expr()?;
        self.consume_expected(token::RPAREN)?;
        self.end_of_stmt()?;
        Ok(self.add_stmt(loc, StmtKind::DoWhile { cond: Some(cond), block }))
    }

    fn for_stmt(&mut self) -> CResult<StmtId> {
        let loc = self.loc.clone();
        self.consume_expected(token::FOR)?;
        self.consume_expected(token::LPAREN)?;

        let mut init = None;
        if self.curt != token::SEMICOLON {
            init = Some(self.expr_or_local_def(false)?);
        }
        self.consume_expected(token::SEMICOLON)?;

        let mut cond = None;
        if self.curt != token::SEMICOLON {
            cond = Some(self.expr()?);
        }
        self.consume_expected(token::SEMICOLON)?;

        let mut update = None;
        if self.curt != token::RPAREN {
            update = Some(self.expr()?);
        }
        self.consume_expected(token::RPAREN)?;

        let block;
        if self.curt == token::SEMICOLON {
            // no body
            block = self.new_block(self.loc.clone());
            self.consume();
        } else {
            block = self.stmt_or_block()?;
        }

        Ok(self.add_stmt(loc, StmtKind::For { init, cond, update, block }))
    }

    fn foreach_stmt(&mut self) -> CResult<StmtId> {
        let loc = self.loc.clone();

        self.consume_expected(token::FOREACH)?;
        self.consume_expected(token::LPAREN)?;
        let local_loc = self.loc.clone();
        let ty = self.type_()?;
        let name = self.consume_id()?;
        let local = self.c.ns.ast.add_stmt(Stmt::new_local_def(local_loc, ty, name, None));
        self.consume_expected(token::COLON)?;
        let array = self.expr()?;
        let mut length = None;
        if self.curt == token::COMMA {
            self.consume_expected(token::COMMA)?;
            length = Some(self.expr()?);
        }
        self.consume_expected(token::RPAREN)?;

        let block = self.stmt_or_block()?;
        Ok(self.add_stmt(loc, StmtKind::Foreach { local, array, length, block }))
    }

    fn break_stmt(&mut self) -> CResult<StmtId> {
        let loc = self.loc.clone();
        self.consume_expected(token::BREAK)?;
        self.end_of_stmt()?;
        Ok(self.add_stmt(loc, StmtKind::Break))
    }

    fn continue_stmt(&mut self) -> CResult<StmtId> {
        let loc = self.loc.clone();
        self.consume_expected(token::CONTINUE)?;
        self.end_of_stmt()?;
        Ok(self.add_stmt(loc, StmtKind::Continue))
    }

    fn assert_stmt(&mut self) -> CResult<StmtId> {
        let loc = self.loc.clone();
        self.consume_expected(token::ASSERT)?;
        self.consume_expected(token::LPAREN)?;
        let cond = self.expr()?;
        self.consume_expected(token::RPAREN)?;
        self.end_of_stmt()?;
        Ok(self.add_stmt(loc, StmtKind::Assert { cond }))
    }

    fn goto_stmt(&mut self) -> CResult<StmtId> {
        let loc = self.loc.clone();
        self.consume_expected(token::GOTO)?;
        let dest_label = self.consume_id()?;
        self.end_of_stmt()?;
        Ok(self.add_stmt(loc, StmtKind::Goto { dest_label, dest_stmt: None, op: None }))
    }

    fn switch_stmt(&mut self) -> CResult<StmtId> {
        let loc = self.loc.clone();

        // switch(cond)
        self.consume_expected(token::SWITCH)?;
        self.consume_expected(token::LPAREN)?;
        let cond = self.expr()?;
        self.consume_expected(token::RPAREN)?;

        // opening {
        self.consume_expected(token::LBRACE)?;

        // case blocks
        let mut cases = Vec::new();
        while self.curt == token::CASE {
            let case_loc = self.loc.clone();

            // label
            self.consume_expected(token::CASE)?;
            let label = self.expr()?;
            self.consume_expected(token::COLON)?;

            // statements
            let block = self.new_block(self.loc.clone());
            while self.curt != token::CASE && self.curt != token::DEFAULT && self.curt != token::RBRACE {
                let s = self.stmt()?;
                self.c.ns.ast.block_mut(block).add(s);
            }
            let block = if self.c.ns.ast.block(block).is_empty() { None } else { Some(block) };
            cases.push(Case { loc: case_loc, label, block });
        }

        // default
        let mut default_block = None;
        if self.curt == token::DEFAULT {
            self.consume_expected(token::DEFAULT)?;
            self.consume_expected(token::COLON)?;
            let block = self.new_block(self.loc.clone());
            default_block = Some(block);
            while self.curt != token::RBRACE {
                let s = self.stmt()?;
                self.c.ns.ast.block_mut(block).add(s);
            }
        }

        // closing }
        self.consume_expected(token::RBRACE)?;
        Ok(self.add_stmt(loc, StmtKind::Switch { cond, cases, default_block }))
    }

    fn end_of_stmt(&mut self) -> CResult<()> {
        if self.curt == token::SEMICOLON {
            self.consume();
            return Ok(());
        }
        if self.cur_is_newline {
            return Ok(());
        }
        if self.curt == token::RBRACE {
            return Ok(());
        }
        let msg = format!("Expected end of statement, not {}", tok_str(self.cur_token())?);
        Err(self.err(&msg).into())
    }

    //////////////////////////////////////////////////////////////////////////
    // Expr
    //////////////////////////////////////////////////////////////////////////

    /// `expr()`
    pub fn expr(&mut self) -> CResult<ExprId> {
        let _level = crate::java_stack::enter(&crate::java_stack::PARSER_EXPR);
        self.assign_expr()
    }

    fn expr_loc(&self, e: ExprId) -> Location {
        self.c.ns.ast.expr(e).loc.clone()
    }

    fn assign_expr(&mut self) -> CResult<ExprId> {
        let e = self.ternary()?;
        if self.cur_token().is_assign() {
            let loc = self.expr_loc(e);
            let op = self.consume();
            let rhs = self.assign_expr()?;
            return Ok(self.c.ns.new_binary(loc, op, e, rhs));
        }
        Ok(e)
    }

    fn ternary(&mut self) -> CResult<ExprId> {
        let e = self.cond_or_expr()?;
        if self.curt == token::QUESTION {
            let loc = self.expr_loc(e);
            self.consume_expected(token::QUESTION)?;
            let true_expr = self.cond_or_expr()?;
            self.consume_expected(token::COLON)?;
            let false_expr = self.cond_or_expr()?;
            return Ok(self.c.ns.new_ternary(loc, e, true_expr, false_expr));
        }
        Ok(e)
    }

    fn cond_or_expr(&mut self) -> CResult<ExprId> {
        self.cond_expr(token::DOUBLE_PIPE, expr::COND_OR, Parser::cond_and_expr)
    }

    fn cond_and_expr(&mut self) -> CResult<ExprId> {
        self.cond_expr(token::DOUBLE_AMP, expr::COND_AND, Parser::bit_or_expr)
    }

    fn cond_expr(&mut self, tok: i32, id: i32, operand: fn(&mut Self) -> CResult<ExprId>) -> CResult<ExprId> {
        let mut e = operand(self)?;
        if self.curt == tok {
            let loc = self.expr_loc(e);
            let op = self.cur_token().clone();
            let cond = self.c.ns.new_cond(loc, id, op, e);
            while self.curt == tok {
                self.consume();
                let next = operand(self)?;
                if let crate::ast::ExprKind::Cond { operands, .. } = &mut self.c.ns.ast.expr_mut(cond).kind {
                    operands.push(next);
                }
            }
            e = cond;
        }
        Ok(e)
    }

    /// The left-associative binary levels: `while (curt in toks) expr = new Binary(expr.loc,
    /// consume(), expr, next())`.
    fn binary_level(&mut self, toks: &[i32], next: fn(&mut Self) -> CResult<ExprId>) -> CResult<ExprId> {
        let mut e = next(self)?;
        while toks.contains(&self.curt) {
            let loc = self.expr_loc(e);
            let op = self.consume();
            let rhs = next(self)?;
            e = self.c.ns.new_binary(loc, op, e, rhs);
        }
        Ok(e)
    }

    fn bit_or_expr(&mut self) -> CResult<ExprId> {
        self.binary_level(&[token::PIPE], Parser::bit_xor_expr)
    }

    fn bit_xor_expr(&mut self) -> CResult<ExprId> {
        self.binary_level(&[token::CARET], Parser::bit_and_expr)
    }

    fn bit_and_expr(&mut self) -> CResult<ExprId> {
        self.binary_level(&[token::AMP], Parser::equality_expr)
    }

    fn equality_expr(&mut self) -> CResult<ExprId> {
        self.binary_level(&[token::EQ, token::NOT_EQ], Parser::relational_expr)
    }

    fn relational_expr(&mut self) -> CResult<ExprId> {
        self.binary_level(&[token::LT, token::LT_EQ, token::GT, token::GT_EQ], Parser::elvis)
    }

    fn elvis(&mut self) -> CResult<ExprId> {
        self.binary_level(&[token::ELVIS], Parser::shift_expr)
    }

    fn shift_expr(&mut self) -> CResult<ExprId> {
        self.binary_level(&[token::LSHIFT, token::RSHIFT], Parser::add_expr)
    }

    fn add_expr(&mut self) -> CResult<ExprId> {
        self.binary_level(&[token::PLUS, token::MINUS], Parser::mult_expr)
    }

    fn mult_expr(&mut self) -> CResult<ExprId> {
        self.binary_level(&[token::STAR, token::SLASH, token::PERCENT], Parser::paren_expr)
    }

    fn paren_expr(&mut self) -> CResult<ExprId> {
        if self.curt != token::LPAREN {
            return self.unary_expr();
        }

        let loc = self.loc.clone();
        self.consume_expected(token::LPAREN)?;

        if let Some(cast) = self.try_cast_type()? {
            self.consume_expected(token::RPAREN)?;
            let target = self.paren_expr()?;
            return Ok(self.c.ns.new_cast(loc, cast, target));
        }

        let mut e = self.expr()?;
        self.consume_expected(token::RPAREN)?;
        loop {
            match self.term_suffix_expr(e)? {
                None => return Ok(e),
                Some(suffix) => e = suffix,
            }
        }
    }

    fn unary_expr(&mut self) -> CResult<ExprId> {
        let _level = crate::java_stack::enter(&crate::java_stack::PARSER_UNARY_EXPR);
        // plus is ignored
        if self.curt == token::PLUS {
            self.consume();
            return self.paren_expr();
        }

        // new/delete
        if self.curt == token::NEW {
            return self.new_expr();
        }
        if self.curt == token::DELETE {
            return self.delete_expr();
        }

        // prefix unary operators
        if self.curt == token::BANG
            || self.curt == token::MINUS
            || self.curt == token::TILDE
            || self.curt == token::INCREMENT
            || self.curt == token::DECREMENT
        {
            let loc = self.loc.clone();
            let op = self.consume();
            let operand = self.paren_expr()?;
            return Ok(self.c.ns.new_unary(loc, op, operand, false));
        }

        let e = self.term_expr()?;

        // postfix operators (located at the operator: the `loc` field)
        if self.curt == token::INCREMENT || self.curt == token::DECREMENT {
            let loc = self.loc.clone();
            let op = self.consume();
            return Ok(self.c.ns.new_unary(loc, op, e, true));
        }

        Ok(e)
    }

    fn new_expr(&mut self) -> CResult<ExprId> {
        // new keyword
        let loc = self.loc.clone();
        self.consume();

        // type
        let of = match self.try_type_base()? {
            Some(t) => t,
            None => return Err(self.err("Expected type name").into()),
        };

        // optional [arrayLength]
        let mut array_length = None;
        if self.curt == token::LBRACKET {
            self.consume();
            array_length = Some(self.expr()?);
            self.consume_expected(token::RBRACKET)?;
        }
        // otherwise expect Type()
        else {
            self.consume_expected(token::LPAREN)?;
            self.consume_expected(token::RPAREN)?;
        }

        Ok(self.c.ns.new_new(loc, of, array_length))
    }

    fn delete_expr(&mut self) -> CResult<ExprId> {
        // delete keyword
        let loc = self.loc.clone();
        self.consume();
        let target = self.expr()?;
        Ok(self.c.ns.new_delete(loc, target))
    }

    fn term_expr(&mut self) -> CResult<ExprId> {
        let mut e = self.term_base_expr()?;
        loop {
            match self.term_suffix_expr(e)? {
                None => return Ok(e),
                Some(suffix) => e = suffix,
            }
        }
    }

    fn term_base_expr(&mut self) -> CResult<ExprId> {
        if self.cur_token().is_literal() {
            return self.literal();
        }
        let loc = self.loc.clone();

        match self.curt {
            token::ID => return self.id_expr(None, false),
            token::THIS => {
                self.consume();
                return Ok(self.c.ns.new_this(loc));
            }
            token::SUPER => {
                self.consume();
                return Ok(self.c.ns.new_super(loc));
            }
            _ => {}
        }

        let keyword = self.cur_token().type_keyword(&self.c.ns);
        if let Some(keyword) = keyword {
            if self.peekt == token::DOT {
                self.consume();
                self.consume();
                if self.curt == token::ID {
                    let id = self.consume_id()?;
                    if id == "type" {
                        return Ok(self.c.ns.new_literal(loc, expr::TYPE_LITERAL, LiteralValue::Type(keyword)));
                    }
                    if id == "sizeof" {
                        return Ok(self.c.ns.new_literal(loc, expr::SIZE_OF, LiteralValue::Type(keyword)));
                    }
                }
                let msg = format!("Expected type literal expression, not '{}'", tok_str(self.cur_token())?);
                return Err(self.err(&msg).into());
            }
        }

        let msg = format!("Expected expression, not '{}'", tok_str(self.cur_token())?);
        Err(self.err(&msg).into())
    }

    /// `literal()`
    pub fn literal(&mut self) -> CResult<ExprId> {
        let loc = self.loc.clone();

        if self.curt == token::MINUS {
            self.consume();
            let id = match self.curt {
                token::INT_LITERAL => expr::INT_LITERAL,
                token::LONG_LITERAL => expr::LONG_LITERAL,
                token::FLOAT_LITERAL => expr::FLOAT_LITERAL,
                token::DOUBLE_LITERAL => expr::DOUBLE_LITERAL,
                token::TIME_LITERAL => expr::TIME_LITERAL,
                _ => {
                    let msg = format!("Expected int, long, float, double, or time literal, not '{}'", tok_str(self.cur_token())?);
                    return Err(self.err(&msg).into());
                }
            };
            let value = literal_value(&self.consume().value);
            let literal = self.c.ns.new_literal(loc, id, value);
            return Ok(self.c.ns.literal_negate(literal));
        }

        let (id, value) = match self.curt {
            token::TRUE => {
                self.consume();
                (expr::TRUE_LITERAL, LiteralValue::Bool(true))
            }
            token::FALSE => {
                self.consume();
                (expr::FALSE_LITERAL, LiteralValue::Bool(false))
            }
            token::INT_LITERAL => (expr::INT_LITERAL, literal_value(&self.consume().value)),
            token::LONG_LITERAL => (expr::LONG_LITERAL, literal_value(&self.consume().value)),
            token::FLOAT_LITERAL => (expr::FLOAT_LITERAL, literal_value(&self.consume().value)),
            token::DOUBLE_LITERAL => (expr::DOUBLE_LITERAL, literal_value(&self.consume().value)),
            token::NULL => {
                self.consume();
                (expr::NULL_LITERAL, LiteralValue::Null)
            }
            token::TIME_LITERAL => (expr::TIME_LITERAL, literal_value(&self.consume().value)),
            token::STR_LITERAL => (expr::STR_LITERAL, literal_value(&self.consume().value)),
            token::BUF_LITERAL => (expr::BUF_LITERAL, literal_value(&self.consume().value)),
            _ => {
                let msg = format!("Expected literal, not '{}'", tok_str(self.cur_token())?);
                return Err(self.err(&msg).into());
            }
        };
        Ok(self.c.ns.new_literal(loc, id, value))
    }

    fn id_expr(&mut self, target: Option<ExprId>, safe_nav: bool) -> CResult<ExprId> {
        let loc = self.loc.clone();
        let mut name = self.consume_id()?;
        let e = if self.curt == token::LPAREN {
            let args = self.call_args()?;
            self.c.ns.new_call_named(loc, target, name, args)
        } else {
            // Check for qname (kit::Type)
            if self.curt == token::DOUBLE_COLON {
                self.consume_expected(token::DOUBLE_COLON)?;
                name = format!("{}::{}", name, self.consume_id()?);
            }
            self.c.ns.new_name(loc, target, name)
        };
        if let Some(n) = self.c.ns.ast.expr_mut(e).kind.name_expr_mut() {
            n.safe_nav = safe_nav;
        }
        Ok(e)
    }

    fn call_args(&mut self) -> CResult<Vec<ExprId>> {
        let mut acc = Vec::new();
        self.consume_expected(token::LPAREN)?;
        if self.curt != token::RPAREN {
            loop {
                acc.push(self.expr()?);
                if self.curt == token::RPAREN {
                    break;
                }
                self.consume_expected(token::COMMA)?;
            }
        }
        self.consume_expected(token::RPAREN)?;
        Ok(acc)
    }

    fn term_suffix_expr(&mut self, target: ExprId) -> CResult<Option<ExprId>> {
        if self.curt == token::DOT {
            self.consume_expected(token::DOT)?;
            return self.id_expr(Some(target), false).map(Some);
        }

        if self.curt == token::SAFE_NAV {
            self.consume_expected(token::SAFE_NAV)?;
            return self.id_expr(Some(target), true).map(Some);
        }

        // TODO: need to deal with local variable
        // definitions such as Foo[] x and Foo[len]

        if self.curt == token::LBRACKET {
            let loc = self.loc.clone();
            self.consume_expected(token::LBRACKET)?;
            if self.curt == token::RBRACKET {
                return Err(self.err("Local variable array types not supported yet").into());
            }
            let index = self.expr()?;
            self.consume_expected(token::RBRACKET)?;
            return Ok(Some(self.c.ns.new_index(loc, target, index)));
        }

        Ok(None)
    }

    ////////////////////////////////////////////////////////////////
    // Facets
    ////////////////////////////////////////////////////////////////

    /// `facets()`
    fn facets(&mut self) -> CResult<Vec<FacetDef>> {
        let mut acc = Vec::new();
        while self.curt == token::AT {
            self.consume();
            let loc = self.loc.clone();
            let name = self.consume_id()?;
            let value = if self.curt == token::ASSIGN {
                self.consume_expected(token::ASSIGN)?;
                self.expr()?
            } else {
                self.c.ns.new_literal(loc.clone(), expr::TRUE_LITERAL, LiteralValue::Bool(true))
            };
            acc.push(FacetDef::new(loc, name, value));
        }
        Ok(acc)
    }

    //////////////////////////////////////////////////////////////////////////
    // Type
    //////////////////////////////////////////////////////////////////////////

    /// `type()`: parse a type production.
    pub fn type_(&mut self) -> CResult<TypeRef> {
        match self.do_try_type() {
            Ok(Some(t)) => Ok(t),
            Ok(None) => {
                let loc = self.loc.clone();
                Err(self.c.err_loc("Expected type name", Some(loc)).into())
            }
            Err(TypeErr::Parse(e)) => Err(self.c.err_loc(&e.msg, Some(e.loc)).into()),
            Err(TypeErr::Other(e)) => Err(e),
        }
    }

    /// `tryType()`: attempt to parse a type production or return null if we know for sure
    /// we don't have a type.
    pub fn try_type(&mut self) -> CResult<Option<TypeRef>> {
        match self.do_try_type() {
            Ok(t) => Ok(t),
            Err(TypeErr::Parse(_)) => Ok(None),
            Err(TypeErr::Other(e)) => Err(e),
        }
    }

    fn do_try_type(&mut self) -> Result<Option<TypeRef>, TypeErr> {
        let mut ty = match self.try_type_base()? {
            None => return Ok(None),
            Some(t) => t,
        };

        if self.curt == token::LBRACKET {
            ty = self.array_type(ty)?;
        }

        if self.curt == token::LBRACKET {
            let loc = self.cur_token().loc.clone();
            return Err(TypeErr::Parse(ParseTypeException { msg: "Multi-dimensional arrays not supported".to_string(), loc }));
        }

        Ok(Some(ty))
    }

    /// `tryTypeBase()`
    pub fn try_type_base(&mut self) -> CResult<Option<TypeRef>> {
        let keyword = self.cur_token().type_keyword(&self.c.ns);
        if let Some(keyword) = keyword {
            self.consume();
            return Ok(Some(keyword));
        }

        let loc = self.loc.clone();
        if self.curt == token::ID {
            let mut id = self.consume_id()?;
            if self.curt == token::DOUBLE_COLON {
                self.consume();
                id = format!("{}::{}", id, self.consume_id()?);
            }
            return Ok(Some(self.c.ns.new_unresolved_type(Some(loc), id)));
        }

        Ok(None)
    }

    fn array_type(&mut self, of: TypeRef) -> Result<TypeRef, TypeErr> {
        self.consume_expected(token::LBRACKET)?;
        let loc = self.cur_token().loc.clone();

        let ty = if self.curt == token::RBRACKET {
            self.c.ns.new_array_type(Some(loc.clone()), of, None, false)
        } else if self.curt == token::ID {
            let id = self.define_id()?;
            let len = self.c.ns.new_array_len(ArrayLen::Unresolved(id));
            self.c.ns.new_array_type(Some(loc.clone()), of, Some(len), false)
        } else if self.curt == token::INT_LITERAL {
            let len = self.consume().value_to_int();
            let len = self.c.ns.new_array_len(ArrayLen::Literal(len));
            self.c.ns.new_array_type(Some(loc.clone()), of, Some(len), false)
        } else {
            let msg = format!("Expected array length, not '{}'", tok_str(self.cur_token())?);
            return Err(TypeErr::Parse(ParseTypeException { msg, loc }));
        };

        if self.curt != token::RBRACKET {
            let msg = format!("Expected ']', not '{}'", tok_str(self.cur_token())?);
            return Err(TypeErr::Parse(ParseTypeException { msg, loc }));
        }
        self.consume();
        Ok(ty)
    }

    /// Try to parse a cast type production, and if the current sequence of
    /// tokens is not a type production, then leave the tokens untouched
    /// and return null.  We assume the open paren has been consumed
    /// and if successful the cur token should be left on the close paren.
    /// NOTE: this method must be kept in sync with type()
    fn try_cast_type(&mut self) -> CResult<Option<TypeRef>> {
        // In Sedona just like C/C#/Java, a paren could mean either a
        // cast or a parenthesized expression, to figure this out
        // we follow the C# ECMA spec (14.6.6 Cast expressions)...
        //
        // To resolve cast expression ambiguities, the following rule exists: a
        // sequence of one or more tokens enclosed in parentheses is considered
        // the start of a cast expression only if at least one of the following
        // are true:
        //  - the sequence of tokens is a correct grammar for a type, but not for
        //    an expression (for example a::b)
        //  - the sequence of tokens is a correct grammar for a type (for example
        //    a or a::b), and the token immediately following the closing parentheses
        //    is an identifier, ~, !, (, a literal, or any keyword (except as
        //    and is in C#)
        //  casts: (x)y  (x)(y) and (x)(-y)
        //  not casts: (x)-y   (as long as x is not a type keyword)

        // attempt to parse a type production
        let mark = self.pos;
        let ty = self.try_type()?;

        // ok at this point we must have a close paren for this to be a cast
        if let Some(ty) = ty {
            if self.curt == token::RPAREN {
                // we can meet rule two by checking the next token
                let peek = self.peek_token();
                if self.peekt == token::ID
                    || self.peekt == token::TILDE
                    || self.peekt == token::BANG
                    || self.peekt == token::LPAREN
                    || peek.is_literal()
                    || peek.is_keyword()
                {
                    return Ok(Some(ty));
                }
            }
        }

        // if we haven't returned by this point, it means we have consumed
        // tokens but discovered that this isn't a cast operation so reset
        // the parser back to the token we were on entering this method
        self.reset(mark);
        Ok(None)
    }

    /// Consume a define identifier which might be in one of the
    /// following forms:
    ///   - kit::Type.slot
    ///   - Type.slot
    ///   - slot
    fn define_id(&mut self) -> CResult<String> {
        let mut id = self.consume_id()?;
        if self.curt == token::DOUBLE_COLON {
            self.consume();
            id = format!("{}::{}", id, self.consume_id()?);
        }
        if self.curt == token::DOT {
            self.consume();
            id = format!("{}.{}", id, self.consume_id()?);
        }
        Ok(id)
    }

    ////////////////////////////////////////////////////////////////
    // Utils
    ////////////////////////////////////////////////////////////////

    /// `err(msg)`: record an error at the current token's location.
    pub fn err(&mut self, msg: &str) -> CompilerException {
        let loc = self.cur_token().loc.clone();
        self.c.err_loc(msg, Some(loc))
    }

    /// The current token (`cur`).
    pub fn cur_token(&self) -> &Token {
        &self.tokens[self.cur]
    }

    /// The token after the current one (`peek`).
    pub fn peek_token(&self) -> &Token {
        &self.tokens[self.peek]
    }

    ////////////////////////////////////////////////////////////////
    // Read
    ////////////////////////////////////////////////////////////////

    /// `consumeId()`
    pub(crate) fn consume_id(&mut self) -> CResult<String> {
        Ok(self.consume_expected(token::ID)?.value.to_string())
    }

    /// `consume(expected)`
    pub(crate) fn consume_expected(&mut self, expected: i32) -> CResult<Token> {
        self.verify(expected)?;
        Ok(self.consume())
    }

    /// `consume(expected, msg)`
    fn consume_msg(&mut self, expected: i32, msg: &str) -> CResult<Token> {
        if self.curt != expected {
            return Err(self.err(msg).into());
        }
        Ok(self.consume())
    }

    /// `verify(expected)`
    pub(crate) fn verify(&mut self, expected: i32) -> CResult<()> {
        if self.curt != expected {
            // Token.toString(int) may be null; string concatenation prints "null"
            let msg = format!(
                "Expected '{}', not '{}'",
                Token::type_to_string(expected).unwrap_or("null"),
                tok_str(self.cur_token())?
            );
            return Err(self.err(&msg).into());
        }
        Ok(())
    }

    /// `consume()`: return the current token and advance.
    pub(crate) fn consume(&mut self) -> Token {
        let result = self.tokens[self.cur].clone();

        // get the next token from the buffer, if pos is past numTokens,
        // then always use the last token which will be eof
        self.pos += 1;
        let next = if self.pos + 1 < self.num_tokens { self.pos + 1 } else { self.num_tokens - 1 };

        self.cur = self.peek;
        self.peek = next;
        self.curt = self.tokens[self.cur].type_;
        self.peekt = self.tokens[self.peek].type_;
        self.loc = self.tokens[self.cur].loc.clone();
        self.cur_is_newline = result.loc.line < self.tokens[self.cur].loc.line;

        result
    }

    /// `readTokens()`: tokenize everything and reset to the first token.
    pub fn read_tokens(&mut self) -> CResult<()> {
        self.tokens = self.tokenizer.tokenize(self.c)?;
        self.num_tokens = self.tokens.len();
        self.reset(0);
        Ok(())
    }

    /// `reset(pos)`
    pub(crate) fn reset(&mut self, pos: usize) {
        self.pos = pos;
        self.cur = pos;
        self.peek = if pos + 1 < self.num_tokens { pos + 1 } else { pos };
        self.curt = self.tokens[self.cur].type_;
        self.peekt = self.tokens[self.peek].type_;
        self.loc = self.tokens[self.cur].loc.clone();
    }
}

/// `Token.value` as an `Expr.Literal` value.
fn literal_value(v: &TokenValue) -> LiteralValue {
    match v {
        TokenValue::None => LiteralValue::Null,
        TokenValue::Int(x) => LiteralValue::Int(*x),
        TokenValue::Long(x) => LiteralValue::Long(*x),
        TokenValue::Float(x) => LiteralValue::Float(*x),
        TokenValue::Double(x) => LiteralValue::Double(*x),
        TokenValue::Str(x) => LiteralValue::Str(x.clone()),
        TokenValue::Buf(x) => LiteralValue::Buf(x.clone()),
    }
}
