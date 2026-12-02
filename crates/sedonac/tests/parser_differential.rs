//! Differential tests of the front end (Tokenizer, Parser, AST `toString` / `maxStack` /
//! `AstWriter`) against the original `sedonac.jar`.
//!
//! The expected data under `tests/data/parser` was produced by `tests/java/GenParser.java`
//! running the original classes on Java 21 (from the repository root):
//!
//! ```sh
//! find src/kits -name '*.sedona' | sort > /tmp/sedonafiles.txt
//! javac -cp reference/sedona/lib/sedonac.jar:reference/sedona/lib/sedona.jar \
//!       -d /tmp/genparser crates/sedonac/tests/java/GenParser.java
//! java -Dsedona.home=. \
//!      -cp reference/sedona/lib/sedonac.jar:reference/sedona/lib/sedona.jar:/tmp/genparser \
//!      GenParser . crates/sedonac/tests/data/parser /tmp/sedonafiles.txt [/tmp/parser-full]
//! ```
//!
//! For every `.sedona` file under `src/kits`, with doc comments off and on, the harness
//! dumps the tokens, the parse errors, the full AST (every type, slot, facet, statement and
//! expression with its location, type, `toString()` and `maxStack()`), and the `AstWriter`
//! output.  Only the SHA-1 of each dump is checked in (`ast.sha1`; the dumps total ~70 MB);
//! on a mismatch this test writes its own dump next to the build output and, if the
//! `SEDONAC_PARSER_FULL` environment variable names the directory the harness wrote its full
//! dumps to (the optional last argument), prints the first differing line.
//!
//! `malformed.txt` holds sources with lexical and syntax errors; `malformed.out` is the
//! full Java dump for each (error messages, locations, thrown exceptions, partial ASTs).

use sedona::util::{java, sha1};
use sedonac::ast::{BlockId, ExprId, ExprKind, FacetDef, KitDef, LiteralValue, SlotDefKind, StmtId, StmtKind, TypeDefId};
use sedonac::compiler::Compiler;
use sedonac::compiler_exception::CompilerError;
use sedonac::location::Location;
use sedonac::namespace::{ArrayLen, TypeRef};
use sedonac::parser::token::{Token, TokenValue};
use sedonac::parser::{Parser, Tokenizer};
use sedonac::ast::AstWriter;
use std::fmt::Write as _;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};

fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/parser")
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Silence the panics that stand for Java exceptions (they are caught and dumped).
fn quiet_java_panics() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let msg = panic_message(info.payload());
        if !msg.starts_with("java.") {
            default(info);
        }
    }));
}

fn panic_message(p: &(dyn std::any::Any + Send)) -> String {
    if let Some(s) = p.downcast_ref::<String>() {
        s.clone()
    } else if let Some(s) = p.downcast_ref::<&str>() {
        s.to_string()
    } else {
        "?".to_string()
    }
}

/// Run `f`; a panic standing for a Java exception becomes `"!<class>"`.
fn catch_java<F: FnOnce() -> String>(f: F) -> String {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(s) => s,
        Err(p) => {
            let msg = panic_message(&*p);
            let class = msg.split(':').next().unwrap_or("").to_string();
            assert!(class.starts_with("java."), "unexpected panic: {}", msg);
            format!("!{}", class)
        }
    }
}

/// `GenParser.esc`, one UTF-16 unit at a time.
fn esc(s: &str) -> String {
    let mut b = String::with_capacity(s.len());
    for u in s.encode_utf16() {
        match u {
            0x5c => b.push_str("\\\\"),
            0x0a => b.push_str("\\n"),
            0x09 => b.push_str("\\t"),
            0x0d => b.push_str("\\r"),
            0x20..=0x7e => b.push(u as u8 as char),
            _ => write!(b, "\\u{:04x}", u).unwrap(),
        }
    }
    b
}

fn str_opt(s: Option<&str>) -> String {
    match s {
        None => "null".to_string(),
        Some(s) => format!("\"{}\"", esc(s)),
    }
}

fn loc(l: Option<&Location>) -> String {
    match l {
        None => "null".to_string(),
        Some(l) => format!("{}:{}:{}", l.file.as_deref().unwrap_or("null"), l.line, l.col),
    }
}

fn ind(sb: &mut String, indent: usize) -> &mut String {
    for _ in 0..indent {
        sb.push_str("  ");
    }
    sb
}

fn simple_name(class: &str) -> &str {
    class.rsplit('.').next().unwrap_or(class)
}

struct Dumper<'a> {
    c: &'a Compiler,
}

impl Dumper<'_> {
    fn ty(&self, t: Option<TypeRef>) -> String {
        let ns = &self.c.ns;
        let t = match t {
            None => return "null".to_string(),
            Some(t) => t,
        };
        match t {
            TypeRef::Primitive(_) => format!("P:{}", ns.t(t)),
            TypeRef::Unresolved(id) => {
                let u = &ns.unresolved[id.index()];
                format!("U:{}@{}", u.name, loc(u.loc.as_ref()))
            }
            TypeRef::Array(id) => {
                let a = ns.array(id);
                let len = match a.len {
                    None => "null".to_string(),
                    Some(l) => match ns.array_len(l) {
                        ArrayLen::Literal(v) => format!("L{}", v),
                        ArrayLen::Unresolved(s) => format!("U{}", s),
                        ArrayLen::Define(_) => "?sedonac.namespace.ArrayType$DefineLen".to_string(),
                    },
                };
                format!("A[{};{};{}@{}]", self.ty(Some(a.of)), len, a.is_const, loc(a.loc.as_ref()))
            }
            TypeRef::Stub(_) => format!("?sedonac.namespace.StubType:{}", ns.t(t)),
            TypeRef::Def(_) => format!("?sedonac.ast.TypeDef:{}", ns.t(t)),
            TypeRef::Ir(_) => format!("?sedonac.ir.IrType:{}", ns.t(t)),
        }
    }

    fn value(&self, v: &LiteralValue) -> String {
        match v {
            LiteralValue::Null => "null".to_string(),
            LiteralValue::Bool(b) => format!("Z{}", b),
            LiteralValue::Int(i) => format!("I{}", i),
            LiteralValue::Long(l) => format!("J{}", l),
            LiteralValue::Float(f) => {
                format!("F{:x}/{}", sedonac::ast::expr::float_to_int_bits(*f), java::float_to_string(*f))
            }
            LiteralValue::Double(d) => {
                format!("D{:x}/{}", sedonac::ast::expr::double_to_long_bits(*d), java::double_to_string(*d))
            }
            LiteralValue::Str(s) => format!("S{}", esc(s)),
            LiteralValue::Buf(b) => format!("B{}", b),
            LiteralValue::Type(t) => format!("T{}", self.ty(Some(*t))),
            LiteralValue::Array(a) => {
                let items: Vec<String> = a.iter().map(|x| self.value(x)).collect();
                format!("[{}]", items.join(","))
            }
            LiteralValue::Slot(_) => "?sedonac.namespace.Slot".to_string(),
            LiteralValue::Expr(_) => "?sedonac.ast.Expr$Literal".to_string(),
        }
    }

    fn tok_value(v: &TokenValue) -> String {
        match v {
            TokenValue::None => "null".to_string(),
            TokenValue::Int(i) => format!("I{}", i),
            TokenValue::Long(l) => format!("J{}", l),
            TokenValue::Float(f) => format!("F{:x}/{}", sedonac::ast::expr::float_to_int_bits(*f), java::float_to_string(*f)),
            TokenValue::Double(d) => format!("D{:x}/{}", sedonac::ast::expr::double_to_long_bits(*d), java::double_to_string(*d)),
            TokenValue::Str(s) => format!("S{}", esc(s)),
            TokenValue::Buf(b) => format!("B{}", b),
        }
    }

    fn tok(t: &Token) -> String {
        let s = match t.to_string_checked() {
            Ok(s) => esc(&s),
            Err(e) => format!("!{}", e.class),
        };
        format!("{} {} {} {}", t.type_, loc(Some(&t.loc)), Dumper::tok_value(&t.value), s)
    }

    fn facets(&self, sb: &mut String, indent: usize, facets: &[FacetDef]) {
        for f in facets {
            writeln!(ind(sb, indent), "facet {} {}", loc(Some(&f.loc)), f.name).unwrap();
            self.expr(sb, indent + 1, Some(f.val));
        }
    }

    fn type_def(&self, sb: &mut String, t: TypeDefId) {
        let ns = &self.c.ns;
        let d = ns.ast.type_def(t);
        writeln!(
            sb,
            "type {} flags={:x} name={} qname={} base={} id={} doc={}",
            loc(Some(d.loc())),
            d.flags,
            d.name,
            d.qname,
            self.ty(d.base),
            d.id,
            str_opt(d.doc.as_deref())
        )
        .unwrap();
        self.facets(sb, 1, &d.node.facet_defs);
        for s in &d.slots {
            let s = match s {
                sedonac::namespace::SlotRef::Def(s) => *s,
                other => panic!("not a SlotDef: {:?}", other),
            };
            let sd = ns.ast.slot(s);
            let kind = if matches!(sd.kind, SlotDefKind::Field(_)) { "field" } else { "method" };
            writeln!(
                sb,
                "  {} {} flags={:x} name={} qname={} doc={}",
                kind,
                loc(Some(sd.loc())),
                sd.flags,
                sd.name,
                sd.qname,
                str_opt(sd.doc.as_deref())
            )
            .unwrap();
            self.facets(sb, 2, &sd.node.facet_defs);
            let str = match ns.try_slot_def_to_string(s) {
                Ok(s) => esc(&s),
                Err(e) => format!("!{}", e.class),
            };
            writeln!(sb, "    toString {}", str).unwrap();
            match &sd.kind {
                SlotDefKind::Field(f) => {
                    writeln!(sb, "    type={} ctorLengthParam={}", self.ty(Some(f.ty)), f.ctor_length_param).unwrap();
                    sb.push_str("    init\n");
                    self.expr(sb, 3, f.init);
                    match f.ctor_args {
                        None => sb.push_str("    ctorArgs null\n"),
                        Some(list) => {
                            let args = ns.ast.expr_list(list);
                            writeln!(sb, "    ctorArgs {}", args.len()).unwrap();
                            for a in args {
                                self.expr(sb, 3, Some(*a));
                            }
                        }
                    }
                }
                SlotDefKind::Method(m) => {
                    writeln!(sb, "    ret={}", self.ty(Some(m.ret))).unwrap();
                    for p in &m.params {
                        let p = ns.ast.param(*p);
                        writeln!(sb, "    param {} index={} type={} name={}", loc(Some(&p.loc)), p.index, self.ty(Some(p.ty)), p.name)
                            .unwrap();
                    }
                    self.block(sb, 2, m.code);
                }
            }
        }
    }

    fn block(&self, sb: &mut String, indent: usize, b: Option<BlockId>) {
        let ns = &self.c.ns;
        let b = match b {
            None => {
                ind(sb, indent).push_str("block null\n");
                return;
            }
            Some(b) => b,
        };
        let blk = ns.ast.block(b);
        let ms = catch_java(|| ns.block_max_stack(b).to_string());
        writeln!(ind(sb, indent), "block {} n={} maxStack={}", loc(Some(&blk.loc)), blk.stmts.len(), ms).unwrap();
        for s in &blk.stmts {
            self.stmt(sb, indent + 1, Some(*s));
        }
    }

    fn stmt(&self, sb: &mut String, indent: usize, s: Option<StmtId>) {
        let ns = &self.c.ns;
        let s = match s {
            None => {
                ind(sb, indent).push_str("stmt null\n");
                return;
            }
            Some(s) => s,
        };
        let st = ns.ast.stmt(s);
        writeln!(
            ind(sb, indent),
            "stmt {} {} {} label={}",
            st.id,
            simple_name(st.kind.class_name()),
            loc(Some(&st.loc)),
            str_opt(st.label.as_deref())
        )
        .unwrap();
        let i = indent + 1;
        match &st.kind {
            StmtKind::ExprStmt { expr } => self.expr(sb, i, Some(*expr)),
            StmtKind::LocalDef(l) => {
                writeln!(ind(sb, i), "local type={} name={}", self.ty(Some(l.ty)), l.name).unwrap();
                self.expr(sb, i, l.init);
            }
            StmtKind::Return { expr, .. } => self.expr(sb, i, *expr),
            StmtKind::If { cond, true_block, false_block } => {
                self.expr(sb, i, Some(*cond));
                self.block(sb, i, Some(*true_block));
                self.block(sb, i, *false_block);
            }
            StmtKind::For { init, cond, update, block } => {
                self.stmt(sb, i, *init);
                self.expr(sb, i, *cond);
                self.expr(sb, i, *update);
                self.block(sb, i, Some(*block));
            }
            StmtKind::Foreach { local, array, length, block } => {
                self.stmt(sb, i, Some(*local));
                self.expr(sb, i, Some(*array));
                self.expr(sb, i, *length);
                self.block(sb, i, Some(*block));
            }
            StmtKind::While { cond, block } | StmtKind::DoWhile { cond, block } => {
                self.expr(sb, i, *cond);
                self.block(sb, i, Some(*block));
            }
            StmtKind::Assert { cond } => self.expr(sb, i, Some(*cond)),
            StmtKind::Goto { dest_label, .. } => {
                writeln!(ind(sb, i), "dest={}", dest_label).unwrap();
            }
            StmtKind::Switch { cond, cases, default_block } => {
                self.expr(sb, i, Some(*cond));
                for c in cases {
                    writeln!(ind(sb, i), "case {}", loc(Some(&c.loc))).unwrap();
                    self.expr(sb, i + 1, Some(c.label));
                    self.block(sb, i + 1, c.block);
                }
                ind(sb, i).push_str("default\n");
                self.block(sb, i + 1, *default_block);
            }
            StmtKind::Break | StmtKind::Continue => {}
        }
    }

    fn expr(&self, sb: &mut String, indent: usize, e: Option<ExprId>) {
        let ns = &self.c.ns;
        let e = match e {
            None => {
                ind(sb, indent).push_str("expr null\n");
                return;
            }
            Some(e) => e,
        };
        let x = ns.ast.expr(e);
        let str = catch_java(|| match ns.try_expr_to_string(e) {
            Ok(s) => esc(&s),
            Err(ex) => format!("!{}", ex.class),
        });
        let ms = catch_java(|| ns.expr_max_stack(e).to_string());
        writeln!(
            ind(sb, indent),
            "expr {} {} {} type={} leave={} maxStack={} str={}",
            x.id,
            simple_name(x.kind.class_name()),
            loc(Some(&x.loc)),
            self.ty(x.ty),
            x.leave,
            ms,
            str
        )
        .unwrap();
        let i = indent + 1;
        match &x.kind {
            ExprKind::Literal { value } => {
                writeln!(ind(sb, i), "value {}", self.value(value)).unwrap();
            }
            ExprKind::Unary { op, operand } => {
                writeln!(ind(sb, i), "op {}", Dumper::tok(op)).unwrap();
                self.expr(sb, i, Some(*operand));
            }
            ExprKind::Binary { op, lhs, rhs } => {
                writeln!(ind(sb, i), "op {}", Dumper::tok(op)).unwrap();
                self.expr(sb, i, Some(*lhs));
                self.expr(sb, i, Some(*rhs));
            }
            ExprKind::Cond { op, operands } => {
                writeln!(ind(sb, i), "op {}", Dumper::tok(op)).unwrap();
                for o in operands {
                    self.expr(sb, i, Some(*o));
                }
            }
            ExprKind::Ternary { cond, true_expr, false_expr } => {
                self.expr(sb, i, Some(*cond));
                self.expr(sb, i, Some(*true_expr));
                self.expr(sb, i, Some(*false_expr));
            }
            ExprKind::Name(_) | ExprKind::Param { .. } | ExprKind::Local { .. } | ExprKind::Field { .. } | ExprKind::Call { .. } => {
                let n = x.kind.name_expr().unwrap();
                writeln!(ind(sb, i), "name {} safeNav={}", esc(&n.name), n.safe_nav).unwrap();
                self.expr(sb, i, n.target);
                if let ExprKind::Call { args, .. } = &x.kind {
                    let args = ns.ast.expr_list(*args);
                    writeln!(ind(sb, i), "args {}", args.len()).unwrap();
                    for a in args {
                        self.expr(sb, i, Some(*a));
                    }
                }
            }
            ExprKind::Index { target, index } => {
                self.expr(sb, i, Some(*target));
                self.expr(sb, i, Some(*index));
            }
            ExprKind::Cast { target } => self.expr(sb, i, Some(*target)),
            ExprKind::New { of, array_length } => {
                writeln!(ind(sb, i), "of {}", self.ty(Some(*of))).unwrap();
                self.expr(sb, i, *array_length);
            }
            ExprKind::Delete { target } => self.expr(sb, i, Some(*target)),
            _ => {}
        }
    }

    /// `types[i].write(out)` with the `Object.toString()` hashes normalized.
    fn writer(&self, sb: &mut String, t: TypeDefId) {
        let mut out = AstWriter::new();
        let ex = match self.c.ns.try_write_type_def(&mut out, t) {
            Ok(()) => None,
            Err(e) => Some(e.class),
        };
        let text = normalize_object_strings(&out.out);
        let lines: Vec<&str> = text.split('\n').collect();
        for (j, line) in lines.iter().enumerate() {
            if j < lines.len() - 1 || !line.is_empty() {
                writeln!(sb, "w {}", esc(line)).unwrap();
            }
        }
        if let Some(ex) = ex {
            writeln!(sb, "w! {}", ex).unwrap();
        }
    }
}

/// `replaceAll("(sedonac\\.ast\\.Stmt\\$[A-Za-z]+)@[0-9a-f]+", "$1@?")`
fn normalize_object_strings(s: &str) -> String {
    const PREFIX: &str = "sedonac.ast.Stmt$";
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find(PREFIX) {
        let after = &rest[i + PREFIX.len()..];
        let name_len = after.bytes().take_while(|b| b.is_ascii_alphabetic()).count();
        let tail = &after[name_len..];
        let hex_len = if let Some(t) = tail.strip_prefix('@') { t.bytes().take_while(|b| b.is_ascii_hexdigit()).count() } else { 0 };
        if name_len > 0 && hex_len > 0 {
            out.push_str(&rest[..i + PREFIX.len() + name_len]);
            out.push_str("@?");
            rest = &tail[1 + hex_len..];
        } else {
            out.push_str(&rest[..i + PREFIX.len()]);
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

fn new_compiler(kit: &str, doc: bool) -> Compiler {
    let mut c = Compiler::new();
    c.doc = doc;
    let mut k = KitDef::new(Location::from_string("kit.xml"));
    k.name = kit.to_string();
    c.ast = Some(c.ns.ast.add_kit(k));
    c
}

fn thrown(e: &CompilerError) -> String {
    match e {
        CompilerError::Compiler(ce) => format!("CompilerException {} {}", loc(ce.location.as_ref()), esc(&ce.msg)),
        CompilerError::Java(e) => e.class.to_string(),
    }
}

fn errors(sb: &mut String, c: &Compiler) {
    for e in c.errors() {
        writeln!(sb, "err {} {}", loc(e.location.as_ref()), esc(&e.msg)).unwrap();
    }
}

/// `GenParser.dumpSource`
fn dump_source(sb: &mut String, kit: &str, filename: &str, source: &str, doc: bool) {
    // tokens
    let mut c = new_compiler(kit, doc);
    let mut t = Tokenizer::new(Some(&c), filename, source.encode_utf16().collect());
    match t.tokenize(&mut c) {
        Ok(toks) => {
            for tok in &toks {
                writeln!(sb, "tok {}", Dumper::tok(tok)).unwrap();
            }
            sb.push_str("tokens ok\n");
        }
        Err(e) => writeln!(sb, "tokens thrown {}", thrown(&e)).unwrap(),
    }
    errors(sb, &c);

    // parse
    let mut c = new_compiler(kit, doc);
    let bytes = source.as_bytes().to_vec();
    let types = {
        let r = Parser::from_stream(&mut c, &Location::from_string(filename), &mut &bytes[..]).and_then(|mut p| p.parse());
        match r {
            Ok(types) => {
                sb.push_str("parse ok\n");
                Some(types)
            }
            Err(e) => {
                writeln!(sb, "parse thrown {}", thrown(&e)).unwrap();
                None
            }
        }
    };
    errors(sb, &c);
    let types = match types {
        None => return,
        Some(t) => t,
    };

    let d = Dumper { c: &c };
    for t in &types {
        d.type_def(sb, *t);
    }
    for t in &types {
        d.writer(sb, *t);
    }
}

/// The first line where `a` and `b` differ (for failure messages).
fn first_diff(a: &str, b: &str) -> String {
    for (i, (x, y)) in a.lines().zip(b.lines()).enumerate() {
        if x != y {
            return format!("line {}:\n  java: {}\n  rust: {}", i + 1, x, y);
        }
    }
    let (na, nb) = (a.lines().count(), b.lines().count());
    if na == nb {
        "same text (the digest in ast.sha1 is stale?)".to_string()
    } else {
        format!("lengths differ: java {} lines, rust {} lines", na, nb)
    }
}

fn hex(d: &[u8]) -> String {
    d.iter().map(|b| format!("{:02x}", b)).collect()
}

#[test]
fn ast_dumps_of_all_kits() {
    quiet_java_panics();
    let digests = std::fs::read_to_string(data_dir().join("ast.sha1")).expect("ast.sha1");
    let full_dir = std::env::var_os("SEDONAC_PARSER_FULL").map(PathBuf::from);
    let out_dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("parser-dumps");
    let mut failures = Vec::new();
    let mut count = 0;
    for line in digests.lines() {
        let parts: Vec<&str> = line.split(' ').collect();
        let (file, kit, doc, expected) = (parts[0], parts[1], parts[2] == "true", parts[3]);
        let bytes = std::fs::read(repo_root().join(file)).unwrap_or_else(|e| panic!("{}: {}", file, e));
        // decoded like Tokenizer.readFile (never yields a lone surrogate, so lossless)
        let source = String::from_utf16_lossy(&sedonac::parser::tokenizer::decode_utf8_java(&bytes));
        let mut sb = String::new();
        writeln!(sb, "== file {} kit {} doc {}", file, kit, doc).unwrap();
        dump_source(&mut sb, kit, file, &source, doc);
        count += 1;
        let actual = hex(&sha1::sha1(sb.as_bytes()));
        if actual != expected {
            std::fs::create_dir_all(&out_dir).unwrap();
            let name = format!("{}.{}.txt", file.replace('/', "_"), doc);
            std::fs::write(out_dir.join(&name), &sb).unwrap();
            let mut msg = format!("{} doc={}: dump differs (rust dump: {})", file, doc, out_dir.join(&name).display());
            if let Some(dir) = &full_dir {
                // find the section in the Java full dump
                let header = format!("== file {} kit {} doc {}\n", file, kit, doc);
                for entry in std::fs::read_dir(dir).unwrap() {
                    let text = std::fs::read_to_string(entry.unwrap().path()).unwrap();
                    if let Some(i) = text.find(&header) {
                        let rest = &text[i..];
                        let end = rest[header.len()..].find("\n== file ").map(|j| j + header.len() + 1).unwrap_or(rest.len());
                        msg.push('\n');
                        msg.push_str(&first_diff(&rest[..end], &sb));
                    }
                }
            }
            failures.push(msg);
        }
    }
    assert_eq!(count, 618, "number of dumped sources");
    assert!(failures.is_empty(), "{} of {} dumps differ:\n{}", failures.len(), count, failures.join("\n"));
}

#[test]
fn malformed_sources() {
    quiet_java_panics();
    let text = std::fs::read_to_string(data_dir().join("malformed.txt")).expect("malformed.txt");
    let expected = std::fs::read_to_string(data_dir().join("malformed.out")).expect("malformed.out");

    let mut sb = String::new();
    let lines: Vec<&str> = text.split('\n').collect();
    let mut name: Option<String> = None;
    let mut doc = false;
    let mut src = String::new();
    for i in 0..=lines.len() {
        let line = if i < lines.len() { lines[i] } else { "===== END" };
        if let Some(header) = line.strip_prefix("===== ") {
            if let Some(n) = &name {
                let mut s = src.clone();
                if s.ends_with('\n') {
                    s.pop();
                }
                writeln!(sb, "== case {} doc {}", n, doc).unwrap();
                dump_source(&mut sb, "test", "test", &s, doc);
            }
            let parts: Vec<&str> = header.trim().split(' ').collect();
            name = Some(parts[0].to_string());
            doc = parts.len() > 1 && parts[1] == "doc";
            src.clear();
        } else if name.is_some() {
            src.push_str(line);
            src.push('\n');
        }
    }

    if sb != expected {
        let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join("malformed.rust.out");
        std::fs::write(&out, &sb).unwrap();
        panic!("malformed dump differs (rust dump: {})\n{}", out.display(), first_diff(&expected, &sb));
    }
}
