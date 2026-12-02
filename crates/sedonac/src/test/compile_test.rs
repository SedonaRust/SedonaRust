//! Port of `sedonac.test.CompileTest`: compiles a single Sedona source file (the base of
//! `DeadCodeTest` and `DefiniteAssignmentTest`).

use super::fail;
use crate::compiler::Compiler;
use crate::compiler_exception::CompilerError;
use crate::compiler_log::CompilerLog;
use std::path::Path;
use std::rc::Rc;

/// `compile(src)`: write `compile-test.xml` and `sedona-test.sedona` into the current
/// directory, compile the kit with a silent `TestCompiler` and delete both files.  The
/// returned compiler's `warnings` and `errors()` are what the tests inspect.
///
/// A `CompilerException` is swallowed; any other exception propagates (as a panic).
pub fn compile(src: &str) -> Compiler {
    let xml = Path::new("compile-test.xml");
    write_kit_xml(xml);
    let source = Path::new("sedona-test.sedona");
    if std::fs::write(source, src).is_err() {
        fail();
    }

    let mut compiler = test_compiler();
    // only a CompilerException is caught: any other exception (a Java one returned as
    // CompilerError::Java, or a panic) escapes before the files are deleted
    if let Err(CompilerError::Java(e)) = compiler.compile(xml) {
        std::panic::panic_any(e.to_java_string());
    }

    let _ = std::fs::remove_file(xml);
    let _ = std::fs::remove_file(source);
    compiler
}

pub fn write_kit_xml(xml: &Path) {
    let s = "<sedonaKit name='sedonacCompileTest' vendor='Tridium' description=''><depend on='sys 1.0+' /><source dir='.' /></sedonaKit>";
    if std::fs::write(xml, s).is_err() {
        fail();
    }
}

/// `new TestCompiler()`: logging off (severity 1000); warnings are captured in
/// `compiler.warnings` (the original keeps its own copy of the same list).
pub fn test_compiler() -> Compiler {
    let log = CompilerLog::new();
    log.severity.set(1000);
    Compiler::with_log(Rc::new(log))
}
