//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   4 Mar 07  Brian Frank  Creation
//

//! Port of `sedonac.asm.TypeAsm`.

use super::CodeAsm;
use crate::ast::{expr as E, SlotDefId, SlotDefKind, TypeDefId};
use crate::compiler::Compiler;
use crate::compiler_exception::CResult;
use crate::ir::{IrKitId, IrSlotId, IrTypeId};
use crate::namespace::{throw, type_util, SlotRef, TypeRef};

/// TypeAsm translates an AST TypeDef into an IR IrType.
pub struct TypeAsm<'a> {
    pub c: &'a mut Compiler,
    /// the kit being assembled (`parent.ir`)
    pub kit: IrKitId,
    pub ast: Option<TypeDefId>,
    pub ir: Option<IrTypeId>,
}

impl<'a> TypeAsm<'a> {
    pub fn new(c: &'a mut Compiler, kit: IrKitId) -> TypeAsm<'a> {
        TypeAsm { c, kit, ast: None, ir: None }
    }

    /// `assemble(ast)`
    pub fn assemble(&mut self, ast: TypeDefId) -> CResult<IrTypeId> {
        self.init(ast)?;
        self.asm_slots()?;
        Ok(self.ir.unwrap_or_else(|| crate::namespace::illegal_state()))
    }

    fn init(&mut self, ast: TypeDefId) -> CResult<()> {
        self.ast = Some(ast);
        let ns = &mut self.c.ns;
        let t = ns.ast.type_def(ast);
        let (flags, name, facets, loc, base) = (t.flags, t.name.clone(), t.node.facets().clone(), t.node.loc.clone(), t.base);
        let ir = ns.new_ir_type(self.kit, flags, name, facets);
        let base = type_util::ir(ns, base).map(TypeRef::Ir);
        let it = ns.ir.type_mut(ir);
        it.loc = Some(loc);
        it.base = base;
        self.ir = Some(ir);
        Ok(())
    }

    fn asm_slots(&mut self) -> CResult<()> {
        // don't waste time mapping slots or slotsByName (unless
        // at some point we need a full mapping)
        let ast = self.ast.unwrap_or_else(|| crate::namespace::illegal_state());
        let slots = self.c.ns.ast.slot_defs(ast);
        let mut declared = Vec::with_capacity(slots.len());
        for s in slots {
            declared.push(self.asm_slot(s)?);
        }
        let ir = self.ir.unwrap_or_else(|| crate::namespace::illegal_state());
        self.c.ns.ir.type_mut(ir).declared = declared;
        Ok(())
    }

    fn asm_slot(&mut self, ast: SlotDefId) -> CResult<IrSlotId> {
        if matches!(self.c.ns.ast.slot(ast).kind, SlotDefKind::Method(_)) {
            self.asm_method(ast)
        } else {
            self.asm_field(ast)
        }
    }

    fn asm_field(&mut self, ast: SlotDefId) -> CResult<IrSlotId> {
        let ir = self.ir.unwrap_or_else(|| crate::namespace::illegal_state());
        let ns = &mut self.c.ns;
        let s = ns.ast.slot(ast);
        let fd = ns.ast.field(ast);
        let (flags, name, facets) = (s.flags, s.name.clone(), s.node.facets().clone());
        let (ty, init, ctor_args, ctor_length_param) = (fd.ty, fd.init, fd.ctor_args, fd.ctor_length_param);
        let is_define = (flags & crate::namespace::slot::DEFINE) != 0;

        let f = ns.new_ir_field(ir, flags, name, facets, ty)?;
        let array_init = init.is_some_and(|i| ns.ast.expr(i).id == E::INIT_ARRAY);
        let mut define = None;
        if is_define {
            // (Expr.Literal)ast.init
            if let Some(i) = init {
                if !ns.ast.expr(i).is_literal() {
                    throw(
                        "java.lang.ClassCastException",
                        format!("{} cannot be cast to sedonac.ast.Expr$Literal", ns.ast.expr(i).kind.class_name()),
                    );
                }
            }
            define = init;
        }

        // if this field calls a constructor which sizes a an
        // array inside the field's type, then store that size
        let mut ctor_length_arg = None;
        if let Some(args) = ctor_args {
            let args = ns.ast.expr_list(args).clone();
            if !args.is_empty() {
                if let Some(unsized_field) = type_util::get_unsized_array_field(ns, ty) {
                    let p = ns.s(unsized_field).ctor_length_param();
                    let idx = p - 1;
                    match usize::try_from(idx).ok().and_then(|i| args.get(i)) {
                        Some(a) => ctor_length_arg = Some(*a),
                        None => throw("java.lang.ArrayIndexOutOfBoundsException", idx),
                    }
                }
            }
        }

        let field = ns.ir.field_mut(f);
        field.array_init = array_init;
        field.ctor_length_param = ctor_length_param;
        field.define = define;
        field.ctor_length_arg = ctor_length_arg;
        Ok(f)
    }

    fn asm_method(&mut self, ast: SlotDefId) -> CResult<IrSlotId> {
        let ir = self.ir.unwrap_or_else(|| crate::namespace::illegal_state());
        let ns = &mut self.c.ns;
        let s = ns.ast.slot(ast);
        let (flags, name, facets) = (s.flags, s.name.clone(), s.node.facets().clone());
        let md = ns.ast.method(ast);
        let (ret, max_locals, native_id, code) = (md.ret, md.max_locals, md.native_id.clone(), md.code);
        let params = ns.s(SlotRef::Def(ast)).param_types();

        let m = ns.new_ir_method(ir, flags, name, facets, ret, params)?;
        {
            let im = ns.ir.method_mut(m);
            im.max_locals = max_locals;
            im.native_id = native_id;
        }
        if let Some(code) = code {
            let self_ = TypeRef::Def(self.ast.unwrap_or_else(|| crate::namespace::illegal_state()));
            let ops = CodeAsm::new(&mut *self.c, self_).assemble(code)?;
            let max_stack = self.c.ns.block_max_stack(code);
            let im = self.c.ns.ir.method_mut(m);
            im.code = Some(ops);
            im.max_stack = max_stack;
        }
        Ok(m)
    }
}
