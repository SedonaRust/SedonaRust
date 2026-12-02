//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   15 Feb 07  Brian Frank  Creation
//

//! Port of `sedonac.Main`: the command line.
//!
//! (Named `cli` rather than `main` because `src/main.rs` is cargo's binary root.)

use crate::compiler::Compiler;
use crate::compiler_exception::CompilerError;
use crate::compiler_log::CompilerLog;
use sedona::util::Version;
use std::path::Path;

pub fn usage() {
    println("usage:");
    println("  sedonac [options] <input file>");
    println("inputs:");
    println("  dir          directory containing kit.xml file");
    println("  kit.xml      compile Sedona source files into kit file");
    println("  scode.xml    compile Sedona kits into a scode image");
    println("  *.sax        convert sax to sab");
    println("  *.sab        convert sab to sax");
    println("options:");
    println("  -doc         generate HTML Sedona docs for kit");
    println("  -md          generate Markdown Sedona docs for kit");
    println("  -outDir      output directory");
    println("  -v           verbose logging");
    println("  -ver         print version info and exit");
    println("  -? -help     print this usage synopsis");
    println("  -test        run test suite");
    println("  -layout      dump field layout (when compiling image)");
    println("  -kitVersion  force output kit to have specified version");
    println("  -noOptimize  skip const folding and optimization steps");
    println("  -noChecksum  exclude checksums from sax if input is sab file");
    println("  -stageSim    stage platform for simulated SVM build");
}

/// `errUsage(err)`: prints the error and the usage, then exits with 1.
fn err_usage(err: Option<&str>) -> ! {
    if let Some(err) = err {
        println(&format!("ERROR: {}\n", err));
    }
    usage();
    std::process::exit(1);
}

pub fn println(msg: &str) {
    use std::io::Write;
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    let _ = writeln!(out, "{}", msg);
    let _ = out.flush();
}

/// `doMain(args)`: returns the exit code.
pub fn do_main(args: &[String]) -> i32 {
    // check vm version: Env.checkJavaVersion() has no counterpart

    // no args
    if args.is_empty() {
        usage();
        return 1;
    }

    // if first arg is class name, then run that main (so
    // launcher can always use this entry point)
    if args[0].starts_with("sedona.") || args[0].starts_with("sedonac.") {
        return run_class_main(&args[0], &args[1..]);
    }

    // init compiler
    let mut compiler = Compiler::new();
    let mut input: Option<String> = None;

    // process args
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        if arg == "-?" || arg == "-help" {
            usage();
            return 1;
        } else if arg == "-doc" {
            compiler.doc = true;
        } else if arg == "-md" {
            compiler.md = true;
        } else if arg == "-outDir" {
            if i + 1 >= args.len() {
                err_usage(Some("Missing outDir option"));
            } else {
                i += 1;
                // new File(arg): java.io.File normalizes the path
                compiler.out_dir = Some(sedona::util::file_util::normalize(Path::new(&args[i])));
            }
        } else if arg == "-ver" {
            sedona::env::print_version("Sedona Compiler");
            return 1;
        } else if arg == "-v" {
            compiler.log.severity.set(CompilerLog::DEBUG);
        } else if arg == "-noOptimize" {
            compiler.optimize = false;
        } else if arg == "-www" {
            compiler.www = true;
        } else if arg == "-layout" {
            compiler.dump_layout = true;
        } else if arg == "-test" {
            // Test.run(testName); an exception escaping it is caught there
            let test_name = args.get(i + 1).cloned();
            return match catch_java(|| crate::test::run(test_name.as_deref())) {
                Ok(failed) => failed,
                Err(msg) => {
                    eprintln!("{}", msg);
                    1
                }
            };
        } else if arg == "-kitVersion" {
            if i + 1 >= args.len() {
                err_usage(Some("Missing kitVersion option"));
            } else {
                i += 1;
                match Version::parse(&args[i]) {
                    Ok(v) => compiler.kit_version = Some(v),
                    // new Version(s) throws out of doMain; main() prints the stack trace and
                    // never reaches System.exit, so the process exits with 0
                    Err(e) => {
                        eprintln!("{}", e.to_java_string());
                        return 0;
                    }
                }
            }
        } else if arg == "-noChecksum" {
            compiler.nochk = true;
        } else if arg == "-stageSim" {
            compiler.sim = true;
        } else if arg.starts_with('-') {
            err_usage(Some(&format!("Unrecognized option {}", arg)));
        } else if input.is_none() {
            input = Some(arg.to_string());
        } else {
            println(&format!("WARNING: Ignoring argument {}", arg));
        }
        i += 1;
    }

    let input = match input {
        Some(i) => i,
        None => {
            println("ERROR: No input specified");
            return 1;
        }
    };

    // run compiler as setup by arguments; a panic is a Java runtime exception escaping
    // the compiler (see `DESIGN.md`, "Errors")
    let input = sedona::util::file_util::normalize(Path::new(&input)); // new File(input)
    let result = catch_java(|| compiler.compile(&input));
    let result = match result {
        Ok(r) => r,
        Err(msg) => {
            internal_error(&compiler, &msg);
            return 1;
        }
    };
    match result {
        Ok(()) => {
            let num = compiler.num_warnings();
            if num > 0 {
                println(&format!("*** Success with {} warning(s) ***", num));
            } else {
                println("*** Success! ***");
            }
            0
        }
        Err(CompilerError::Compiler(e)) => {
            let num_warn = compiler.num_warnings();
            let num_err = compiler.log_errors();
            if num_err == 0 {
                // e.printStackTrace()
                eprintln!("{}", e.to_java_string());
            } else {
                println(&format!("*** FAILED with {} error(s) and {} warning(s) ***", num_err, num_warn));
            }
            1
        }
        Err(CompilerError::Java(e)) => {
            internal_error(&compiler, &e.to_java_string());
            1
        }
    }
}

/// Run `f`, turning a panic (a Java runtime exception, see `DESIGN.md`, "Errors") into its
/// message, i.e. the throwable's `toString()`.
///
/// The default panic hook is silenced meanwhile: the original prints the exception itself
/// (`e.printStackTrace()`), so Rust's `thread 'main' panicked at ...` lines must not appear.
fn catch_java<R>(f: impl FnOnce() -> R) -> Result<R, String> {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
    std::panic::set_hook(prev);
    r.map_err(|payload| {
        payload
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| payload.downcast_ref::<&str>().map(|s| s.to_string()))
            .unwrap_or_else(|| "java.lang.Error".to_string())
    })
}

/// The class-name branch of `doMain`: `Class.forName(name).getMethod("main", String[].class)
/// .invoke(null, args)`, then `return 0`.
///
/// Only the classes whose `main` the port has can run.  A `main` that calls `System.exit`
/// ends the process with that code; the ports below return it (and 0 where the original
/// returns normally), so it becomes the exit code.  An exception thrown by `main`
/// (`InvocationTargetException`) is printed to stderr and the exit code is 0.
fn run_class_main(class: &str, args: &[String]) -> i32 {
    let args = args.to_vec();
    let main: Box<dyn FnOnce() -> i32> = match class {
        "sedona.util.UserUtil" => Box::new(move || {
            use std::io::Write;
            let out = sedona::util::user_util::main(&args);
            let mut stdout = std::io::stdout().lock();
            let _ = stdout.write_all(out.as_bytes());
            let _ = stdout.flush();
            0
        }),
        "sedona.platform.PlatformDb" => Box::new(move || sedona::platform::PlatformDb::main(&args)),
        "sedona.util.sedonadev.Upload" => Box::new(move || sedona::util::sedonadev::upload::main(&args)),
        "sedonac.Main" => Box::new(move || do_main(&args)),
        "sedonac.util.SCodeValidator" => Box::new(move || crate::util::scode_validator::main(&args)),
        "sedonac.util.SCodeParser" => Box::new(move || crate::util::scode_parser::main(&args)),
        "sedonac.util.SCodeGen" => Box::new(move || crate::util::scode_gen::main(&args)),
        "sedonac.util.CStrGen" => Box::new(move || crate::util::c_str_gen::main(&args)),
        "sedona.sox.Main" => Box::new(move || {
            if let Err(e) = sedona_sox::sox::main::main(&args) {
                e.print_stack_trace();
            }
            0
        }),
        "sedona.web.WebServer" => Box::new(move || {
            sedona_sox::web::web_server::main(&args);
            0
        }),
        "sedona.web.WebUtil" => Box::new(move || {
            if let Err(e) = sedona_sox::web::web_util::main(&args) {
                eprintln!("{}", e.to_java_string());
            }
            0
        }),
        "sedona.dasp.SendWindow" | "sedona.dasp.ReceiveWindow" => {
            // package-private classes: Method.invoke refuses with IllegalAccessException
            println(&format!("ERROR: Cannot run main: {}", class));
            eprintln!(
                "java.lang.IllegalAccessException: class sedonac.Main cannot access a member of class {} with modifiers \"public static\"",
                class
            );
            return 0;
        }
        _ => {
            // Class.forName fails (or, for a class the original has but the port does not
            // dispatch, such as sedonac.parser.Tokenizer, there is no counterpart to run):
            // "ERROR: Cannot run main" and the stack trace.
            println(&format!("ERROR: Cannot run main: {}", class));
            eprintln!("java.lang.ClassNotFoundException: {}", class);
            return 0;
        }
    };
    match catch_java(main) {
        Ok(code) => code,
        Err(msg) => {
            // e.getTargetException().printStackTrace()
            eprintln!("{}", msg);
            0
        }
    }
}

/// `catch (Throwable e)` in `doMain`: `log.error("Internal compiler error", e)` and
/// `e.printStackTrace()`.  Also used by the binary for panics (Java runtime exceptions).
pub fn internal_error(compiler: &Compiler, throwable: &str) {
    compiler.log.error_ex("Internal compiler error", throwable);
    eprintln!("{}", throwable);
}

/// Stack size of the thread [`main`] runs the compiler on.
///
/// The parser and the AST passes recurse once per nesting level.  In Java a too deep input
/// throws `StackOverflowError`, which `doMain` catches like any `Throwable` ("Internal
/// compiler error", exit code 1); a Rust stack overflow cannot be caught and aborts the
/// process.  So the compiler runs on a thread whose stack is far bigger than the JVM's
/// (2 MB by default), and depth guards ([`crate::java_stack`]) throw the Java error at
/// about the depths where the JVM overflows, long before this stack is used up.  The
/// memory is only reserved, not committed, until it is touched.
pub const MAIN_STACK_SIZE: usize = 1 << 30;

/// Stack size used when the system refuses to reserve [`MAIN_STACK_SIZE`] (strict
/// overcommit, `vm.overcommit_memory=2`, or a 32-bit address space).  The depth guards of
/// [`crate::java_stack`] cap the guarded recursions, so this is still enough for every
/// input that compiles in Java, even in a debug build; 1 GiB is only extra headroom for
/// unguarded recursion.
pub const FALLBACK_STACK_SIZE: usize = 256 << 20;

/// Spawns the compiler thread with `stack` bytes of stack.
fn spawn_main(
    args: &std::sync::Arc<Vec<String>>,
    stack: usize,
) -> std::io::Result<std::thread::JoinHandle<i32>> {
    let args = std::sync::Arc::clone(args);
    std::thread::Builder::new()
        .name("main".to_string())
        .stack_size(stack)
        .spawn(move || do_main(&args))
}

/// `main(args)`: run and exit with the result.
pub fn main(args: &[String]) -> ! {
    let args = std::sync::Arc::new(args.to_vec());
    let r = spawn_main(&args, MAIN_STACK_SIZE)
        .or_else(|_| spawn_main(&args, FALLBACK_STACK_SIZE))
        .map(|h| h.join());
    match r {
        Ok(Ok(code)) => std::process::exit(code),
        // a panic outside catch_java: the hook printed it; Rust's exit code for that
        Ok(Err(_)) => std::process::exit(101),
        Err(e) => {
            eprintln!("cannot start the compiler thread: {}", e);
            std::process::exit(1)
        }
    }
}
