# sedonac (Rust port) — design

This is the plan for porting `sedonac.jar` (Java source:
`reference/sedona/src/sedonac/src/sedonac`, ~34k lines incl. tests) to `crates/sedonac`.
It fixes the shared data model so the parser, the namespace/IR work, the kit-compile
steps and the image generator can be ported in parallel without touching each other's
types. Read the top-level `README.md` first; everything here is subordinate to "the
reference is the spec".

Status: the port is complete except `InitTranslate` / `Translate` (`todo!`, unreachable:
`Compiler.translate()` throws first, as in the original). The end-to-end gate is
`scripts/sedonac-gate.sh`: from `src/kits` to kits, images, apps and a VM run, compared
with `testdata/golden` (see §5).

---

## 1. Data model

### 1.1 Why arenas

The Java compiler mutates one object graph through every step:

* `Type` <-> `Slot` both ways (`slot.parent()`, `type.slots()`), parents, kits;
* AST nodes point at namespace objects (`Expr.Field.field`, `Expr.Call.method`,
  `Literal` values that are a `Type` or a `Slot`) and at other AST nodes
  (`Expr.Local.def` -> `Stmt.LocalDef`, `Expr.Param.def` -> `ParamDef`,
  `Stmt.Goto.destStmt`, `Stmt.For.init`);
* **the same `Expr` object has two parents**: `Normalize` moves `FieldDef.init` into
  `_iInit` / `_sInit` while the field still points at it, `initFieldStr` reuses
  `ctorArgs[0]`; later walks visit (and may replace) such a node once per parent;
* **the same `Expr[]` array has two holders**: `Normalize.initFieldInstance` passes the
  field's `ctorArgs` array itself as the `_iInit` call's `args`, so a replacement written
  by `FieldDef.walk` is what `Call.doWalk` later reads, and vice versa. Arrays that can
  be shared are objects too (`ExprListId`, see §1.3);
* IR holds AST expressions (`IrField.define`, `IrField.ctorLengthArg`) and AST types
  (`IrField.type` of an assembled kit is the `FieldDef`'s type object);
* `ArrayType` is mutated in place (`ResolveTypes`, `ResolveIR`, `IrFlat.postResolve`), and
  two `ArrayType`s can share one `Len` object, which `Len.equals` compares by identity
  first;
* the control flow graph keeps `BasicBlock` objects alive after removing them from its
  `blocks` list (§1.9);
* identity matters: `a == b` in `TypeUtil.is`, `aof != bof`, `trueExpr.type !=
  falseExpr.type` in `CheckErrors`, `slot.parent() == this` in `TypeDef.walk`.

So: **every object that is referenced from more than one place lives in an arena and is
referenced by a typed `Copy` id.** `==` on ids is Java `==`. Nothing is ever removed from
an arena, so ids never dangle. The model reproduces sharing, in-place mutation and
identity without `Rc<RefCell<…>>`.

### 1.2 Who owns what

```
Compiler                                  (compiler.rs)
 ├─ ns: Namespace                         (namespace/namespace.rs)
 │   ├─ kits: JavaHashMap<KitRef>         the Java `HashMap kits` (order matters)
 │   ├─ obj_type … type_type, void_type … double_type, error : TypeRef
 │   ├─ primitives: Vec<PrimitiveType>    8 primitives (index = type id) + `error`
 │   ├─ stubs:      Vec<StubType>         Obj Buf Component Log Slot Str Sys Type
 │   ├─ arrays:     Vec<ArrayType>        every `new ArrayType` (mutable)
 │   ├─ array_lens: Vec<ArrayLen>         every `ArrayType.Len` object
 │   ├─ unresolved: Vec<UnresolvedType>
 │   ├─ ast: Ast                          (ast/mod.rs)
 │   │   kits Vec<KitDef> · types Vec<TypeDef> · slots Vec<SlotDef> · params Vec<ParamDef>
 │   │   blocks Vec<Block> · stmts Vec<Stmt> · exprs Vec<Expr> · expr_lists Vec<Vec<ExprId>>
 │   └─ ir: Ir                            (ir/mod.rs)
 │       kits Vec<IrKit> · types Vec<IrType> · slots Vec<IrSlot> · addrs Vec<IrAddressableImpl>
 ├─ ast: Option<KitDefId>, kits: Vec<IrKitId>, ir: Option<IrKitId>, flat: Option<IrFlat>, …
 ├─ errors: Rc<RefCell<Vec<CompilerException>>>   shared with spawned compilers
 ├─ warnings: Rc<RefCell<Vec<String>>>            shared with spawned compilers
 └─ log: Rc<CompilerLog>                          shared with spawned compilers
```

All arenas sit inside `Namespace` so that one `&Namespace` answers every `Type`, `Slot`
and `Kit` question (a `TypeDef`'s base may be an `IrType`, an `ArrayType`'s element may
be a `TypeDef`, …). A spawned compiler (`CompileDir`) gets a fresh `Namespace`, exactly
like `new Compiler()` in Java; nothing is shared between compilers except the log and
the error/warning lists.

### 1.3 Ids

| Id | Arena | Java object |
|---|---|---|
| `ast::KitDefId` | `ns.ast.kits` | `KitDef` |
| `ast::TypeDefId` | `ns.ast.types` | `TypeDef` |
| `ast::SlotDefId` | `ns.ast.slots` | `FieldDef` / `MethodDef` (`SlotDef.kind`) |
| `ast::ParamDefId` | `ns.ast.params` | `ParamDef` |
| `ast::BlockId` | `ns.ast.blocks` | `Block` |
| `ast::StmtId` | `ns.ast.stmts` | `Stmt` and subclasses (`Stmt.kind`) |
| `ast::ExprId` | `ns.ast.exprs` | `Expr` and subclasses (`Expr.kind`) |
| `ast::ExprListId` | `ns.ast.expr_lists` | an `Expr[]` array: `Call.args`, `FieldDef.ctorArgs` |
| `ir::IrKitId` | `ns.ir.kits` | `IrKit` |
| `ir::IrTypeId` | `ns.ir.types` | `IrType` |
| `ir::IrSlotId` | `ns.ir.slots` | `IrField` / `IrMethod` (`IrSlot.kind`) |
| `ir::AddrId` | `ns.ir.addrs` | `IrAddressable.Impl` (slot storage / reflect / code) |
| `namespace::PrimitiveId` | `ns.primitives` | `PrimitiveType` (+ `Namespace.error`) |
| `namespace::StubId` | `ns.stubs` | `StubType` |
| `namespace::ArrayTypeId` | `ns.arrays` | `ArrayType` |
| `namespace::ArrayLenId` | `ns.array_lens` | `ArrayType.Len` (`LiteralLen` / `UnresolvedLen` / `DefineLen`) |
| `namespace::UnresolvedTypeId` | `ns.unresolved` | `UnresolvedType` |

Accessors: `ns.ast.expr(id)` / `expr_mut`, `ns.ast.stmt`, `ns.ast.type_def`,
`ns.ast.slot`, `ns.ast.field(id)` / `ns.ast.method(id)` (the kind part; a wrong kind is a
`ClassCastException` panic), `ns.ast.local_def(stmt)`, `ns.ir.type_`, `ns.ir.slot`,
`ns.ir.field`, `ns.ir.method`, `ns.array(id)`, … Allocation: `ns.ast.add_*` or, where the
Java constructor computes something (qnames, types of `Literal` / `Binary` / `Call` /
`Field` exprs, rtFlags, addressables), a `Namespace::new_*` constructor
(`new_literal`, `new_binary`, `new_call`, `new_field_expr`, `new_type_def`,
`new_field_def`, `new_method_def`, `new_ir_type`, `new_ir_field`, `new_ir_method`,
`new_array_type`, `new_array_len`, `new_unresolved_type`, …). Use those, so that computed fields are
right.

Values owned by exactly one parent and never referenced stay inline: `FacetDef` (in
`FacetsNode.facet_defs`), `Stmt.Case` (in `StmtKind::Switch`), `DependDef`, `IncludeDef`,
`NativeDef` (in `KitDef`), `IrOp` (in `IrMethod.code`), `IrVTable` (in `IrType.vtable`).

### 1.4 Interfaces: `Type`, `Slot`, `Field`, `Method`, `Kit`

Each interface is a `Copy` enum of ids:

```rust
enum TypeRef { Primitive(PrimitiveId), Stub(StubId), Def(TypeDefId), Ir(IrTypeId),
               Array(ArrayTypeId), Unresolved(UnresolvedTypeId) }
enum SlotRef { Def(SlotDefId), Ir(IrSlotId) }      // Slot, Field, Method
enum KitRef  { Def(KitDefId), Ir(IrKitId) }
```

and the interface methods are on views borrowed from the namespace, with the Java names
in snake case:

| Java | Rust |
|---|---|
| `t.isInt()`, `t.qname()`, `t.slot(n)`, `t.base()`, `t.is(x)` | `ns.t(t).is_int()`, `ns.t(t).qname()`, `ns.t(t).slot(n)`, `ns.t(t).base()`, `ns.t(t).is(x)` |
| `t.equals(o)` (same signature) | `ns.t(t).equals(o)` / `type_util::equals` |
| `t == o` (identity) | `t == o` |
| `t.toString()` | `ns.t(t).to_string()` (`Display`) |
| `t.addSlot(s)` | `ns.add_slot(t, s)` |
| `slot.qname()`, `((Field)s).type()`, `((Method)m).returnType()` | `ns.s(s).qname()`, `ns.s(s).type_()`, `ns.s(m).return_type()` |
| `kit.type(name)`, `kit.name()` | `ns.k(k).type_(name)`, `ns.k(k).name()` |
| `x instanceof IrType` | `matches!(x, TypeRef::Ir(_))` |
| `x instanceof Field` | `ns.s(x).is_field()` |
| `TypeUtil.ir(t)` | `type_util::ir(&ns, Some(t))` |

Every implementation's behaviour is reproduced per variant, including what throws
(`ArrayType.name()` and `PrimitiveType.kit()` throw `UnsupportedOperationException`,
`UnresolvedType` throws "Type is unresolved …", `StubType.kit()` is
`ns.resolveKit("sys")`, `TypeDef.sizeof()` goes through `TypeUtil.ir`, …).

`TypeView` methods return owned `String`s for computed names (`qname`, `signature`) and
`&str` for stored ones (`name`). When a step needs the type and then mutates the arena,
copy the `TypeRef` / clone the string first; views borrow `ns` immutably.

### 1.5 AST nodes

* `Expr { loc, id: i32, ty: Option<TypeRef>, leave: bool, kind: ExprKind }`. `id` stays a
  mutable `i32` with the Java constants (`expr::CALL`, `expr::PROP_SET`, …) because steps
  switch on it and rewrite it; `kind` says which Java subclass the node is and holds its
  fields. `instanceof Expr.Name` (true for `Name`, `Param`, `Local`, `Field`, `Call`) is
  `kind.name_expr()`; `instanceof Expr.NameDef` is `kind.def()`.
* `Call.args` and `FieldDef.ctor_args` are `ExprListId`s (`ns.ast.expr_list(id)`); the
  constructors (`new_call_named`, `new_call`, `new_call_with_id`, `new_field_def`) take a
  `Vec` and allocate a new list, `new_call_with_list` takes an existing one
  (`Normalize.initFieldInstance`: `f.ctorArgs`, or a new empty list when it is null).
* `Literal.value` is `LiteralValue` (`Null`, `Bool`, `Int`, `Long`, `Float`, `Double`,
  `Str`, `Buf`, `Type`, `Slot`, `Array(Vec<LiteralValue>)`, and `Expr(ExprId)` for the
  slot literal held by a `SLOT_ID_LITERAL`).
* `Stmt { loc, id, label, mark, kind: StmtKind }`; `StmtKind::LocalDef(LocalDef)` holds the
  `VarDef` fields. `VarDef` is `VarRef { Param(ParamDefId), Local(StmtId) }`, `LocalScope`
  is `ScopeRef { Block, For, Foreach }`.
* `TypeDef` / `SlotDef` embed `FacetsNode` as `node` (`loc`, `facet_defs`, resolved
  facets). `SlotDef.kind` is `FieldDef` or `MethodDef`. `TypeDef.slots` is
  `Vec<SlotRef>` (declared, then inherited), `slots_by_name` a lookup map.
* Methods of nodes that need other nodes are on `Namespace` / `Ast` with the node kind as
  prefix: `ns.expr_to_string(e)`, `ns.expr_max_stack(e)`, `ns.expr_is_assignable(e)`,
  `ns.literal_to_value(e)`, `ns.ast.block_is_exit(b)`, `ns.ast.slot_defs(t)`,
  `ns.make_instance_init(t)`, ….

### 1.6 Walking (`AstVisitor`)

`ast::ast_visitor` ports `AstVisitor` and every node's `walk`. A visitor implements
`fn ns(&mut self) -> &mut Namespace` plus the callbacks it overrides; all callbacks
return `CResult`. The free functions `walk_ast`, `walk_type_def`, `walk_block`,
`walk_stmt`, `walk_expr`, … mirror the Java exactly:

* `expr = expr.walk(visitor)` → the walker writes the id returned by `expr()` back into
  the parent field it read the child from (a shared node is walked once per parent and
  can be replaced differently in each, as in Java);
* `args[i] = args[i].walk(visitor)` on an `Expr[]` (`Call.args`, `FieldDef.ctorArgs`) →
  the walker reads the list id, walks the element and writes into that list, so all
  holders of the list see the replacement;
* **constraint on visitors**: apart from `Expr[]` lists the walkers read all of a node's
  fields before walking its children (they clone the kind), while Java re-reads each
  sibling field after walking the previous child. No step changes sibling fields from
  inside a child's callback (`NormalizeExpr` replaces `Switch.cases` in `enter_stmt`,
  before the read), so the results agree. A callback must not do that; if a port needs
  it, change the walker (and report it), do not work around it in the step;
* loops over `ArrayList`s re-read the length each iteration (steps add slots and
  statements during walks, and the Java code then visits them too);
* `Cast` / `StaticType` / `New` visit their type in `doWalk` as well.

### 1.7 IR

`IrSlot { parent, flags, rt_flags, name, qname, facets, reflect: AddrId, id, kind }`
with `IrSlotKind::Field(IrField)` / `Method(IrMethod)`; `IrType.declared: Vec<IrSlotId>`,
`slots` / `slots_by_name` are `Option` (null for types built by `TypeAsm`).
`IrMethod.code: Option<Vec<IrOp>>`; references to ops (jump backpatching in `CodeAsm`,
`Stmt.Goto.op`) are indices into the vector being assembled. `IrOp.resolved_arg` is
`ResolvedArg::{Type, Slot, Literal(ExprId)}` (`Literal`: the define's array literal that
`InlineConsts` stashes on a `LoadArrayLiteral` op and `ImageGen.opArg` interns in the
const pool). `IrOp.no_peephole` is membership in `OptimizeIr.noPeephole` (an identity
set): it moves with the op when `peephole` returns `b` itself. `OptimizeIr.join` mutates
ops shared between the old and the new array and its revert path re-increments labels it
never decremented; the port must reproduce that on one `Vec` (see `ir/ir_op.rs`).

`IrAddressable` is `ir::AddrRef { Kit, Type, Primitive(usize), VTable(IrTypeId),
Impl(AddrId), Const(u32) }`; the image generator stores `AddrRef`s in its backpatch list
and resolves them to the owner's `block_index`. `Const(i)` indexes
`gen::ConstPool::entries`.

`IrFlat` holds id vectors; it is `compiler.flat` (`Option`). Java's `flat.kits` *is*
`compiler.kits` (and `ImageGen.kits`); `Schema.sortKits(flat.kits)` reorders all three, so
write the sorted order back. `logDefines`, `staticFields` and `staticInits` are sorted in
place by `ImageGen.logs`, `FieldLayout.dumpFields` and `OrderStaticInits`: sort the
`IrFlat` field, not a copy (see `ir/ir_flat.rs`).

### 1.8 Things the port must keep (checked while designing)

Java `HashMap` / `HashSet` iteration that reaches an output or an error message:

| Where | Key | Use |
|---|---|---|
| `Namespace.kits` | kit name | `resolveTypeBySimpleName` → "Ambiguous type 'a' and 'b'" (`JavaHashMap`, done) |
| `IncludeDef.typeToSource` | type name | `ResolveIncludes` iterates `keySet()` (`JavaHashMap`, in the type) |
| `FieldLayout.todo` | type qname | `values()` gives the processing order |
| `ConstPool` | see `gen/const_pool.rs` | image layout; `arrays` is keyed by `IrArray` (hash `of.name().hashCode() ^ length`) |
| `GenNativeTable` map | kit id (`Integer`) | `values()` → native table order |
| `StagePlatform.natives` | slot qname | `values()` |
| `UnusedCodeAnalysis.refs`, `DefiniteAssignmentAnalysis.errs` | AST nodes (identity / `TypeDef` signature hash) | sorted by location afterwards; only equal locations could expose the order |
| `DeadCodeAnalysis` dead blocks | `HashSet<BasicBlock>` (identity hash) | sorted by first-statement location, exit block last; blocks with equal locations keep Java's non-reproducible order (non-deterministic in Java too); any stable sort of `cfg.as_set()` is as good |
| `Facets` | name | the `sedona` crate already handles it |

(`OptimizeIr.doubles` is inside a commented-out `profile()` block and never runs.)

`sedona::util::java_hash_map::JavaHashMap` covers `String` keys;
`util::java_map::JavaMap` (done) covers keys with a caller-supplied `hashCode` / `equals`
(`Integer` keys, `IrArray`); it panics where the JDK would treeify a bucket, whose order
Java itself does not fix. Maps that are only looked up use `std::collections::HashMap`
(they are marked "only looked up" in the types).

Sorts. Java's `Arrays.sort(Object[], ...)` is TimSort, a stable sort: with a consistent
comparator any stable Rust sort (`sort_by`) gives the same result. Where the comparator is
**not** consistent the result is algorithm-specific and needs `util::java_sort::sort_by`
(an exact `java.util.TimSort` port; signature fixed, body to port):

| Where | Why |
|---|---|
| `OrderStaticInits` (`flat.staticInits`) | `StaticInitComparator` returns 0 for same-kit and for unrelated kits, -1 for `compare(sys, sys)`, and the dependency order is not transitive with those zeros; the order of `Call _sInit` ops in `ImageGen.bootstrap`, i.e. the scode bytes, depends on TimSort's exact permutation |
| `DeadCodeAnalysis.BlockComparator` | not antisymmetric for the exit block; harmless because the exit block is compared only against others, so `sort_by` is fine |

In-place sorts of shared arrays (`Schema.sortKits(flat.kits)`, `ImageGen.logs`,
`FieldLayout.dumpFields`, `OrderStaticInits`) are listed in §1.7.

Other behaviour to keep (all found in the reference):

* `Compiler.err(msg, Location, Throwable)` drops the location (passes null); kept in
  `Compiler::err_loc_cause`.
* `Compiler.compile` reports a missing input at `new Location(input)` while `input` is
  still null → "Unknown: Input file does not exist".
* `Log.isDebug()` is true at the default `INFO` level (`severity >= DEBUG`).
* `Tokenizer.readFile` throws a `CompilerException` it never records with `err`.
* `TypeDef.methodDefs()` / `fieldDefs()` include inherited AST slots of the same kit.
* `IrKit.type(name)` prints `WARNING: IrKit.typesByName not set yet` before its map exists.
* `ResolveIR.err(String)` uses a `loc` field that is never set.
* `Namespace.primitivesByName` is static in Java (last namespace wins); irrelevant because
  a compiler resolves names only before it spawns.
* `BasicBlock.gid` is a process-wide counter (`analysis::basic_block` uses a static).
* `OrderTypes.order` sorts its argument in place and the result replaces the type list
  (write it back to `kit.types` / `flat.types`).
* Source files come from `File.listFiles()` (unsorted); `OrderTypes` sorts types by qname,
  so the order only shows in the order of parse errors.
* Strings: Java strings are UTF-16. `String.compareTo` / `hashCode` / `length` /
  `charAt` → `sedona::util::java` helpers; the tokenizer keeps a `Vec<u16>` so columns
  count UTF-16 units.
* Integer arithmetic wraps (`wrapping_*`), shifts mask the count, `/` and `%` by zero
  throw `ArithmeticException` (caught and ignored by `ConstFolding`), float formatting is
  `Float.toString` / `Env.floatFormat` (`sedona::util::java`, `sedona::env`).
* `ConstFolding.expr` catches every `Exception` and returns the expression unchanged; see
  §2 "Fallible helpers". Folding uses `wrapping_add/sub/mul`, `wrapping_div/rem` after a
  zero check (`MIN / -1` does not trap in Java), and for longs a shift count that is an
  `int` masked by 63 (`wrapping_shl/shr` with the count `as u32`); casts fold with Java
  narrowing (`JavaNumber::int_value` etc., which are Rust `as`); `(byte)` / `(short)`
  casts fold to an `INT_LITERAL` without narrowing. The `CompilerException` from
  `foldZero` ("Divide by zero") is recorded with `err` and then swallowed.
* `FieldDef.define()` is `(Expr.Literal)init`, a checked cast: `SlotView::define` panics
  with `ClassCastException` for a non-literal initializer, `try_define` returns it.
* `ResolveExpr.exitMethod` does not call `super` (see §3).
* `Len.equals` checks identity first (`ns.len_equals` compares `ArrayLenId`s first).
* `CodeAsm` mutates the AST during assembly (post-incr -> pre-incr, `PROP_SET`
  `leave`), and uses Java `Math.round(float)`; see `asm/code_asm.rs`.

### 1.9 Control flow graphs

`ControlFlowGraph` keeps every `BasicBlock` it creates in `arena` (indexed by
`BlockIndex`, never shrinks) and the Java `blocks` `ArrayList` as `blocks: Vec<BlockIndex>`
with `ArrayList` semantics: `addJump` removes an empty `from` block from `blocks` but it
stays referenced from `entry_block`, `labels`, `LoopItem`s, edges and the builder's
locals, and may be added back later. `exits` holds the blocks that end in a `return`.
`as_set()` is the current members; the iterators start at `entry_block` (possibly not a
member) and follow edges to any arena block, so `DeadCodeAnalysis`'s "members minus
visited" is exact. `ControlFlowGraph::make` takes `&mut Namespace`: `doWhileStmt` and
`forStmt` allocate statements (a rewritten `DoWhile` at the condition's location, an
`ExprStmt` around the for-update) that appear in no AST block but whose locations reach
`DeadCodeAnalysis`'s sort and messages; allocate fresh ones per graph, as Java does
(`StaticAnalysis` builds graphs for inherited same-kit methods too).

---

## 2. Errors

`compiler_exception.rs`:

* `CompilerException { msg, location: Option<Location>, cause: Option<String> }` (cause is
  the throwable's `toString()`; Java stack frames have no counterpart).
* `CompilerError::{Compiler(CompilerException), Java(sedona::util::Exception)}` is what a
  Java method "throws"; `CResult<T> = Result<T, CompilerError>`.

| Java | Rust |
|---|---|
| `err(msg)`, `err(msg, loc)`, `err(msg, String)`, `err(msg, File)`, `err(msg, loc, e)`, `err(msg, String, e)`, `err(CompilerException)`, `err(XException)` | `c.err`, `c.err_loc`, `c.err_str`, `c.err_file`, `c.err_loc_cause`, `c.err_str_cause`, `c.err_exception`, `c.err_x` — each records the error and returns it |
| `throw err(...)` | `return Err(c.err_loc(...).into())` |
| `throw err(xexception)` | `return Err(c.err_x(&e))` |
| `quitIfErrors()` | `c.quit_if_errors()?` (returns the first recorded error) |
| `warn(msg)`, `warn(msg, loc)` | `c.warn`, `c.warn_loc` |
| `catch (CompilerException e)` | `Err(CompilerError::Compiler(e))` |
| `catch (Exception e)` that handles I/O, parse, XML, arithmetic failures | `Err(_)`: those failures must be `CompilerError::Java` / `sedona::util::Exception`, never panics |
| a Java runtime exception that only a compiler bug can raise (`UnsupportedOperationException` from a `Type` method, `ClassCastException`, sanity `IllegalStateException`s, NPEs) | `panic!("<java class>: <message>")` via `namespace::throw` / `unsupported` |

`cli::do_main` mirrors `Main.doMain`: a `CompilerException` logs the recorded errors and
prints `*** FAILED with N error(s) and M warning(s) ***` (or a stack trace if none was
recorded); a `CompilerError::Java` or a panic (caught with `catch_unwind`) prints
`Internal compiler error` and the exception line. Rule of thumb for porters: if the Java
`try`/`catch` around the code could catch the exception and continue, make it a
`Result`; otherwise a panic is faithful.

**Fallible helpers.** The model helpers that throw in Java have two forms: the plain one
panics (`as_int`, `literal_value`, `define`, `interpolation_first`, `literal_negate`,
`expr_to_literal`, `expr_to_int_literal`, `is_zero`) and `try_*` returns
`Result<_, sedona::util::Exception>` with the Java exception class
(`try_as_int`, `try_as_number` -> `JavaNumber`, `try_literal_value`, `try_define`,
`try_interpolation_first`, `try_literal_negate`, `try_expr_to_literal`,
`try_expr_to_int_literal`, `try_is_zero`). Code inside a Java `catch (Exception)` --
`ConstFolding.expr` above all -- must use only `try_*` helpers and `?`, turn a null
`type` into `expr::npe()`, and map any `Err` (Java or compiler) to "return the expression
unchanged". `expr::rethrow(e)` is the panic form of an `Exception`.

**`StackOverflowError`.** Java catches it like any `Throwable` in `doMain`; a Rust stack
overflow aborts the process.  `cli::main` runs the compiler on a thread with a 1 GiB
stack (`cli::MAIN_STACK_SIZE`, reserved, not committed), and `java_stack` counts the
recursion depth in `Parser.expr` / `unaryExpr` / `stmt`, `Expr.walk` (`walk_expr`),
`CodeAsm.expr` and `ControlFlowGraph.stmt`, panicking with `java.lang.StackOverflowError`
at about the depths where the JVM (Java 21, default 2 MB stack) overflows.  The limits
are measured and approximate (see `src/java_stack.rs`); `ResolveDepends` has its own
guard for dependency cycles.

**`System.out`.** Java's `PrintStream` never throws (a write error only sets
`checkError`), so output to a closed pipe is dropped and the compile goes on.  `println!`
panics on such an error; the crate prints through `out_println!` / `out_print!`
(`lib.rs`), `cli::println` and `CompilerLog`, which ignore write errors.

---

## 3. Steps

```rust
pub struct Inherit<'a> { pub c: &'a mut Compiler, pub step: StepState, /* step fields */ }
impl<'a> Inherit<'a> { pub fn new(c: &'a mut Compiler) -> Self { … } }
impl CompilerStep for Inherit<'_> { fn run(&mut self) -> CResult<()> { … } }
impl AstVisitor for Inherit<'_> {               // only for steps that walk
    fn ns(&mut self) -> &mut Namespace { &mut self.c.ns }
    fn enter_type(&mut self, t: TypeDefId) -> CResult<()> {
        self.step.enter_type(t);                 // super.enterType(t)
        …
    }
}
```

* `CompilerSupport`'s helpers and fields are on `Compiler` (`self.c.err(..)`,
  `self.c.log`, `self.c.ns`, `self.c.flat`). `CompilerSupport.flat` is a snapshot taken at
  construction; steps are constructed right before `run`, so `self.c.flat` is equivalent.
* `CompilerStep.curType` / `curMethod` / `inStatic` are `StepState`. Java's
  `CompilerStep` overrides `enterType`, `exitType`, `enterField`, `enterMethod`,
  `exitMethod`, while `AstVisitor`'s Rust defaults do nothing. So a walking step
  implements all five: where the Java step does not override one, the Rust callback is
  just the `StepState` call; where it does, mirror its `super.xxx(..)` call **exactly**:
  first in most steps, last in `UnusedCodeAnalysis.exitMethod`, and absent in
  `ResolveExpr.exitMethod` (so `curMethod` survives the method, and `resolveVar` binds
  names in later field initializers -- `FieldDef.init` is still walked after `Normalize`
  -- to the previous method's parameters).
* `walkAst(depth)` is `walk_ast(self, kit, depth)` with `kit = self.c.ast.unwrap()`.
* Java step inheritance becomes shared `pub(crate)` functions in the base step's module:
  `ReadKits` ← `ResolveDepends` ← `ResolveIncludes`; `ResolveTypes` ← `ResolveIR`;
  `InitImageCompile` ← `InitStagePlatform`, `StageNatives`; `OrderTypes` ←
  `OrderIrTypes`, `OrderAstTypes`; `CfgStep` ← `AssignmentAnalysis`. "Overridden" hooks
  (e.g. `ReadKits.autoMountKitIntoNamespace`, `ResolveIR.err`) become parameters.
* Helper classes (`KitAsm`, `TypeAsm`, `CodeAsm`, `ImageGen`, `ConstPool`, `Parser`,
  `IrReader`) hold `c: &'a mut Compiler` too; nested helpers get `&mut *self.c` for the
  duration of the call.
* `Compiler::compile_kit` / `compile_image` / … are already written; a step only has to
  fill in its `run`.

---

## 4. Module map

Java class → Rust item (all paths under `sedonac::`). "skeleton" = types complete,
logic `todo!`; "done" = ported.

### sedonac

| Java | Rust | State |
|---|---|---|
| `Compiler` | `compiler::Compiler` | done |
| `CompilerStep`, `CompilerSupport` | `compiler_step::{CompilerStep, StepState}` + `Compiler` methods | done |
| `CompilerLog` | `compiler_log::CompilerLog` | done |
| `CompilerException` | `compiler_exception::{CompilerException, CompilerError, CResult}` | done |
| `Location` | `location::Location` | done |
| `Main` | `cli` (`do_main`, `usage`; module is not called `main` because `src/main.rs` is the binary) | done (class dispatch covers the `main`s the port has; see `cli::run_class_main`) |
| `SourceFile` | `source_file::SourceFile` | done |
| (JVM `StackOverflowError`, §2) | `java_stack` (depth guards), `cli::MAIN_STACK_SIZE` | done (limits approximate) |
| (`System.out` ignoring write errors, §2) | `out_println!` / `out_print!` (`lib.rs`) | done |

### sedonac.namespace

| Java | Rust | State |
|---|---|---|
| `Namespace` | `namespace::Namespace` (also owns the arenas) | done |
| `Type` | `namespace::TypeRef` + `namespace::TypeView` (`type_ref.rs`, with the `Type` constants) | done |
| `Slot`, `Field`, `Method` | `namespace::SlotRef` + `namespace::SlotView` (`slot.rs`, with flag constants, `INSTANCE_INIT`, `STATIC_INIT`) | done |
| `Kit` | `namespace::KitRef` + `namespace::KitView` | done |
| `ArrayType`, `ArrayType.Len` and subclasses | `namespace::ArrayType`, `namespace::ArrayLen` | done |
| `PrimitiveType` | `namespace::PrimitiveType` | done |
| `StubType` | `namespace::StubType` | done |
| `NativeId` | `namespace::NativeId` | done |
| `TypeUtil` | `namespace::type_util` (free functions) | done |

### sedonac.ast

| Java | Rust | State |
|---|---|---|
| `AstNode` | the `loc` field of each node; `write`/`dump` in `ast_writer` | — |
| `AstVisitor` + all `walk` methods | `ast::ast_visitor` (`AstVisitor`, `walk_*`) | done |
| `AstWriter` + all `write` methods | `ast::ast_writer::AstWriter`, `Namespace::write_*` | done |
| `Block` | `ast::Block`, `Ast::block_*` | done |
| `DependDef`, `IncludeDef` | `ast::DependDef`, `ast::IncludeDef` | done |
| `Expr` and nested classes | `ast::Expr`, `ast::ExprKind`, `ast::LiteralValue`, `ast::NameExpr`, `ast::expr::*` constants, `Namespace::new_*` / `expr_*` | done |
| `FacetDef`, `FacetsNode` | `ast::FacetDef`, `ast::FacetsNode` | done |
| `FieldDef`, `MethodDef`, `SlotDef` | `ast::SlotDef` + `ast::SlotDefKind::{Field(FieldDef), Method(MethodDef)}` | done |
| `KitDef` | `ast::KitDef` | done |
| `LocalScope`, `VarDef` | `ast::ScopeRef`, `ast::VarRef` | done |
| `NativeDef` | `ast::NativeDef` | done |
| `ParamDef` | `ast::ParamDef` | done |
| `Stmt` and nested classes | `ast::Stmt`, `ast::StmtKind`, `ast::LocalDef`, `ast::Case`, `ast::stmt::*` constants | done |
| `TypeDef` | `ast::TypeDef`, `Namespace::{new_type_def, make_instance_init, make_static_init}`, `Ast::{slot_defs, method_defs, field_defs}` | done |
| `UnresolvedType` | `ast::UnresolvedType` (arena in `Namespace`) | done |

### sedonac.ir

| Java | Rust | State |
|---|---|---|
| `IrAddressable`, `IrAddressable.Impl` | `ir::AddrRef`, `ir::IrAddressableImpl` | done |
| `IrField` | `ir::IrField` (+ `IrSlot::offset_width`) | done |
| `IrFlat` | `ir::IrFlat` | done |
| `IrKit` | `ir::IrKit` | done |
| `IrMethod` | `ir::IrMethod` | done |
| `IrOp` | `ir::IrOp`, `ir::ResolvedArg` | done |
| `IrPrimitive` | `ir::IrPrimitive` | done |
| `IrReader` | `ir::IrReader` (wraps `Parser`) | done |
| `IrSlot` | `ir::IrSlot`, `ir::IrSlotKind`, `Namespace::{new_ir_field, new_ir_method}` | done |
| `IrType` | `ir::IrType`, `Namespace::new_ir_type` | done |
| `IrVTable` | `ir::IrVTable` | done |
| `IrWriter` | `ir::IrWriter` | done |

### sedonac.parser

| Java | Rust | State |
|---|---|---|
| `Token` | `parser::Token`, `parser::TokenValue`, `parser::token::*` constants | done |
| `Tokenizer` | `parser::Tokenizer` | done |
| `Parser` (+ `ParseTypeException`) | `parser::Parser` | done |

### sedonac.scode, platform, translate

| Java | Rust | State |
|---|---|---|
| `SCode` | `scode::scode` (generated from the Java file; constant names kept) | done |
| `SCodeImage` | `scode::SCodeImage` | done |
| `PlatformDef` | `platform::PlatformDef` | done |
| `Translation` | `translate::Translation` | done |
| `AbstractTranslator`, `CTranslator`, `HTranslator` | not ported: unreachable (`Compiler.translate()` throws first) | — |

### sedonac.asm, gen, analysis, util

| Java | Rust | State |
|---|---|---|
| `KitAsm`, `TypeAsm`, `CodeAsm` | `asm::{KitAsm, TypeAsm, CodeAsm}` (+ `code_asm::{load_literal, load_null, load_int_op}`) | done |
| `ImageGen` | `gen::ImageGen` (`Backpatch` list) | done |
| `ConstPool` (+ `IrInt`, `IrLong`, …, `IrQnameSlot`) | `gen::ConstPool`, `gen::const_pool::ConstEntry` | done |
| `ControlFlowGraph` (+ `LoopItem`) | `analysis::ControlFlowGraph` (block arena + `blocks` membership list, §1.9), `control_flow_graph::LoopItem` | done |
| `BasicBlock` | `analysis::BasicBlock` (arena index in the graph) | done |
| `DepthFirstIterator`, `ReversePostorderIterator` | `analysis::{depth_first_iterator, reverse_postorder_iterator}` | done |
| `CfgStep`, `AssignmentAnalysis`, `DeadCodeAnalysis`, `DefiniteAssignmentAnalysis`, `UnusedCodeAnalysis` | `analysis::*` step structs | done |
| `VarResolver` | `util::VarResolver` | done |
| (`java.util.HashMap` order, generic keys) | `util::java_map::JavaMap` | done |
| (`java.util.TimSort`) | `util::java_sort::sort_by` | done |
| `DocParser` (+ nodes) | `util::DocParser`, `util::DocNode` | done |
| `CStrGen`, `SCodeGen`, `SCodeParser`, `SCodeValidator` | `util::{c_str_gen, scode_gen, scode_parser, scode_validator}::main` (standalone tools) | done |

### sedonac.steps (one module each, `steps::<Name>`, all done except `InitTranslate` / `Translate`, which stay `todo!`: unreachable, see `Compiler::translate`)

`Assemble` `assemble` · `AssignSlotIds` `assign_slot_ids` · `BuildManifest` `build_manifest` ·
`CheckErrors` `check_errors` · `CheckHtmlLinks` `check_html_links` · `CompileDir` `compile_dir` ·
`ConstFolding` `const_folding` · `ConvertAppFile` `convert_app_file` · `FieldLayout` `field_layout` ·
`FilterTestClasses` `filter_test_classes` · `FindTestCases` `find_test_cases` ·
`GenNativeTable` `gen_native_table` · `Generate` `generate` · `Inherit` `inherit` ·
`InitImageCompile` `init_image_compile` · `InitKitCompile` `init_kit_compile` ·
`InitStagePlatform` `init_stage_platform` · `InitTranslate` `init_translate` (unreachable) ·
`InlineConsts` `inline_consts` · `InstanceInit` `instance_init` ·
`MountAstIntoNamespace` `mount_ast_into_namespace` · `Normalize` `normalize` ·
`NormalizeExpr` `normalize_expr` · `OptimizeIr` `optimize_ir` · `OrderAstTypes` `order_ast_types` ·
`OrderIrTypes` `order_ir_types` · `OrderStaticInits` `order_static_inits` · `OrderTypes` `order_types` ·
`Parse` `parse` · `ReadKits` `read_kits` · `ResolveDepends` `resolve_depends` ·
`ResolveExpr` `resolve_expr` · `ResolveFacets` `resolve_facets` · `ResolveIR` `resolve_ir` ·
`ResolveIncludes` `resolve_includes` · `ResolveNatives` `resolve_natives` ·
`ResolveTypes` `resolve_types` · `StageNatives` `stage_natives` · `StagePlatform` `stage_platform` ·
`StaticAnalysis` `static_analysis` · `TableOfContents` `table_of_contents` ·
`Translate` `translate` (unreachable) · `VTableLayout` `vtable_layout` · `WriteDoc` `write_doc` ·
`WriteImage` `write_image` · `WriteKit` `write_kit` · `WriteMd` `write_md`.

### Reuse of `crates/sedona`

`KitManifest`, `TypeManifest`, `SlotManifest`, `ManifestDb` (`BuildManifest`, `WriteKit`,
`InitImageCompile`), `KitDb` / `KitFile` (`ResolveDepends`, `ReadKits`), `PlatformDb`,
`PlatformManifest`, `NativeManifest`, `ParFile` (platform staging), `OfflineApp`
(`ConvertAppFile`: `.sax` ↔ `.sab` is already byte-identical there), `Facets`, `Value`,
`Buf`, `Depend`, `Version`, `XElem` / `XParser` / `XWriter`, `util::zip` (kit zips),
`util::text_util`, `util::java`, `util::java_hash_map`, `Env`. Do not duplicate them; if
one needs a fix, make the smallest change in `crates/sedona` and report it.

---

## 5. Tests

* **Unit tests** next to the code (`#[cfg(test)]`) for small pure pieces.
* **`tests/data_model.rs`** (exists): the shared model — stubs replaced on mount, type
  queries, arrays, walker replacement semantics. Extend it when the model changes.
* **Ports of `sedonac/test/*Test.java`**: the `sedonac -test` suite is `src/test/`
  (`TokenizerTest`, `ParserTest`, `DefiniteAssignmentTest`, `DeadCodeTest` with the
  `CompileTest` harness `src/test/compile_test.rs`, `ManifestTest`, `KitDbTest`,
  `AppTest`, `DocParserTest`, `PrimitiveDecodeTest`, and on `crates/sedona-sox`:
  `DaspTest`, `SoxTest`, `SecurityTest`, `PstoreTest` with the `AbstractSoxTest` base
  `src/test/abstract_sox_test.rs`).  The SOX tests compile an image into `{home}/test`,
  copy `{home}/bin/svm` there and, as the original, exec the bare name `svm` (a `PATH`
  lookup; the gates put `{home}/bin`, holding the Rust VM, first), holding the
  machine-wide VM lock (an flock on `$TMPDIR/sedona-vm.lock`, see `scripts/vm-lock.sh`) while it runs; the VM
  is stopped with SIGTERM.  `tests/gate_test_suite.rs` runs `sedonac -test` (exit 0, empty
  stderr) and compares its lines with `testdata/golden/sedonac-test.out`, except for the
  SOX/DASP classes: the golden file has the original's spawn failures for them (its 64-bit
  `svm` cannot run images), so their output is compared with the oracle transcripts of
  the Java tests against the Rust VM, `crates/sedona-sox/tests/data/oracle/<Test>.raw.out`,
  client lines and VM (`[s] `) lines separately, normalized as
  `crates/sedona-sox/tests/java/normalize_oracle.py` does.  `scripts/sedonac-gate.sh`
  step 5 does the same.  `tests/tokenizer_test.rs`, `tests/parser_test.rs` and `tests/expr_test.rs`
  (`ExprTest`, commented out of the original's suite) are cargo-test ports of the
  compiler tests.
* **Differential tests** follow `crates/sedona/tests/java`: one harness per track
  (`tests/java/Gen<Track>.java`, see §6 "Ownership"), compiled against
  `reference/sedona/lib/sedonac.jar` and `sedona.jar`, writes expected outputs into that
  track's `tests/data/<track>/`:
  - tokens of every `.sedona` file under `src/kits` (type, value, location);
  - `Parser` AST dumps (`AstWriter`) of those files;
  - for each kit in `testdata/golden/kits`: read every `.ir` entry with `IrReader` and write
    it back with `IrWriter` — the Rust round trip must reproduce the entry bytes;
  - a corpus of erroneous sources (`tests/data/errors/*.sedona` + a `kit.xml`) compiled
    with the original `sedonac`, recording stdout (errors are part of the behaviour).
  The generator runs the original tools on a copy of the reference tree
  (`cp -R reference/sedona "$TMPDIR/sedona-ref-$$"`), never in place. Document the exact
  command at the top of each test file, as `crates/sedona/tests/differential.rs` does.
* **End to end**: `scripts/sedonac-gate.sh` compiles `src/kits/dir.xml`, then
  `scode/x86-test.xml`, `scode/platUnix.xml`, `apps/test.sax`, `apps/platUnix.sax` with
  the Rust `sedonac` in a scratch Sedona home, compares everything with
  `testdata/golden`, and runs the Rust VM on the produced `x86-test.scode -test`.
* **Gates** (`tests/kit_gate.rs`, `tests/scode_gate.rs`, `tests/gate_*.rs`; slow ones
  `#[ignore]` with a note):
  - `kit_gate.rs`: compile every kit of `src/kits` in dependency order into a temporary
    Sedona home (copy `lib/sedona.properties`; `-outDir`), then compare every zip entry
    with `testdata/golden/kits` (only `buildHost` / `buildTime` in `manifest.xml` may
    differ) and the manifests with `testdata/golden/manifests`;
  - `scode_gate.rs`: compile `scode/*.xml` against the golden kits → byte-identical to
    `testdata/golden/scode` (this one only needs the IR reader + image pipeline, so it can
    pass before the kit pipeline is done);
  - `gate_apps.rs`: `apps/*.sax` → `.sab` identical to `testdata/golden/apps`, and
    `.sab` → `.sax` identical to the original's output (recorded by the harness);
  - `gate_compile_dir.rs` (`CompileDir`), `gate_docs.rs` (`TableOfContents`,
    `CheckHtmlLinks`), `gate_platform.rs` (platform staging), `gate_test_suite.rs`
    (`sedonac -test`, above): each compares with outputs recorded from the original.

  The gates need `sedona::env` pointed at the temporary home; keep that setup in
  `tests/common/`.
* **`tests/deep_nesting.rs`**: the binary on deeply nested source (Java's caught
  `StackOverflowError`, see §2), a closed stdout pipe and an absolute `<target name>`.

---

## 6. Parallel work plan and ownership

### Ownership

Three agents now work in parallel. Each owns the files listed for it and edits no other
file. "Designated body" means the agent may replace that one function's `todo!` body (and
add private helpers right next to it) in a shared file, nothing else in that file.

**(a) Parser** -- tokenizer, `Parser`, the `Parse` step.

* `src/parser/mod.rs`, `src/parser/tokenizer.rs`, `src/parser/parser.rs`
  (`src/parser/token.rs` is done; (a) may fix it)
* `src/steps/parse.rs`
* `src/ast/ast_writer.rs`
* designated bodies: `Namespace::expr_to_string`, `Namespace::expr_max_stack`
  (`src/ast/expr.rs`), the `Stmt.maxStack` body in `src/ast/block.rs`,
  `Namespace::slot_def_to_string` (`src/ast/slot_def.rs`)
* tests: `tests/tokenizer_test.rs`, `tests/parser_test.rs`, `tests/java/GenParser.java`,
  `tests/data/parser/`
* The public `Parser` API that (b) and (c) call is frozen as declared in `parser.rs`
  (`from_file`, `from_stream`, `from_source`, `parse`, `read_tokens`, `consume`,
  `consume_expected`, `consume_id`, `verify`, `type_`, `try_type`, `literal`,
  `type_flags`, `slot_flags`, `array_initializer`, `array_literal`, `err`, `cur_token`,
  `peek_token`, fields `curt` / `peekt` / `cur_is_newline` / `loc`). (a) may add
  methods and private fields, must not change these signatures, and must keep the
  `pub(crate)` visibility `IrReader` relies on.

**(b) IR** -- `IrReader`, `IrWriter`, and what `ReadKits` needs from them.

* `src/ir/ir_reader.rs`, `src/ir/ir_writer.rs`
* designated bodies: `IrKit::dump` (`src/ir/ir_kit.rs`), `IrType::dump`
  (`src/ir/ir_type.rs`), `IrSlot::dump` (`src/ir/ir_slot.rs`)
* tests: `tests/ir_roundtrip.rs`, `tests/java/GenIr.java`, `tests/data/ir/`
* `IrReader` extends `Parser` in Java; it uses (a)'s API above and is testable once (a)
  lands `read_tokens` / `consume*` / `type_` / `literal`. Until then (b) writes
  `IrWriter` and the reader against the frozen signatures. `read_type(kit)` is the
  entry point (c)'s `ReadKits` calls; its signature is frozen.

**(c) Namespace and kit loading** -- the steps that load kits into the namespace, and
`Main`.

* `src/steps/init_kit_compile.rs`, `src/steps/read_kits.rs`,
  `src/steps/resolve_depends.rs`, `src/steps/resolve_includes.rs`,
  `src/steps/order_types.rs` (the shared `order` function), `src/steps/order_ir_types.rs`,
  `src/steps/resolve_types.rs` (only the parts `ResolveIR` inherits: `resolveType`,
  `resolveArrayLen`, ... as `pub(crate)` functions; `ResolveTypes.run` itself stays
  `todo!`), `src/steps/resolve_ir.rs`, `src/steps/init_image_compile.rs` (with the
  functions `InitStagePlatform` / `StageNatives` inherit)
* `src/ir/ir_flat.rs` (created by `OrderIrTypes`, resolved by `ResolveIR`)
* `src/util/var_resolver.rs` (used by `InitKitCompile`)
* `src/cli.rs`, `src/main.rs` (`Main`)
* tests: `tests/kit_loading.rs`, `tests/cli.rs`, `tests/common/` (temporary Sedona home
  setup, later used by the gates), `tests/java/GenNamespace.java`, `tests/data/namespace/`

**Shared -- nobody edits without reporting it** (in the final report, with the reason and
the exact change; additive, minimal):

* `Cargo.toml` (dependencies), `DESIGN.md`
* `src/lib.rs`, `src/compiler.rs`, `src/compiler_step.rs`, `src/compiler_log.rs`,
  `src/compiler_exception.rs`, `src/location.rs`, `src/source_file.rs`
* `src/namespace/*` (all files)
* `src/ast/*` except `ast_writer.rs` and the designated bodies above
* `src/ir/mod.rs`, `src/ir/ir_addressable.rs`, `src/ir/ir_field.rs`, `src/ir/ir_kit.rs`,
  `src/ir/ir_method.rs`, `src/ir/ir_op.rs`, `src/ir/ir_primitive.rs`, `src/ir/ir_slot.rs`,
  `src/ir/ir_type.rs`, `src/ir/ir_vtable.rs` (except the designated `dump` bodies)
* `src/scode/*`, `src/platform/*`, `src/translate/*`
* `src/util/mod.rs`, `src/util/java_map.rs`, `src/steps/mod.rs`, `tests/data_model.rs`

**Not owned in this phase -- nobody edits**: every other step (`src/steps/*` not listed
above), `src/analysis/*`, `src/asm/*`, `src/gen/*`, `src/util/{java_sort, doc_parser,
c_str_gen, scode_gen, scode_parser, scode_validator}.rs`. Their types are part of the
contract; their bodies belong to the later tracks below.

If two agents need the same shared change (a missing accessor, say), the one that needs
it first makes it additively and reports it; the other one rebases on it. Nobody renames
or changes the signature of anything in a shared file.

### Later tracks

| Track | Scope | Depends on | Verified by |
|---|---|---|---|
| **C. Front end** | `MountAstIntoNamespace`, `ResolveTypes.run`, `OrderAstTypes`, `Inherit`, `InstanceInit`, `Normalize`, `ResolveExpr`, `ConstFolding`, `ResolveFacets`, `CheckErrors`, `NormalizeExpr`, `ResolveNatives`, `StaticAnalysis` + `analysis/*` | (a), (c) | error corpus, `ExprTest`, `DeadCodeTest`, `DefiniteAssignmentTest` |
| **D. Kit back end** | `asm/*`, `Assemble`, `BuildManifest`, `OptimizeIr`, `WriteKit`, `WriteDoc`, `WriteMd`, `util::DocParser` | C | kit + manifest gate |
| **E. Image** | `FilterTestClasses`, `AssignSlotIds`, `OrderStaticInits` (+ `util::java_sort`), `FieldLayout`, `VTableLayout`, `InlineConsts`, `FindTestCases`, `Generate`, `gen/*`, `WriteImage` | (b), (c) | scode gate |
| **F. Edges** | `ConvertAppFile` (reuses `sedona::offline`), `CompileDir`, `cli` `-test`, `InitStagePlatform`, `StageNatives`, `GenNativeTable`, `StagePlatform`, `TableOfContents`, `CheckHtmlLinks`, `util` tools | (c) | app gate; platform staging vs the original's output |

(a) + (b) + (c) then E are the critical path to the first gate (scode); C and D lead to
the kit gate. `FieldLayout` is owned by E; D coordinates with E for its kit-pipeline use.
