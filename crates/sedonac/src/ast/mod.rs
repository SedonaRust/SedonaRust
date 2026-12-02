//! Port of package `sedonac.ast`.
//!
//! Every AST node that the Java code references from more than one place (or compares with
//! `==`) lives in an arena of [`Ast`] and is referenced by a typed id: kits, types, slots,
//! parameters, blocks, statements and expressions.  This keeps the Java semantics that the
//! steps depend on:
//!
//! * the same `Expr` object can hang off two parents (`Normalize` moves a field initializer
//!   into `_iInit` while `FieldDef.init` still points at it, and later walks visit it twice);
//! * `Expr.Local.def` / `Expr.Param.def` / `Stmt.Goto.destStmt` point at other nodes;
//! * `expr = expr.walk(visitor)` replaces a child by writing a new id into the parent;
//! * the same `Expr[]` array can be held by two nodes (`FieldDef.ctorArgs` and the
//!   `_iInit` call's `args`): such arrays live in [`Ast::expr_lists`].
//!
//! `AstNode.loc` is the `loc` field of each node; `AstNode.write` / `dump` are in
//! [`ast_writer`].  Nodes that are only ever owned by one parent and never referenced
//! (`FacetDef`, `Stmt.Case`, `DependDef`, `IncludeDef`, `NativeDef`) are plain values inside
//! their owner.
//!
//! `UnresolvedType` is an AST node too, but because it is a `Type` it lives in
//! [`crate::namespace::Namespace::unresolved`] next to the other type arenas.

pub mod ast_visitor;
pub mod ast_writer;
pub mod block;
pub mod depend_def;
pub mod expr;
pub mod facet_def;
pub mod kit_def;
pub mod native_def;
pub mod param_def;
pub mod slot_def;
pub mod stmt;
pub mod type_def;
pub mod unresolved_type;
pub mod var_def;

pub use ast_visitor::{AstVisitor, WALK_TO_EXPRS, WALK_TO_SLOTS, WALK_TO_TYPES};
pub use ast_writer::AstWriter;
pub use block::Block;
pub use depend_def::{DependDef, IncludeDef};
pub use expr::{Expr, ExprKind, LiteralValue, NameExpr};
pub use facet_def::{FacetDef, FacetsNode, FacetsNodeRef};
pub use kit_def::KitDef;
pub use native_def::NativeDef;
pub use param_def::ParamDef;
pub use slot_def::{FieldDef, MethodDef, SlotDef, SlotDefKind};
pub use stmt::{Case, LocalDef, Stmt, StmtKind};
pub use type_def::TypeDef;
pub use unresolved_type::UnresolvedType;
pub use var_def::{ScopeRef, VarRef};

define_id!(
    /// Index into [`Ast::kits`] (`KitDef`).
    KitDefId
);
define_id!(
    /// Index into [`Ast::types`] (`TypeDef`).
    TypeDefId
);
define_id!(
    /// Index into [`Ast::slots`] (`SlotDef`: a `FieldDef` or a `MethodDef`).
    SlotDefId
);
define_id!(
    /// Index into [`Ast::params`] (`ParamDef`).
    ParamDefId
);
define_id!(
    /// Index into [`Ast::blocks`] (`Block`).
    BlockId
);
define_id!(
    /// Index into [`Ast::stmts`] (`Stmt` and its subclasses).
    StmtId
);
define_id!(
    /// Index into [`Ast::exprs`] (`Expr` and its subclasses).
    ExprId
);
define_id!(
    /// Index into [`Ast::expr_lists`]: a Java `Expr[]` array object that more than one
    /// node can hold.  `Normalize.initFieldInstance` passes a field's `ctorArgs` array
    /// itself as the `args` of the `_iInit` call it builds, so `FieldDef.walk` and
    /// `Call.doWalk` write replacements into the same array; `FieldDef.ctor_args` and
    /// `ExprKind::Call::args` are therefore list ids, and sharing the id shares the array.
    ExprListId
);

/// The arenas holding every AST node.  Nodes are never removed; ids stay valid for the
/// life of the compiler.
#[derive(Debug, Default)]
pub struct Ast {
    pub kits: Vec<KitDef>,
    pub types: Vec<TypeDef>,
    pub slots: Vec<SlotDef>,
    pub params: Vec<ParamDef>,
    pub blocks: Vec<Block>,
    pub stmts: Vec<Stmt>,
    pub exprs: Vec<Expr>,
    /// `Expr[]` arrays held by `Call.args` / `FieldDef.ctorArgs` (see [`ExprListId`])
    pub expr_lists: Vec<Vec<ExprId>>,
}

macro_rules! arena_accessors {
    ($field:ident, $id:ident, $ty:ty, $add:ident, $get:ident, $get_mut:ident) => {
        /// Allocate a node and return its id.
        pub fn $add(&mut self, node: $ty) -> $id {
            let id = $id(self.$field.len() as u32);
            self.$field.push(node);
            id
        }

        pub fn $get(&self, id: $id) -> &$ty {
            &self.$field[id.index()]
        }

        pub fn $get_mut(&mut self, id: $id) -> &mut $ty {
            &mut self.$field[id.index()]
        }
    };
}

impl Ast {
    arena_accessors!(kits, KitDefId, KitDef, add_kit, kit, kit_mut);
    arena_accessors!(types, TypeDefId, TypeDef, add_type_def, type_def, type_def_mut);
    arena_accessors!(slots, SlotDefId, SlotDef, add_slot, slot, slot_mut);
    arena_accessors!(params, ParamDefId, ParamDef, add_param, param, param_mut);
    arena_accessors!(blocks, BlockId, Block, add_block, block, block_mut);
    arena_accessors!(stmts, StmtId, Stmt, add_stmt, stmt, stmt_mut);
    arena_accessors!(exprs, ExprId, Expr, add_expr, expr, expr_mut);
    arena_accessors!(expr_lists, ExprListId, Vec<ExprId>, add_expr_list, expr_list, expr_list_mut);

    /// The `FieldDef` part of a slot (a `ClassCastException` for a method).
    pub fn field(&self, id: SlotDefId) -> &FieldDef {
        match &self.slot(id).kind {
            SlotDefKind::Field(f) => f,
            SlotDefKind::Method(_) => crate::namespace::throw("java.lang.ClassCastException", "MethodDef cannot be cast to FieldDef"),
        }
    }

    pub fn field_mut(&mut self, id: SlotDefId) -> &mut FieldDef {
        match &mut self.slot_mut(id).kind {
            SlotDefKind::Field(f) => f,
            SlotDefKind::Method(_) => crate::namespace::throw("java.lang.ClassCastException", "MethodDef cannot be cast to FieldDef"),
        }
    }

    /// The `MethodDef` part of a slot (a `ClassCastException` for a field).
    pub fn method(&self, id: SlotDefId) -> &MethodDef {
        match &self.slot(id).kind {
            SlotDefKind::Method(m) => m,
            SlotDefKind::Field(_) => crate::namespace::throw("java.lang.ClassCastException", "FieldDef cannot be cast to MethodDef"),
        }
    }

    pub fn method_mut(&mut self, id: SlotDefId) -> &mut MethodDef {
        match &mut self.slot_mut(id).kind {
            SlotDefKind::Method(m) => m,
            SlotDefKind::Field(_) => crate::namespace::throw("java.lang.ClassCastException", "FieldDef cannot be cast to MethodDef"),
        }
    }
}
