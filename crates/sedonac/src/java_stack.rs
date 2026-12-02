//! Emulation of the JVM's `StackOverflowError` for deeply nested source.
//!
//! The original parser and AST passes recurse once per nesting level.  On input nested
//! deeply enough the JVM throws `java.lang.StackOverflowError`, which `Main.doMain` catches
//! (`catch (Throwable e)`): "Internal compiler error", the stack trace, exit code 1.  A Rust
//! stack overflow cannot be caught; it aborts the process.  So the port
//!
//! - runs the compiler on a thread with a very big stack ([`crate::cli::MAIN_STACK_SIZE`]),
//!   so Rust never runs out of stack where the JVM does not, in debug or release builds;
//! - counts the recursion depth at the places where the JVM overflows first for the usual
//!   shapes of deep input, and throws the Java error (a panic, see `DESIGN.md`, "Errors")
//!   when the depth passes the JVM's limit.
//!
//! The limits were measured with the original `sedonac` on Java 21 (Temurin 21.0.10, macOS
//! aarch64, default 2 MB thread stack, no `-Xss`): a kit with one method whose body is the
//! nested construct, bisected to the depth where `StackOverflowError` first appears.  They
//! are approximate: the JVM's limit moves by a few levels between runs (JIT-compiled frames
//! are smaller than interpreted ones), it depends on the JVM, its options and the platform,
//! and other shapes of nesting overflow the JVM at other depths (those only rely on the big
//! stack, so the port compiles them where the JVM might fail).
//!
//! | Shape | Where Java overflows | Java limit (measured) | Guard |
//! |---|---|---|---|
//! | `((((1))))` nested parentheses | `Parser.expr` recursion | ~1085 levels (1077 ok, 1093 fails) | [`PARSER_EXPR`] |
//! | `!!!...!zzz` (an error: the passes stop before `CodeAsm`) | `Parser.unaryExpr` / `parenExpr` | ~5558 levels (5554 ok, 5562 fails) | [`PARSER_UNARY_EXPR`] |
//! | nested `if (true) { ... }` with an error inside | `Parser.stmt` / `ifStmt` / `stmtOrBlock` | ~3105 levels (3102 ok, 3109 fails) | [`PARSER_STMT`] |
//! | `a+a+...+a` (left-deep binary chain) | `CodeAsm.expr` / `binary` | ~4573 terms (4569 ok, 4577 fails) | [`CODE_ASM_EXPR`] |
//! | `!!!...!true` | `CodeAsm.expr` / `unary` | ~4900 levels (flaky from ~4880) | [`CODE_ASM_EXPR`] (counts calls, not frame bytes, so it throws from 4572) |
//! | the same chain with an error in it (the passes stop before `CodeAsm`) | `Expr.walk` | ~14008 terms (14000 ok, 14015 fails) | [`WALK_EXPR`] |
//! | `if (true) { if (true) { ... } }` | `ControlFlowGraph.stmt` / `ifStmt` / `block` | ~2464 levels (2460 ok, 2468 fails) | [`CFG_STMT`] |
//!
//! Java's stack trace (1024 frames) is not reproduced: the port prints the throwable's
//! `toString()`, `java.lang.StackOverflowError` (it has no message).

use std::cell::Cell;
use std::thread::LocalKey;

/// The panic payload: `StackOverflowError.toString()`.
pub const STACK_OVERFLOW_ERROR: &str = "java.lang.StackOverflowError";

/// A recursion depth counter for one guarded function, with the depth at which the JVM
/// overflows.
pub struct Counter {
    depth: &'static LocalKey<Cell<usize>>,
    /// The deepest depth that still works; one more throws `StackOverflowError`.
    pub max: usize,
}

thread_local! {
    static PARSER_STMT_DEPTH: Cell<usize> = const { Cell::new(0) };
    static PARSER_UNARY_EXPR_DEPTH: Cell<usize> = const { Cell::new(0) };
    static PARSER_EXPR_DEPTH: Cell<usize> = const { Cell::new(0) };
    static CODE_ASM_EXPR_DEPTH: Cell<usize> = const { Cell::new(0) };
    static WALK_EXPR_DEPTH: Cell<usize> = const { Cell::new(0) };
    static CFG_STMT_DEPTH: Cell<usize> = const { Cell::new(0) };
}

/// `Parser.expr()` nesting.  `return ((...(1)...))` with n parentheses nests n + 1 calls;
/// Java fails from n = ~1085.
pub static PARSER_EXPR: Counter = Counter { depth: &PARSER_EXPR_DEPTH, max: 1085 };

/// `Parser.stmt()` nesting.  n nested `if (true) { ... }` around a statement nest n + 1
/// calls; Java fails from n = ~3105.
pub static PARSER_STMT: Counter = Counter { depth: &PARSER_STMT_DEPTH, max: 3105 };

/// `Parser.unaryExpr()` nesting.  `!!...!x` with n `!`s nests n + 1 calls; Java fails from
/// n = ~5558.
pub static PARSER_UNARY_EXPR: Counter = Counter { depth: &PARSER_UNARY_EXPR_DEPTH, max: 5558 };

/// `CodeAsm.expr(expr)` nesting.  `return a+a+...+a` with n terms nests n calls; Java fails
/// from n = ~4573.
pub static CODE_ASM_EXPR: Counter = Counter { depth: &CODE_ASM_EXPR_DEPTH, max: 4572 };

/// `Expr.walk(visitor)` nesting (every AST pass).  `return a+...+a+zzz` with n `a`s nests
/// n + 1 calls; Java fails from n = ~14008.
pub static WALK_EXPR: Counter = Counter { depth: &WALK_EXPR_DEPTH, max: 14008 };

/// `ControlFlowGraph.stmt(...)` nesting.  n nested `if (true) { ... }` nest n calls; Java
/// fails from n = ~2464.
pub static CFG_STMT: Counter = Counter { depth: &CFG_STMT_DEPTH, max: 2463 };

/// One level of a guarded recursion: entered with [`enter`], left when dropped (also while
/// unwinding).
#[must_use]
pub struct Level {
    depth: &'static LocalKey<Cell<usize>>,
}

/// Enter one level of `counter`'s recursion; past its limit, throw Java's
/// `StackOverflowError`.
pub fn enter(counter: &'static Counter) -> Level {
    let depth = counter.depth.with(|d| {
        let n = d.get() + 1;
        d.set(n);
        n
    });
    let level = Level { depth: counter.depth };
    if depth > counter.max {
        // `level` is dropped while unwinding, so the count stays balanced
        std::panic::panic_any(STACK_OVERFLOW_ERROR.to_string());
    }
    level
}

impl Drop for Level {
    fn drop(&mut self) {
        self.depth.with(|d| d.set(d.get().saturating_sub(1)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    thread_local! {
        static TEST_DEPTH: Cell<usize> = const { Cell::new(0) };
    }
    static TEST: Counter = Counter { depth: &TEST_DEPTH, max: 3 };

    fn recurse(n: usize) {
        let _l = enter(&TEST);
        if n > 1 {
            recurse(n - 1);
        }
    }

    #[test]
    fn throws_past_the_limit_and_stays_balanced() {
        recurse(3);
        assert_eq!(TEST_DEPTH.with(Cell::get), 0);
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        let r = std::panic::catch_unwind(|| recurse(4));
        std::panic::set_hook(prev);
        let payload = r.expect_err("no StackOverflowError");
        assert_eq!(payload.downcast_ref::<String>().map(String::as_str), Some(STACK_OVERFLOW_ERROR));
        assert_eq!(TEST_DEPTH.with(Cell::get), 0);
        recurse(3);
    }
}
