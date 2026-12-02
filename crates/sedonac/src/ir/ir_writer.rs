//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   14 Mar 07  Brian Frank  Creation
//

//! Port of `sedonac.ir.IrWriter`: writes the `.ir` text of a type (the kit file format).

use super::{IrOp, IrSlotId, IrTypeId};
use crate::ast::expr::{npe, rethrow};
use crate::ast::ExprKind;
use crate::namespace::{throw, type_util, Namespace, SlotRef, TypeRef};
use crate::scode::scode as SCode;
use sedona::util::text_util;
use sedona::value::Bool;
use sedona::{Facets, Value};

/// `IrWriter extends PrintWriter`: collects the text in a `String` (the caller writes it
/// to the zip entry or stdout).  `PrintWriter.print` of `"\n"` writes `\n` on every
/// platform, which is what the kit files contain.
pub struct IrWriter<'a> {
    pub ns: &'a Namespace,
    pub out: String,
    pub indent: i32,
}

impl<'a> IrWriter<'a> {
    pub fn new(ns: &'a Namespace) -> IrWriter<'a> {
        IrWriter { ns, out: String::new(), indent: 0 }
    }

    ////////////////////////////////////////////////////////////////
    // Kit
    ////////////////////////////////////////////////////////////////

    /// `writeType(t)`
    pub fn write_type(&mut self, t: IrTypeId) {
        let ns = self.ns;
        let ty = ns.ir.type_(t);
        self.write_facets(&ty.facets);
        self.w(type_util::type_flags_to_string(ns, TypeRef::Ir(t)));
        self.w("class ").w(&ty.name);
        if let Some(base) = ty.base {
            self.w(" extends ").w_type(base);
        }
        self.nl();
        self.w("{").nl();
        self.indent += 1;
        for slot in &ty.declared {
            self.nl();
            self.write_slot(*slot);
        }
        self.indent -= 1;
        self.nl();
        self.w("}").nl();
    }

    /// `writeSlot(slot)`
    pub fn write_slot(&mut self, s: IrSlotId) {
        if self.ns.ir.slot(s).is_method() {
            self.write_method(s)
        } else {
            self.write_field(s)
        }
    }

    /// `writeFlags(slot)`
    pub fn write_flags(&mut self, s: IrSlotId) {
        self.w(type_util::slot_flags_to_string(self.ns, SlotRef::Ir(s)));
    }

    /// `writeField(field)`
    pub fn write_field(&mut self, s: IrSlotId) {
        let ns = self.ns;
        let slot = ns.ir.slot(s);
        let field = ns.ir.field(s);
        self.write_facets(&slot.facets);
        self.indent();
        self.write_flags(s);
        self.w_type(field.ty);
        self.w(" ").w(&slot.name);
        if ns.s(SlotRef::Ir(s)).is_define() && !ns.t(field.ty).is_log() {
            // field.define.toCodeString(): an NPE for a define without a value (Java 21's
            // helpful message; sedonac.jar has no parameter names, hence `<parameter1>`)
            let define = field.define.unwrap_or_else(|| {
                throw(
                    "java.lang.NullPointerException",
                    "Cannot invoke \"sedonac.ast.Expr$Literal.toCodeString()\" because \"<parameter1>.define\" is null",
                )
            });
            let code = ns.expr_to_code_string(define).unwrap_or_else(|e| rethrow(e));
            self.w(" = ").w(code);
        }
        if field.array_init {
            self.w(" = {...}");
        }
        self.nl();

        if field.ctor_length_param > 0 || field.ctor_length_arg.is_some() {
            self.w("  {").nl();
            if field.ctor_length_param > 0 {
                self.w(format!("    .ctorLengthParam = {}", field.ctor_length_param)).nl();
            }
            if let Some(arg) = field.ctor_length_arg {
                let s = match &ns.ast.expr(arg).kind {
                    ExprKind::Literal { .. } => ns.expr_to_code_string(arg).unwrap_or_else(|e| rethrow(e)),
                    ExprKind::Field { field, .. } => ns.s(*field).qname().to_string(),
                    other => throw("java.lang.ClassCastException", cast_to_field_message(other.class_name())),
                };
                self.w(format!("    .ctorLengthArg = {}", s)).nl();
            }
            self.w("  }").nl();
        }
    }

    /// `writeMethod(method)`
    pub fn write_method(&mut self, s: IrSlotId) {
        let ns = self.ns;
        let slot = ns.ir.slot(s);
        let method = ns.ir.method(s);

        // signature
        self.write_facets(&slot.facets);
        self.indent();
        self.write_flags(s);
        self.w_type(method.ret).w(" ").w(&slot.name).w("(");
        for (i, p) in method.params.iter().enumerate() {
            if i > 0 {
                self.w(",");
            }
            self.w_type(*p);
        }
        self.w(")");

        // native
        if ns.s(SlotRef::Ir(s)).is_native() {
            let id = method.native_id.as_ref().unwrap_or_else(|| {
                throw(
                    "java.lang.NullPointerException",
                    "Cannot invoke \"sedonac.namespace.NativeId.toString()\" because \"<parameter1>.nativeId\" is null",
                )
            });
            self.w(" = ").w(id);
        }

        self.nl();

        // code
        if let Some(code) = &method.code {
            self.indent().w("{").nl();
            self.indent += 1;
            if method.max_locals > 0 {
                self.indent().w(format!(".maxLocals = {}", method.max_locals)).nl();
            }
            for op in code {
                self.write_op(op);
            }
            self.indent -= 1;
            self.indent().w("}").nl();
        }
    }

    /// `writeOp(op)`
    pub fn write_op(&mut self, op: &IrOp) {
        let index = text_util::pad(&format!("{}: ", op.index), 5);
        self.indent().w(index).w(SCode::name(op.opcode));
        if let Some(arg) = &op.arg {
            self.w(" ").w(arg);
        }
        self.nl();
    }

    /// `writeFacets(facets)`
    pub fn write_facets(&mut self, facets: &Facets) -> &mut Self {
        for key in facets.keys() {
            let val = facets.get(&key).unwrap_or_else(|| rethrow(npe()));
            self.indent().w("@").w(&key);
            if !matches!(val, Value::Bool(Bool::True)) {
                let code = val.to_code().unwrap_or_else(|e| rethrow(e));
                self.w("=").w(code);
            }
            self.nl();
        }
        self
    }

    ////////////////////////////////////////////////////////////////
    // IO
    ////////////////////////////////////////////////////////////////

    /// `w(Type)`: the signature without a `const ` prefix.
    pub fn w_type(&mut self, t: TypeRef) -> &mut Self {
        let sig = self.ns.t(t).signature();
        let sig = sig.strip_prefix("const ").unwrap_or(&sig).to_string();
        self.w(sig)
    }

    /// `w(Object)` / `w(int)`
    pub fn w(&mut self, s: impl std::fmt::Display) -> &mut Self {
        use std::fmt::Write;
        let _ = write!(self.out, "{}", s);
        self
    }

    /// `indent()`
    pub fn indent(&mut self) -> &mut Self {
        let spaces = text_util::get_spaces(self.indent * 2);
        self.w(spaces)
    }

    /// `nl()`
    pub fn nl(&mut self) -> &mut Self {
        self.w("\n")
    }
}

/// The `ClassCastException` message of `(Expr.Field)ctorLenArg` for an expression of class
/// `class_name` (all `sedonac.ast` classes live in the unnamed module of the app loader).
fn cast_to_field_message(class_name: &str) -> String {
    format!(
        "class {0} cannot be cast to class sedonac.ast.Expr$Field ({0} and sedonac.ast.Expr$Field are in unnamed module of loader 'app')",
        class_name
    )
}
