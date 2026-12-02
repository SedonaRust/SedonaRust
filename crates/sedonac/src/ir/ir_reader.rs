//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   14 Mar 07  Brian Frank  Creation
//

//! Port of `sedonac.ir.IrReader`: IrReader is parser for the IR text format written by
//! IrWriter.
//!
//! `IrReader extends Parser`; here it wraps a [`Parser`].
//!
//! Errors: `throw err(..)` is a recorded [`crate::compiler_exception::CompilerException`].
//! The Java runtime exceptions the reader raises on malformed input
//! (`NumberFormatException` from `Integer.parseInt`, `ClassCastException` from
//! `Token.valueToInt` or from a non-bool `config` / `asStr` / `operator` facet,
//! `TextUtil.toLiteral` failures in `Token.toString`) are caught by `ReadKits`
//! (`catch (Exception e)`), so they travel as
//! [`crate::compiler_exception::CompilerError::Java`].

use super::{IrKitId, IrOp, IrSlotId, IrTypeId};
use crate::ast::ExprId;
use crate::compiler::Compiler;
use crate::compiler_exception::CResult;
use crate::location::Location;
use crate::namespace::slot::{ABSTRACT, DEFINE, INLINE, NATIVE, PROPERTY};
use crate::namespace::{NativeId, SlotRef, TypeRef};
use crate::parser::token::{self, Token, TokenValue};
use crate::parser::Parser;
use crate::scode::scode as SCode;
use sedona::util::{java, Exception};
use sedona::{Facets, Value};
use std::collections::HashMap;

/// `sedonac.ir.IrReader`
pub struct IrReader<'a> {
    pub p: Parser<'a>,
}

impl<'a> IrReader<'a> {
    /// `new IrReader(compiler, loc, in)`
    pub fn new(c: &'a mut Compiler, loc: &Location, input: &mut dyn std::io::Read) -> CResult<IrReader<'a>> {
        Ok(IrReader { p: Parser::from_stream(c, loc, input)? })
    }

    ////////////////////////////////////////////////////////////////
    // Parse
    ////////////////////////////////////////////////////////////////

    /// `readType(kit)`
    pub fn read_type(&mut self, kit: IrKitId) -> CResult<IrTypeId> {
        // read tokens into memory
        self.p.read_tokens()?;

        // class header
        let facets = self.read_facets()?;
        let flags = self.p.type_flags()?;
        self.p.consume_expected(token::CLASS)?;
        let name = self.p.consume_id()?;

        // extends
        let mut base = None;
        if self.p.c.ns.ir.kit(kit).name != "sys" || name != "Obj" {
            self.p.consume_expected(token::EXTENDS)?;
            base = self.p.try_type_base()?;
        }

        let t = self.p.c.ns.new_ir_type(kit, flags, name, facets);
        self.p.c.ns.ir.type_mut(t).base = base;

        // slots
        let mut slots_by_name = HashMap::new();
        let mut slots = Vec::new();
        self.p.consume_expected(token::LBRACE)?;
        while self.p.curt != token::RBRACE {
            let slot = self.read_slot(t)?;
            slots.push(slot);
            slots_by_name.insert(self.p.c.ns.ir.slot(slot).name.clone(), SlotRef::Ir(slot));
        }
        self.p.consume_expected(token::RBRACE)?;
        let ty = self.p.c.ns.ir.type_mut(t);
        ty.slots = Some(slots.iter().map(|s| SlotRef::Ir(*s)).collect());
        ty.declared = slots;
        ty.slots_by_name = Some(slots_by_name);

        Ok(t)
    }

    /// `readFacets()`
    fn read_facets(&mut self) -> CResult<Facets> {
        let mut facets = Facets::new();
        while self.p.curt == token::AT {
            self.p.consume();
            let name = self.p.consume_id()?;
            let mut value = Value::TRUE;
            if self.p.curt == token::ASSIGN {
                self.p.consume_expected(token::ASSIGN)?;
                let lit = self.p.literal()?;
                value = self.p.c.ns.literal_to_value(lit)?;
            }
            facets.set(&name, value)?;
        }
        Ok(facets)
    }

    /// `readSlot(parent)`
    fn read_slot(&mut self, parent: IrTypeId) -> CResult<IrSlotId> {
        let facets = self.read_facets()?;
        let flags = self.p.slot_flags()?;
        let ty = self.p.type_()?;
        let name = self.p.consume_id()?;
        if self.p.curt == token::LPAREN {
            self.read_method(parent, flags, name, facets, ty)
        } else {
            self.read_field(parent, flags, name, facets, ty)
        }
    }

    /// `readField(parent, flags, name, facets, type)`
    fn read_field(&mut self, parent: IrTypeId, mut flags: i32, name: String, facets: Facets, ty: TypeRef) -> CResult<IrSlotId> {
        let mut define = None;
        let mut array_init = false;
        if self.p.curt == token::ASSIGN {
            self.p.consume();
            if (flags & DEFINE) != 0 {
                if self.p.curt == token::LBRACE {
                    define = Some(self.p.array_literal(flags, ty)?);
                } else {
                    let lit = self.p.literal()?;
                    // coerce null value into correct type
                    self.p.c.ns.expr_is_null_literal(lit, ty);
                    define = Some(lit);
                }
            } else {
                self.p.array_initializer()?;
                array_init = true;
            }
        }

        // reference property types are implied inline
        if (flags & PROPERTY) != 0 && !self.p.c.ns.t(ty).is_primitive() {
            flags |= INLINE;
        }

        let f = self.p.c.ns.new_ir_field(parent, flags, name, facets, ty)?;
        {
            let field = self.p.c.ns.ir.field_mut(f);
            field.define = define;
            field.array_init = array_init;
        }

        if self.p.curt == token::LBRACE {
            self.p.consume_expected(token::LBRACE)?;
            self.read_field_directives(f)?;
            self.p.consume_expected(token::RBRACE)?;
        }
        Ok(f)
    }

    /// `readFieldDirectives(f)`
    fn read_field_directives(&mut self, f: IrSlotId) -> CResult<()> {
        while self.p.curt == token::DOT {
            self.p.consume();
            let key = self.p.consume_id()?;
            self.p.consume_expected(token::ASSIGN)?;

            if key == "ctorLengthParam" {
                let s = self.p.consume().to_string_checked()?;
                self.p.c.ns.ir.field_mut(f).ctor_length_param = java::parse_int(&s)?;
            } else if key == "ctorLengthArg" {
                let arg = self.literal_or_define()?;
                self.p.c.ns.ir.field_mut(f).ctor_length_arg = Some(arg);
            } else {
                self.p.err(&format!("Unknown field directive: {}", key));
            }
        }
        Ok(())
    }

    /// `readMethod(parent, flags, name, facets, ret)`
    fn read_method(&mut self, parent: IrTypeId, flags: i32, name: String, facets: Facets, ret: TypeRef) -> CResult<IrSlotId> {
        // params
        let mut params = Vec::new();
        self.p.consume_expected(token::LPAREN)?;
        while self.p.curt != token::RPAREN {
            if !params.is_empty() {
                self.p.consume_expected(token::COMMA)?;
            }
            params.push(self.p.type_()?);
        }
        self.p.consume_expected(token::RPAREN)?;

        let m = self.p.c.ns.new_ir_method(parent, flags, name, facets, ret, params)?;

        // native
        if self.p.curt == token::ASSIGN {
            self.p.consume_expected(token::ASSIGN)?;
            let loc = self.p.loc.clone();
            let kit_id = value_to_int(&self.p.consume())?;
            self.p.consume_expected(token::DOUBLE_COLON)?;
            let method_id = value_to_int(&self.p.consume())?;
            self.p.c.ns.ir.method_mut(m).native_id = Some(NativeId::new(Some(loc), kit_id, method_id));
        }

        // code
        if (flags & (ABSTRACT | NATIVE)) != 0 {
            if self.p.curt == token::LBRACE {
                return Err(self.p.err("Abstract and native methods cannot have method bodies").into());
            }
            if (flags & NATIVE) != 0 && self.p.c.ns.ir.method(m).native_id.is_none() {
                return Err(self.p.err("Native method missing native id").into());
            }
        } else {
            if self.p.curt != token::LBRACE {
                return Err(self.p.err("Expected method body").into());
            }
            self.p.consume_expected(token::LBRACE)?;
            self.read_code_directives(m)?;
            let code = self.read_code()?;
            self.p.c.ns.ir.method_mut(m).code = Some(code);
            self.p.consume_expected(token::RBRACE)?;
        }

        Ok(m)
    }

    /// `readCodeDirectives(m)`
    fn read_code_directives(&mut self, m: IrSlotId) -> CResult<()> {
        while self.p.curt == token::DOT {
            self.p.consume();
            let key = self.p.consume_id()?;
            self.p.consume_expected(token::ASSIGN)?;
            let val = self.p.consume().to_string_checked()?;

            if key == "maxLocals" {
                self.p.c.ns.ir.method_mut(m).max_locals = java::parse_int(&val)?;
            } else {
                self.p.err(&format!("Unknown code directive: {}", key));
            }
        }
        Ok(())
    }

    /// `readCode()`
    fn read_code(&mut self) -> CResult<Vec<IrOp>> {
        let mut acc = Vec::new();
        while self.p.curt != token::RBRACE {
            acc.push(self.read_op()?);
        }
        Ok(acc)
    }

    /// `readOp()`
    fn read_op(&mut self) -> CResult<IrOp> {
        let mut op = IrOp::default();

        // index
        op.index = value_to_int(&self.p.consume_expected(token::INT_LITERAL)?)?;
        self.p.consume_expected(token::COLON)?;

        // opcode
        let opcode_name = self.p.consume_id()?;
        op.opcode = SCode::opcode(&opcode_name);
        if op.opcode < 0 {
            return Err(self.p.err(&format!("Unknown opcode '{}'", opcode_name)).into());
        }

        // argument
        if !self.p.cur_is_newline {
            let tok = self.p.consume();
            let mut arg = tok.to_string_checked()?;
            while !self.p.cur_is_newline {
                arg.push_str(&self.p.consume().to_string_checked()?);
            }
            op.arg = Some(arg);
        }

        Ok(op)
    }

    /// `literalOrDefine()`
    fn literal_or_define(&mut self) -> CResult<ExprId> {
        if self.p.curt != token::ID {
            return self.p.literal();
        }

        let loc = self.p.cur_token().loc.clone();
        let mut id = self.p.consume_id()?;
        self.p.consume_expected(token::DOUBLE_COLON)?;
        id.push_str("::");
        id.push_str(&self.p.consume_id()?);
        self.p.consume_expected(token::DOT)?;
        id.push('.');
        id.push_str(&self.p.consume_id()?);
        Ok(self.p.c.ns.new_name(loc, None, id))
    }
}

/// `Token.valueToInt()` (`((Integer)value).intValue()`) with the Java 21 exception a
/// non-`Integer` value raises, as an `Err` (see the module doc).
fn value_to_int(tok: &Token) -> Result<i32, Exception> {
    let class = match &tok.value {
        TokenValue::Int(v) => return Ok(*v),
        TokenValue::None => {
            return Err(Exception::new(
                "java.lang.NullPointerException",
                "Cannot invoke \"java.lang.Integer.intValue()\" because \"this.value\" is null",
            ))
        }
        TokenValue::Long(_) => "java.lang.Long",
        TokenValue::Float(_) => "java.lang.Float",
        TokenValue::Double(_) => "java.lang.Double",
        TokenValue::Str(_) => "java.lang.String",
        TokenValue::Buf(_) => {
            return Err(Exception::new(
                "java.lang.ClassCastException",
                "class sedona.Buf cannot be cast to class java.lang.Integer (sedona.Buf is in unnamed module of loader 'app'; java.lang.Integer is in module java.base of loader 'bootstrap')",
            ))
        }
    };
    Err(Exception::new(
        "java.lang.ClassCastException",
        format!(
            "class {} cannot be cast to class java.lang.Integer ({} and java.lang.Integer are in module java.base of loader 'bootstrap')",
            class, class
        ),
    ))
}
