//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   16 Aug 06  Brian Frank  Creation
//

//! Port of `sedonac.ast.Expr` and its nested subclasses.
//!
//! An [`Expr`] is the common part (`loc`, `id`, `type`, `leave`) plus an [`ExprKind`]
//! holding the subclass fields.  `id` stays a mutable `i32` like the original (steps
//! rewrite it, e.g. a `Call` becomes `PROP_SET`); the kind says which Java class the node
//! is.  Constructors that need the namespace (to look up types) are `Namespace::new_*`.
//!
//! `instanceof Expr.Name` is true for `Name`, `Param`, `Local`, `Field` and `Call`; use
//! [`ExprKind::name_expr`].  `instanceof Expr.NameDef` is `Param` / `Local`
//! ([`ExprKind::def`]).

use super::{ExprId, ExprListId, ParamDefId, Stmt, StmtId, StmtKind};
use crate::location::Location;
use crate::namespace::{throw, Namespace, SlotRef, TypeRef};
use crate::parser::token::Token;
use super::var_def::VarRef;
use sedona::util::Exception;
use sedona::{Buf, Value};

pub const TRUE_LITERAL: i32 = 1; // Literal
pub const FALSE_LITERAL: i32 = 2;
pub const INT_LITERAL: i32 = 3;
pub const LONG_LITERAL: i32 = 4;
pub const FLOAT_LITERAL: i32 = 5;
pub const DOUBLE_LITERAL: i32 = 6;
pub const TIME_LITERAL: i32 = 7;
pub const NULL_LITERAL: i32 = 8;
pub const STR_LITERAL: i32 = 9;
pub const BUF_LITERAL: i32 = 10;
pub const TYPE_LITERAL: i32 = 11;
pub const SLOT_LITERAL: i32 = 12;
pub const ARRAY_LITERAL: i32 = 13;
pub const SIZE_OF: i32 = 14;
pub const SLOT_ID_LITERAL: i32 = 15;
pub const NEGATE: i32 = 20; // Unary
pub const COND_NOT: i32 = 21;
pub const BIT_NOT: i32 = 22;
pub const PRE_INCR: i32 = 23;
pub const PRE_DECR: i32 = 24;
pub const POST_INCR: i32 = 25;
pub const POST_DECR: i32 = 26;
pub const COND_OR: i32 = 27; // Cond
pub const COND_AND: i32 = 28;
pub const EQ: i32 = 29; // Binary
pub const NOT_EQ: i32 = 30;
pub const GT: i32 = 31;
pub const GT_EQ: i32 = 32;
pub const LT: i32 = 33;
pub const LT_EQ: i32 = 34;
pub const BIT_OR: i32 = 35;
pub const BIT_XOR: i32 = 36;
pub const BIT_AND: i32 = 37;
pub const LSHIFT: i32 = 38;
pub const RSHIFT: i32 = 39;
pub const MUL: i32 = 40;
pub const DIV: i32 = 41;
pub const MOD: i32 = 42;
pub const ADD: i32 = 43;
pub const SUB: i32 = 44;
pub const ASSIGN: i32 = 45;
pub const ASSIGN_ADD: i32 = 46;
pub const ASSIGN_SUB: i32 = 47;
pub const ASSIGN_MUL: i32 = 48;
pub const ASSIGN_DIV: i32 = 49;
pub const ASSIGN_MOD: i32 = 50;
pub const ASSIGN_BIT_OR: i32 = 51;
pub const ASSIGN_BIT_XOR: i32 = 52;
pub const ASSIGN_BIT_AND: i32 = 53;
pub const ASSIGN_LSHIFT: i32 = 54;
pub const ASSIGN_RSHIFT: i32 = 55;
pub const ELVIS: i32 = 56;
pub const TERNARY: i32 = 57; // Ternary
pub const NAME: i32 = 58; // Name
pub const PARAM: i32 = 59; // Param
pub const LOCAL: i32 = 60; // Local
pub const THIS: i32 = 61; // This
pub const SUPER: i32 = 62; // Super
pub const FIELD: i32 = 63; // Field
pub const INDEX: i32 = 64; // Index
pub const CALL: i32 = 65; // Call
pub const CAST: i32 = 66; // Cast
pub const INIT_ARRAY: i32 = 67; // InitArray
pub const INIT_VIRT: i32 = 68; // InitVirt
pub const INIT_COMP: i32 = 69; // InitComp
pub const STATIC_TYPE: i32 = 70; // StaticType
pub const PROP_SET: i32 = 71; // Call
pub const INTERPOLATION: i32 = 72; // Interpolation
pub const NEW: i32 = 73; // New
pub const DELETE: i32 = 74; // Delete
pub const PROP_ASSIGN: i32 = 75; // Property assignment :=

/// `Expr.Literal.value`: `Boolean`, `Integer`, `Long`, `Float`, `Double`, `String`, `Buf`,
/// `Type`, `Slot`, `Object[]` (array literals), an `Expr` (the slot literal held by a
/// `SLOT_ID_LITERAL`), or null.
#[derive(Debug, Clone)]
pub enum LiteralValue {
    Null,
    Bool(bool),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    Str(String),
    Buf(Buf),
    Type(TypeRef),
    Slot(SlotRef),
    Array(Vec<LiteralValue>),
    Expr(ExprId),
}

impl LiteralValue {
    /// `value.getClass().getName()` (for `ClassCastException` messages).
    pub fn java_class_name(&self) -> &'static str {
        match self {
            LiteralValue::Null => "null",
            LiteralValue::Bool(_) => "java.lang.Boolean",
            LiteralValue::Int(_) => "java.lang.Integer",
            LiteralValue::Long(_) => "java.lang.Long",
            LiteralValue::Float(_) => "java.lang.Float",
            LiteralValue::Double(_) => "java.lang.Double",
            LiteralValue::Str(_) => "java.lang.String",
            LiteralValue::Buf(_) => "sedona.Buf",
            LiteralValue::Type(_) => "sedonac.namespace.Type",
            LiteralValue::Slot(_) => "sedonac.namespace.Slot",
            LiteralValue::Array(_) => "[Ljava.lang.Object;",
            LiteralValue::Expr(_) => "sedonac.ast.Expr",
        }
    }

    /// `value instanceof Number`: only `Integer`, `Long`, `Float`, `Double`.
    pub fn as_number(&self) -> Option<JavaNumber> {
        match *self {
            LiteralValue::Int(v) => Some(JavaNumber::Int(v)),
            LiteralValue::Long(v) => Some(JavaNumber::Long(v)),
            LiteralValue::Float(v) => Some(JavaNumber::Float(v)),
            LiteralValue::Double(v) => Some(JavaNumber::Double(v)),
            _ => None,
        }
    }

    /// `Object.equals` of two array-literal elements, as `Arrays.equals(Object[], Object[])`
    /// applies it (`ConstPool.IrArray.equals`): `Integer` / `Long` / `String` / `Boolean` by
    /// value, `Float` / `Double` by `floatToIntBits` / `doubleToLongBits` (one NaN, `-0.0 !=
    /// 0.0`), `Buf` by `Buf.equals`, `Type` / `Slot` / `Expr` by identity (none of the
    /// implementations an array literal can hold overrides `equals`), nested arrays by
    /// identity, which inline values cannot have: two nested arrays are never equal.
    pub fn java_equals(&self, other: &LiteralValue) -> bool {
        use LiteralValue as L;
        match (self, other) {
            (L::Null, L::Null) => true,
            (L::Bool(a), L::Bool(b)) => a == b,
            (L::Int(a), L::Int(b)) => a == b,
            (L::Long(a), L::Long(b)) => a == b,
            (L::Float(a), L::Float(b)) => float_to_int_bits(*a) == float_to_int_bits(*b),
            (L::Double(a), L::Double(b)) => double_to_long_bits(*a) == double_to_long_bits(*b),
            (L::Str(a), L::Str(b)) => a == b,
            (L::Buf(a), L::Buf(b)) => a == b,
            (L::Type(a), L::Type(b)) => a == b,
            (L::Slot(a), L::Slot(b)) => a == b,
            (L::Expr(a), L::Expr(b)) => a == b,
            _ => false,
        }
    }
}

/// `Float.floatToIntBits`: every NaN maps to `0x7fc00000`.
pub fn float_to_int_bits(f: f32) -> u32 {
    if f.is_nan() {
        0x7fc0_0000
    } else {
        f.to_bits()
    }
}

/// `Double.doubleToLongBits`: every NaN maps to `0x7ff8000000000000`.
pub fn double_to_long_bits(d: f64) -> u64 {
    if d.is_nan() {
        0x7ff8_0000_0000_0000
    } else {
        d.to_bits()
    }
}

/// A `java.lang.Number` held by a literal, with the `Number` conversions `ConstFolding`
/// uses (Java narrowing: `as` in Rust matches it, including NaN -> 0 and saturation for
/// float -> int / long).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum JavaNumber {
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
}

impl JavaNumber {
    /// `Number.intValue()`
    pub fn int_value(self) -> i32 {
        match self {
            JavaNumber::Int(v) => v,
            JavaNumber::Long(v) => v as i32,
            JavaNumber::Float(v) => v as i32,
            JavaNumber::Double(v) => v as i32,
        }
    }

    /// `Number.longValue()`
    pub fn long_value(self) -> i64 {
        match self {
            JavaNumber::Int(v) => v as i64,
            JavaNumber::Long(v) => v,
            JavaNumber::Float(v) => v as i64,
            JavaNumber::Double(v) => v as i64,
        }
    }

    /// `Number.floatValue()`
    pub fn float_value(self) -> f32 {
        match self {
            JavaNumber::Int(v) => v as f32,
            JavaNumber::Long(v) => v as f32,
            JavaNumber::Float(v) => v,
            JavaNumber::Double(v) => v as f32,
        }
    }

    /// `Number.doubleValue()`
    pub fn double_value(self) -> f64 {
        match self {
            JavaNumber::Int(v) => v as f64,
            JavaNumber::Long(v) => v as f64,
            JavaNumber::Float(v) => v as f64,
            JavaNumber::Double(v) => v,
        }
    }
}

/// `new NullPointerException()`
pub fn npe() -> Exception {
    Exception::bare("java.lang.NullPointerException")
}

/// Turn a Java exception into the panic that stands for it where no Java code catches it
/// (see DESIGN.md §2).
#[track_caller]
pub fn rethrow(e: Exception) -> ! {
    panic!("{}", e.to_java_string())
}

/// The fields of `Expr.Name`, shared by its subclasses `Param`, `Local`, `Field` and
/// `Call`.
#[derive(Debug, Clone)]
pub struct NameExpr {
    pub target: Option<ExprId>,
    pub name: String,
    /// is the ?. safe navigation operator
    pub safe_nav: bool,
}

/// The subclass of an [`Expr`] and its fields.
#[derive(Debug, Clone)]
pub enum ExprKind {
    /// `Expr.Literal`
    Literal { value: LiteralValue },
    /// `Expr.Unary`
    Unary { op: Token, operand: ExprId },
    /// `Expr.Binary`
    Binary { op: Token, lhs: ExprId, rhs: ExprId },
    /// `Expr.Cond` (`||`, `&&`)
    Cond { op: Token, operands: Vec<ExprId> },
    /// `Expr.Ternary`
    Ternary { cond: ExprId, true_expr: ExprId, false_expr: ExprId },
    /// `Expr.Name` (unresolved identifier)
    Name(NameExpr),
    /// `Expr.Param`
    Param { name: NameExpr, def: ParamDefId },
    /// `Expr.Local`: `def` is a `Stmt.LocalDef`
    Local { name: NameExpr, def: StmtId },
    /// `Expr.This`
    This,
    /// `Expr.Super`
    Super,
    /// `Expr.Field`: `field` is a `Field` slot
    Field { name: NameExpr, field: SlotRef },
    /// `Expr.Index`
    Index { target: ExprId, index: ExprId },
    /// `Expr.Call` (`CALL` or `PROP_SET`): `method` is the resolved method; `args` is the
    /// `Expr[]` array object, which may be a field's `ctorArgs` (see [`ExprListId`])
    Call { name: NameExpr, args: ExprListId, method: Option<SlotRef> },
    /// `Expr.Cast`: the target type is `Expr.type`
    Cast { target: ExprId },
    /// `Expr.InitArray`: `field` pushes the field address, `length` the length
    InitArray { field: Option<ExprId>, length: Option<ExprId> },
    /// `Expr.InitVirt`
    InitVirt,
    /// `Expr.InitComp`
    InitComp,
    /// `Expr.StaticType`: the type is `Expr.type`
    StaticType,
    /// `Expr.Interpolation`
    Interpolation {
        /// arbitrary expressions or string literals
        parts: Vec<ExprId>,
        /// methods for printXXX for each part
        print_methods: Option<Vec<Option<SlotRef>>>,
        /// true if we've checked this is arg to OutStream.print
        call_ok: bool,
    },
    /// `Expr.New`
    New { of: TypeRef, array_length: Option<ExprId> },
    /// `Expr.Delete`
    Delete { target: ExprId },
}

impl ExprKind {
    /// `this instanceof Expr.Name`: the name fields of `Name`, `Param`, `Local`, `Field`,
    /// `Call`.
    pub fn name_expr(&self) -> Option<&NameExpr> {
        match self {
            ExprKind::Name(n)
            | ExprKind::Param { name: n, .. }
            | ExprKind::Local { name: n, .. }
            | ExprKind::Field { name: n, .. }
            | ExprKind::Call { name: n, .. } => Some(n),
            _ => None,
        }
    }

    pub fn name_expr_mut(&mut self) -> Option<&mut NameExpr> {
        match self {
            ExprKind::Name(n)
            | ExprKind::Param { name: n, .. }
            | ExprKind::Local { name: n, .. }
            | ExprKind::Field { name: n, .. }
            | ExprKind::Call { name: n, .. } => Some(n),
            _ => None,
        }
    }

    /// `this instanceof Expr.NameDef`: `NameDef.def()` of a `Param` or `Local`.
    pub fn def(&self) -> Option<VarRef> {
        match self {
            ExprKind::Param { def, .. } => Some(VarRef::Param(*def)),
            ExprKind::Local { def, .. } => Some(VarRef::Local(*def)),
            _ => None,
        }
    }

    /// The Java simple class name (`getClass().getName()` without the package), for
    /// messages that print it.
    pub fn class_name(&self) -> &'static str {
        match self {
            ExprKind::Literal { .. } => "sedonac.ast.Expr$Literal",
            ExprKind::Unary { .. } => "sedonac.ast.Expr$Unary",
            ExprKind::Binary { .. } => "sedonac.ast.Expr$Binary",
            ExprKind::Cond { .. } => "sedonac.ast.Expr$Cond",
            ExprKind::Ternary { .. } => "sedonac.ast.Expr$Ternary",
            ExprKind::Name(_) => "sedonac.ast.Expr$Name",
            ExprKind::Param { .. } => "sedonac.ast.Expr$Param",
            ExprKind::Local { .. } => "sedonac.ast.Expr$Local",
            ExprKind::This => "sedonac.ast.Expr$This",
            ExprKind::Super => "sedonac.ast.Expr$Super",
            ExprKind::Field { .. } => "sedonac.ast.Expr$Field",
            ExprKind::Index { .. } => "sedonac.ast.Expr$Index",
            ExprKind::Call { .. } => "sedonac.ast.Expr$Call",
            ExprKind::Cast { .. } => "sedonac.ast.Expr$Cast",
            ExprKind::InitArray { .. } => "sedonac.ast.Expr$InitArray",
            ExprKind::InitVirt => "sedonac.ast.Expr$InitVirt",
            ExprKind::InitComp => "sedonac.ast.Expr$InitComp",
            ExprKind::StaticType => "sedonac.ast.Expr$StaticType",
            ExprKind::Interpolation { .. } => "sedonac.ast.Expr$Interpolation",
            ExprKind::New { .. } => "sedonac.ast.Expr$New",
            ExprKind::Delete { .. } => "sedonac.ast.Expr$Delete",
        }
    }
}

/// `sedonac.ast.Expr`
#[derive(Debug, Clone)]
pub struct Expr {
    pub loc: Location,
    pub id: i32,
    /// `Expr.type`; null until resolved for most kinds.
    pub ty: Option<TypeRef>,
    pub leave: bool,
    pub kind: ExprKind,
}

impl Expr {
    /// `Expr(Location loc, int id)` with the subclass fields.
    pub fn new(loc: Location, id: i32, kind: ExprKind) -> Expr {
        Expr { loc, id, ty: None, leave: true, kind }
    }

    /// `isAssign()`: a `Binary` whose operator is an assignment.
    pub fn is_assign(&self) -> bool {
        match &self.kind {
            ExprKind::Binary { op, .. } => op.is_assign(),
            _ => false,
        }
    }

    /// `isIncrDecr()`
    pub fn is_incr_decr(&self) -> bool {
        matches!(self.kind, ExprKind::Unary { .. }) && (self.is_incr() || self.is_decr())
    }

    /// `Unary.isIncr()`
    pub fn is_incr(&self) -> bool {
        self.id == PRE_INCR || self.id == POST_INCR
    }

    /// `Unary.isDecr()`
    pub fn is_decr(&self) -> bool {
        self.id == PRE_DECR || self.id == POST_DECR
    }

    /// `Unary.isPrefix()`
    pub fn is_prefix(&self) -> bool {
        self.id == PRE_INCR || self.id == PRE_DECR
    }

    /// `Unary.isPostfix()`
    pub fn is_postfix(&self) -> bool {
        self.id == POST_INCR || self.id == POST_DECR
    }

    /// `isStmt()`: can this expression stand as a statement.
    pub fn is_stmt(&self) -> bool {
        matches!(
            self.id,
            PRE_INCR
                | PRE_DECR
                | POST_INCR
                | POST_DECR
                | ASSIGN
                | ASSIGN_ADD
                | ASSIGN_SUB
                | ASSIGN_MUL
                | ASSIGN_DIV
                | ASSIGN_MOD
                | ASSIGN_BIT_AND
                | ASSIGN_BIT_OR
                | ASSIGN_BIT_XOR
                | ASSIGN_LSHIFT
                | ASSIGN_RSHIFT
                | PROP_ASSIGN
                | CALL
                | INIT_ARRAY
                | INIT_VIRT
                | INIT_COMP
                | DELETE
        )
    }

    /// `isLiteral()`: is this an `Expr.Literal`.
    pub fn is_literal(&self) -> bool {
        matches!(self.kind, ExprKind::Literal { .. })
    }

    /// The literal value (panics with `ClassCastException` if not a literal).
    pub fn literal_value(&self) -> &LiteralValue {
        self.try_literal_value().unwrap_or_else(|e| rethrow(e))
    }

    /// `(Expr.Literal)this` then `.value`, as a Java exception instead of a panic (for
    /// code inside a Java `catch (Exception)`, e.g. `ConstFolding.expr`).
    pub fn try_literal_value(&self) -> Result<&LiteralValue, Exception> {
        match &self.kind {
            ExprKind::Literal { value } => Ok(value),
            other => Err(Exception::new(
                "java.lang.ClassCastException",
                format!("{} cannot be cast to sedonac.ast.Expr$Literal", other.class_name()),
            )),
        }
    }

    fn cast_err(&self, to: &str) -> Exception {
        let from = match self.try_literal_value() {
            Ok(v) => v.java_class_name(),
            Err(e) => return e,
        };
        Exception::new("java.lang.ClassCastException", format!("{} cannot be cast to {}", from, to))
    }

    /// `Literal.asInt()`
    pub fn as_int(&self) -> i32 {
        self.try_as_int().unwrap_or_else(|e| rethrow(e))
    }

    /// `Literal.asInt()` as a `Result` (`ClassCastException` / `NullPointerException`).
    pub fn try_as_int(&self) -> Result<i32, Exception> {
        match self.try_literal_value()? {
            LiteralValue::Int(v) => Ok(*v),
            LiteralValue::Null => Err(npe()),
            _ => Err(self.cast_err("java.lang.Integer")),
        }
    }

    /// `Literal.asLong()`
    pub fn as_long(&self) -> i64 {
        self.try_as_long().unwrap_or_else(|e| rethrow(e))
    }

    pub fn try_as_long(&self) -> Result<i64, Exception> {
        match self.try_literal_value()? {
            LiteralValue::Long(v) => Ok(*v),
            LiteralValue::Null => Err(npe()),
            _ => Err(self.cast_err("java.lang.Long")),
        }
    }

    /// `Literal.asFloat()`
    pub fn as_float(&self) -> f32 {
        self.try_as_float().unwrap_or_else(|e| rethrow(e))
    }

    pub fn try_as_float(&self) -> Result<f32, Exception> {
        match self.try_literal_value()? {
            LiteralValue::Float(v) => Ok(*v),
            LiteralValue::Null => Err(npe()),
            _ => Err(self.cast_err("java.lang.Float")),
        }
    }

    /// `Literal.asDouble()`
    pub fn as_double(&self) -> f64 {
        self.try_as_double().unwrap_or_else(|e| rethrow(e))
    }

    pub fn try_as_double(&self) -> Result<f64, Exception> {
        match self.try_literal_value()? {
            LiteralValue::Double(v) => Ok(*v),
            LiteralValue::Null => Err(npe()),
            _ => Err(self.cast_err("java.lang.Double")),
        }
    }

    /// `Literal.asString()` (null for a null value)
    pub fn as_string(&self) -> Option<&str> {
        self.try_as_string().unwrap_or_else(|e| rethrow(e))
    }

    pub fn try_as_string(&self) -> Result<Option<&str>, Exception> {
        match self.try_literal_value()? {
            LiteralValue::Str(v) => Ok(Some(v)),
            LiteralValue::Null => Ok(None),
            _ => Err(self.cast_err("java.lang.String")),
        }
    }

    /// `(Number)((Expr.Literal)this).value`: `ConstFolding`'s cast.  `ClassCastException`
    /// for every value that is not an `Integer` / `Long` / `Float` / `Double`
    /// (`Boolean`, `String`, `Buf`, `Type`, `Slot`, `Object[]`, `Expr`); a null value casts
    /// fine in Java and fails on first use, so it is a `NullPointerException` here.
    pub fn try_as_number(&self) -> Result<JavaNumber, Exception> {
        let v = self.try_literal_value()?;
        match v.as_number() {
            Some(n) => Ok(n),
            None if matches!(v, LiteralValue::Null) => Err(npe()),
            None => Err(self.cast_err("java.lang.Number")),
        }
    }

    /// `Literal.asBuf()`
    pub fn as_buf(&self) -> &Buf {
        match self.literal_value() {
            LiteralValue::Buf(v) => v,
            _ => rethrow(self.cast_err("sedona.Buf")),
        }
    }

    /// `Literal.asType()`
    pub fn as_type(&self) -> TypeRef {
        match self.literal_value() {
            LiteralValue::Type(v) => *v,
            _ => rethrow(self.cast_err("sedonac.namespace.Type")),
        }
    }

    /// `Literal.asSlot()`
    pub fn as_slot(&self) -> SlotRef {
        match self.literal_value() {
            LiteralValue::Slot(v) => *v,
            _ => rethrow(self.cast_err("sedonac.namespace.Slot")),
        }
    }

    /// `Literal.asArray()`
    pub fn as_array(&self) -> &[LiteralValue] {
        match self.literal_value() {
            LiteralValue::Array(v) => v,
            _ => rethrow(self.cast_err("[Ljava.lang.Object;")),
        }
    }

    /// `Literal.isZero()`
    pub fn is_zero(&self) -> bool {
        self.try_is_zero().unwrap_or_else(|e| rethrow(e))
    }

    /// `Literal.isZero()` as a `Result`.
    pub fn try_is_zero(&self) -> Result<bool, Exception> {
        Ok(match self.id {
            INT_LITERAL => self.try_as_int()? == 0,
            LONG_LITERAL => self.try_as_long()? == 0,
            FLOAT_LITERAL => self.try_as_float()? == 0.0,
            DOUBLE_LITERAL => self.try_as_double()? == 0.0,
            TIME_LITERAL => self.try_as_long()? == 0,
            _ => false,
        })
    }
}

////////////////////////////////////////////////////////////////
// Constructors and methods needing the namespace
////////////////////////////////////////////////////////////////

impl Namespace {
    /// `new Expr.Literal(loc, ns, id, value)`: the type follows from the id.
    pub fn new_literal(&mut self, loc: Location, id: i32, value: LiteralValue) -> ExprId {
        let ty = match id {
            TRUE_LITERAL | FALSE_LITERAL => self.bool_type,
            INT_LITERAL => self.int_type,
            LONG_LITERAL => self.long_type,
            FLOAT_LITERAL => self.float_type,
            DOUBLE_LITERAL => self.double_type,
            TIME_LITERAL => self.long_type,
            STR_LITERAL => self.str_type,
            BUF_LITERAL => self.buf_type,
            TYPE_LITERAL => self.type_type,
            SLOT_LITERAL => self.slot_type,
            NULL_LITERAL => self.obj_type,
            SIZE_OF => self.int_type,
            _ => throw("java.lang.IllegalStateException", "null"),
        };
        self.new_literal_typed(loc, id, ty, value)
    }

    /// `new Expr.Literal(loc, id, type, value)`
    pub fn new_literal_typed(&mut self, loc: Location, id: i32, ty: TypeRef, value: LiteralValue) -> ExprId {
        let mut e = Expr::new(loc, id, ExprKind::Literal { value });
        e.ty = Some(ty);
        self.ast.add_expr(e)
    }

    /// `new Expr.Unary(loc, op, operand, postfix)`
    pub fn new_unary(&mut self, loc: Location, op: Token, operand: ExprId, postfix: bool) -> ExprId {
        let id = op.to_unary_expr_id(postfix);
        self.ast.add_expr(Expr::new(loc, id, ExprKind::Unary { op, operand }))
    }

    /// `new Expr.Binary(loc, op, lhs, rhs)`: the type is the left side's type.
    pub fn new_binary(&mut self, loc: Location, op: Token, lhs: ExprId, rhs: ExprId) -> ExprId {
        let id = op.to_binary_expr_id();
        let mut e = Expr::new(loc, id, ExprKind::Binary { op, lhs, rhs });
        e.ty = self.ast.expr(lhs).ty;
        self.ast.add_expr(e)
    }

    /// `new Expr.Cond(loc, id, op, first)`
    pub fn new_cond(&mut self, loc: Location, id: i32, op: Token, first: ExprId) -> ExprId {
        self.ast.add_expr(Expr::new(loc, id, ExprKind::Cond { op, operands: vec![first] }))
    }

    /// `new Expr.Ternary(loc)` with its three fields.
    pub fn new_ternary(&mut self, loc: Location, cond: ExprId, true_expr: ExprId, false_expr: ExprId) -> ExprId {
        self.ast.add_expr(Expr::new(loc, TERNARY, ExprKind::Ternary { cond, true_expr, false_expr }))
    }

    /// `new Expr.Name(loc, target, name)`
    pub fn new_name(&mut self, loc: Location, target: Option<ExprId>, name: impl Into<String>) -> ExprId {
        let name = NameExpr { target, name: name.into(), safe_nav: false };
        self.ast.add_expr(Expr::new(loc, NAME, ExprKind::Name(name)))
    }

    /// `new Expr.Param(loc, name, def)`
    pub fn new_param_expr(&mut self, loc: Location, name: impl Into<String>, def: ParamDefId) -> ExprId {
        let ty = self.ast.param(def).ty;
        let name = NameExpr { target: None, name: name.into(), safe_nav: false };
        let mut e = Expr::new(loc, PARAM, ExprKind::Param { name, def });
        e.ty = Some(ty);
        self.ast.add_expr(e)
    }

    /// `new Expr.Local(loc, def)`: `def` must be a `Stmt.LocalDef`.
    pub fn new_local_expr(&mut self, loc: Location, def: StmtId) -> ExprId {
        let (name, ty) = {
            let l = self.ast.local_def(def);
            (l.name.clone(), l.ty)
        };
        let name = NameExpr { target: None, name, safe_nav: false };
        let mut e = Expr::new(loc, LOCAL, ExprKind::Local { name, def });
        e.ty = Some(ty);
        self.ast.add_expr(e)
    }

    /// `new Expr.This(loc)`
    pub fn new_this(&mut self, loc: Location) -> ExprId {
        self.ast.add_expr(Expr::new(loc, THIS, ExprKind::This))
    }

    /// `new Expr.Super(loc)`
    pub fn new_super(&mut self, loc: Location) -> ExprId {
        self.ast.add_expr(Expr::new(loc, SUPER, ExprKind::Super))
    }

    /// `new Expr.Field(loc, target, field, safeNav)`
    pub fn new_field_expr(&mut self, loc: Location, target: Option<ExprId>, field: SlotRef, safe_nav: bool) -> ExprId {
        let name = NameExpr { target, name: self.s(field).name().to_string(), safe_nav };
        let ty = self.s(field).type_();
        let mut e = Expr::new(loc, FIELD, ExprKind::Field { name, field });
        e.ty = Some(ty);
        self.ast.add_expr(e)
    }

    /// `new Expr.Index(loc, target, index)`
    pub fn new_index(&mut self, loc: Location, target: ExprId, index: ExprId) -> ExprId {
        self.ast.add_expr(Expr::new(loc, INDEX, ExprKind::Index { target, index }))
    }

    /// `new Expr.Call(loc, target, String name, args)`: an unresolved call.
    pub fn new_call_named(&mut self, loc: Location, target: Option<ExprId>, name: impl Into<String>, args: Vec<ExprId>) -> ExprId {
        let name = NameExpr { target, name: name.into(), safe_nav: false };
        let args = self.ast.add_expr_list(args);
        self.ast.add_expr(Expr::new(loc, CALL, ExprKind::Call { name, args, method: None }))
    }

    /// `new Expr.Call(loc, target, Method method, args)`
    pub fn new_call(&mut self, loc: Location, target: Option<ExprId>, method: SlotRef, args: Vec<ExprId>) -> ExprId {
        self.new_call_with_id(loc, CALL, target, method, args)
    }

    /// `new Expr.Call(loc, id, target, method, args)`: the type is the return type.
    pub fn new_call_with_id(&mut self, loc: Location, id: i32, target: Option<ExprId>, method: SlotRef, args: Vec<ExprId>) -> ExprId {
        let args = self.ast.add_expr_list(args);
        self.new_call_with_list(loc, id, target, method, args)
    }

    /// `new Expr.Call(loc, id, target, method, args)` with an existing `Expr[]` array
    /// (`Normalize.initFieldInstance` passes the field's `ctorArgs` list itself).
    pub fn new_call_with_list(&mut self, loc: Location, id: i32, target: Option<ExprId>, method: SlotRef, args: ExprListId) -> ExprId {
        let name = NameExpr { target, name: self.s(method).name().to_string(), safe_nav: false };
        let ty = self.s(method).return_type();
        let mut e = Expr::new(loc, id, ExprKind::Call { name, args, method: Some(method) });
        e.ty = Some(ty);
        self.ast.add_expr(e)
    }

    /// `new Expr.Cast(loc, type, target)`
    pub fn new_cast(&mut self, loc: Location, ty: TypeRef, target: ExprId) -> ExprId {
        let mut e = Expr::new(loc, CAST, ExprKind::Cast { target });
        e.ty = Some(ty);
        self.ast.add_expr(e)
    }

    /// `new Expr.InitArray(loc)`
    pub fn new_init_array(&mut self, loc: Location) -> ExprId {
        self.ast.add_expr(Expr::new(loc, INIT_ARRAY, ExprKind::InitArray { field: None, length: None }))
    }

    /// `new Expr.InitVirt(loc, type)`
    pub fn new_init_virt(&mut self, loc: Location, ty: TypeRef) -> ExprId {
        let mut e = Expr::new(loc, INIT_VIRT, ExprKind::InitVirt);
        e.ty = Some(ty);
        self.ast.add_expr(e)
    }

    /// `new Expr.InitComp(loc, type)`
    pub fn new_init_comp(&mut self, loc: Location, ty: TypeRef) -> ExprId {
        let mut e = Expr::new(loc, INIT_COMP, ExprKind::InitComp);
        e.ty = Some(ty);
        self.ast.add_expr(e)
    }

    /// `new Expr.StaticType(loc, type)`
    pub fn new_static_type(&mut self, loc: Location, ty: TypeRef) -> ExprId {
        let mut e = Expr::new(loc, STATIC_TYPE, ExprKind::StaticType);
        e.ty = Some(ty);
        self.ast.add_expr(e)
    }

    /// `new Expr.Interpolation(loc)`
    pub fn new_interpolation(&mut self, loc: Location) -> ExprId {
        self.ast.add_expr(Expr::new(loc, INTERPOLATION, ExprKind::Interpolation { parts: Vec::new(), print_methods: None, call_ok: false }))
    }

    /// `new Expr.New(loc)` with `of` and `arrayLength` set.
    pub fn new_new(&mut self, loc: Location, of: TypeRef, array_length: Option<ExprId>) -> ExprId {
        self.ast.add_expr(Expr::new(loc, NEW, ExprKind::New { of, array_length }))
    }

    /// `new Expr.Delete(loc)` with `target` set.
    pub fn new_delete(&mut self, loc: Location, target: ExprId) -> ExprId {
        self.ast.add_expr(Expr::new(loc, DELETE, ExprKind::Delete { target }))
    }

    /// `expr.toStmt()`: `new Stmt.ExprStmt(loc, this)`.
    pub fn expr_to_stmt(&mut self, e: ExprId) -> StmtId {
        let loc = self.ast.expr(e).loc.clone();
        self.ast.add_stmt(Stmt::new(loc, StmtKind::ExprStmt { expr: e }))
    }

    /// `Literal.negate()`: a new literal with the negated value (Java `-x` wraps for
    /// `Integer.MIN_VALUE` / `Long.MIN_VALUE`).
    pub fn literal_negate(&mut self, e: ExprId) -> ExprId {
        self.try_literal_negate(e).unwrap_or_else(|e| rethrow(e))
    }

    /// `Literal.negate()` as a `Result` (`ConstFolding` swallows its exceptions).
    pub fn try_literal_negate(&mut self, e: ExprId) -> Result<ExprId, Exception> {
        let x = self.ast.expr(e);
        let new_val = match x.id {
            INT_LITERAL => LiteralValue::Int(x.try_as_int()?.wrapping_neg()),
            LONG_LITERAL => LiteralValue::Long(x.try_as_long()?.wrapping_neg()),
            FLOAT_LITERAL => LiteralValue::Float(-x.try_as_float()?),
            DOUBLE_LITERAL => LiteralValue::Double(-x.try_as_double()?),
            TIME_LITERAL => LiteralValue::Long(x.try_as_long()?.wrapping_neg()),
            _ => return Err(Exception::bare("java.lang.IllegalStateException")),
        };
        let (loc, id, ty) = (x.loc.clone(), x.id, x.ty.unwrap_or(self.error));
        Ok(self.new_literal_typed(loc, id, ty, new_val))
    }

    /// `isNullLiteral(t)`: a null literal assigned to a nullable type takes that type.
    pub fn expr_is_null_literal(&mut self, e: ExprId, t: TypeRef) -> bool {
        if self.ast.expr(e).id == NULL_LITERAL && self.t(t).is_nullable() {
            self.ast.expr_mut(e).ty = Some(t);
            return true;
        }
        false
    }

    /// `toLiteral()`: the literal itself, or the define's literal for a define field.
    pub fn expr_to_literal(&self, e: ExprId) -> Option<ExprId> {
        self.try_expr_to_literal(e).unwrap_or_else(|e| rethrow(e))
    }

    /// `toLiteral()` as a `Result`: `FieldDef.define()` is a checked cast.
    pub fn try_expr_to_literal(&self, e: ExprId) -> Result<Option<ExprId>, Exception> {
        let x = self.ast.expr(e);
        match &x.kind {
            ExprKind::Literal { .. } => Ok(Some(e)),
            ExprKind::Field { field, .. } => {
                if self.s(*field).is_define() {
                    self.s(*field).try_define()
                } else {
                    Ok(None)
                }
            }
            _ => Ok(None),
        }
    }

    /// `isDefine()`: a `Field` expression whose field is a define.
    pub fn expr_is_define(&self, e: ExprId) -> bool {
        match &self.ast.expr(e).kind {
            ExprKind::Field { field, .. } => self.s(*field).is_define(),
            _ => false,
        }
    }

    /// `toIntLiteral()`
    pub fn expr_to_int_literal(&self, e: ExprId) -> Option<i32> {
        self.try_expr_to_int_literal(e).unwrap_or_else(|e| rethrow(e))
    }

    /// `toIntLiteral()` as a `Result` (a null `type` is an NPE in Java, as is a null
    /// define).
    pub fn try_expr_to_int_literal(&self, e: ExprId) -> Result<Option<i32>, Exception> {
        let x = self.ast.expr(e);
        match &x.kind {
            ExprKind::Literal { value } => {
                if x.id == INT_LITERAL {
                    match value {
                        LiteralValue::Int(v) => Ok(Some(*v)),
                        LiteralValue::Null => Err(npe()),
                        _ => Err(x.cast_err("java.lang.Integer")),
                    }
                } else {
                    Ok(None)
                }
            }
            ExprKind::Field { field, .. } => {
                if !self.s(*field).is_define() {
                    return Ok(None);
                }
                let ty = x.ty.ok_or_else(npe)?;
                if !self.t(ty).is_int() {
                    return Ok(None);
                }
                let d = self.s(*field).try_define()?.ok_or_else(npe)?;
                self.try_expr_to_int_literal(d)
            }
            _ => Ok(None),
        }
    }

    /// `isAssignable()`
    pub fn expr_is_assignable(&self, e: ExprId) -> bool {
        match &self.ast.expr(e).kind {
            ExprKind::Param { .. } | ExprKind::Local { .. } => true,
            ExprKind::Field { field, .. } => !self.s(*field).is_inline() && !self.s(*field).is_const(),
            ExprKind::Index { target, .. } => {
                let t = self.ast.expr(*target);
                if t.id == FIELD {
                    if let ExprKind::Field { field, .. } = &t.kind {
                        if self.s(*field).is_const() {
                            return false;
                        }
                    }
                }
                true
            }
            _ => false,
        }
    }

    /// `Literal.toValue()`
    pub fn literal_to_value(&self, e: ExprId) -> Result<Value, Exception> {
        let x = self.ast.expr(e);
        Ok(match x.id {
            TRUE_LITERAL => Value::TRUE,
            FALSE_LITERAL => Value::FALSE,
            INT_LITERAL => Value::int(x.as_int()),
            LONG_LITERAL => Value::long(x.as_long()),
            FLOAT_LITERAL => Value::float(x.as_float()),
            DOUBLE_LITERAL => Value::double(x.as_double()),
            TIME_LITERAL => Value::long(x.as_long()),
            STR_LITERAL => match x.literal_value() {
                LiteralValue::Str(s) => Value::str(s.clone()),
                other => return Err(Exception::illegal_state(format!("Cannot map to value: {:?}", other))),
            },
            BUF_LITERAL => Value::Buf(Buf::from_string(&x.as_buf().to_string())?),
            NULL_LITERAL => {
                let t = x.ty.unwrap_or(self.error);
                if self.t(t).is_bool() {
                    Value::NULL_BOOL
                } else if self.t(t).is_float() {
                    Value::float(f32::NAN)
                } else if self.t(t).is_double() {
                    Value::double(f64::NAN)
                } else {
                    return Err(Exception::illegal_state(format!("Cannot map null literal: {}", self.t(t))));
                }
            }
            _ => return Err(Exception::illegal_state(format!("Cannot map to value: {}", self.expr_to_string(e)))),
        })
    }

    /// `toCodeString()`: a literal's code form (other expressions throw).
    pub fn expr_to_code_string(&self, e: ExprId) -> Result<String, Exception> {
        let x = self.ast.expr(e);
        let value = match &x.kind {
            ExprKind::Literal { value } => value,
            other => return Err(Exception::illegal_state(format!("not literal: {}", other.class_name()))),
        };
        match x.id {
            NULL_LITERAL => Ok("null".to_string()),
            TIME_LITERAL => Ok(format!("{}ns", x.as_long())),
            SIZE_OF => Ok(self.t(x.as_type()).qname()),
            // value.toString(): the held slot literal's toString(), i.e. its code string
            SLOT_ID_LITERAL => match value {
                LiteralValue::Expr(inner) => Ok(self.expr_to_string(*inner)),
                other => Err(Exception::illegal_state(format!("Unexpected literal type: {:?}", other))),
            },
            _ => crate::namespace::type_util::to_code_string(self, value),
        }
    }

    /// `Expr.toString()` (each subclass's format).
    pub fn expr_to_string(&self, e: ExprId) -> String {
        self.try_expr_to_string(e).unwrap_or_else(|e| rethrow(e))
    }

    /// `Expr.maxStack()`
    pub fn expr_max_stack(&self, e: ExprId) -> i32 {
        self.expr_max_stack_impl(e)
    }

    /// `Interpolation.first()`: the first part, which must be a string literal.
    pub fn interpolation_first(&self, e: ExprId) -> ExprId {
        self.try_interpolation_first(e).unwrap_or_else(|e| rethrow(e))
    }

    /// `Interpolation.first()` as a `Result` (`ConstFolding` swallows its exception).
    pub fn try_interpolation_first(&self, e: ExprId) -> Result<ExprId, Exception> {
        match &self.ast.expr(e).kind {
            ExprKind::Interpolation { parts, .. } => {
                let first = *parts.first().ok_or_else(|| Exception::index_out_of_bounds("Index: 0, Size: 0"))?;
                let f = self.ast.expr(first);
                if f.id != STR_LITERAL {
                    return Err(Exception::illegal_state(format!(
                        "first not string literal: {} {}",
                        f.id,
                        self.expr_to_string(first)
                    )));
                }
                Ok(first)
            }
            other => Err(Exception::new("java.lang.ClassCastException", other.class_name())),
        }
    }
}
