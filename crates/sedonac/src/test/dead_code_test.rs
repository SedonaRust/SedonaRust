//! Port of `sedonac.test.DeadCodeTest` (a `CompileTest`) for `sedonac -test`; method order
//! as in `testdata/golden/sedonac-test.out`.
//!
//! Note: All the conditions in these tests are meaningless except for the
//! boolean literals. If we ever optimize expressions to determine values
//! for boolean expressions (constant propagation) this test will need to
//! be re-worked.

use super::compile_test::compile;
use super::{Test, TestMethod};

pub fn methods() -> Vec<TestMethod> {
    vec![
        ("testIf", test_if),
        ("testFor", test_for),
        ("testSwitch", test_switch),
        ("testWhile", test_while),
        ("testDoWhile", test_do_while),
        ("testBasic", test_basic),
        ("testGoto", test_goto),
    ]
}

const NEVER_EXITS: &[&str] = &["never exits"];
const LINE3COL1: &[&str] = &["3:1:"];

struct DeadCodeTest<'a> {
    v: &'a mut Test,
}

impl DeadCodeTest<'_> {
    fn verify0(&mut self, b: &str) {
        self.verify(b, &[], &[]);
    }

    fn verify_w(&mut self, b: &str, warns: &[&str]) {
        self.verify(b, warns, &[]);
    }

    fn verify(&mut self, b: &str, warns: &[&str], errs: &[&str]) {
        let c = compile(&gen_class(b));
        let warnings = c.warnings.borrow().clone();
        self.v.verify(warnings.len() == warns.len());
        // NOTE: if this ever causes problems because we change log format, we
        // can comment out.
        for (i, w) in warns.iter().enumerate() {
            let got = warnings.get(i).cloned();
            self.v.verify(got.as_deref().is_some_and(|g| g.contains(w)));
        }

        let errors: Vec<String> = c.errors().iter().map(|e| e.to_log_string()).collect();
        self.v.verify(errors.len() == errs.len());
        for (i, e) in errs.iter().enumerate() {
            let got = errors.get(i).cloned();
            self.v.verify(got.as_deref().is_some_and(|g| g.contains(e)));
        }
    }
}

/// Method body is always started at line 2
fn gen_class(method_body: &str) -> String {
    format!("class DeadCode extends Component {{ int x = 0; void dead() {{\n{}\n}}\n}}", method_body)
}

pub fn test_basic(v: &mut Test) {
    let mut t = DeadCodeTest { v };
    t.verify0("");
    t.verify0("return");
    t.verify0("int i=0; i+= 1; return");
}

pub fn test_if(v: &mut Test) {
    let mut t = DeadCodeTest { v };
    // Ok
    t.verify0(concat!(
        "if (x<1) {x++}\n",
        "if (false){}else{x+=1}\n",
        "if (true) {x+=1}\n",
        "if (x<1){x+=1}else{x+=2}\n",
        "if (x<1) x+=1; else if (x<2) return; else return; x+=100\n",
        "if (x<1) return; else if (x<2) x+=2; else return; x+=100\n",
        "if (x<1) return; else if (x<2) return; else x+=3; x+=100\n"
    ));

    // Warnings
    t.verify_w(concat!("if (false)\n", "x+=1; else x += 2"), LINE3COL1);

    t.verify_w(concat!("if (true) x+=1; else\n", "x+=2"), LINE3COL1);

    t.verify_w(concat!("if (true) return\n", "x+=1"), LINE3COL1);

    t.verify_w(concat!("if (x<1) return; else return\n", "x+=1"), LINE3COL1);

    t.verify_w(concat!("if (x<1) return; else if (x<2) return; else return\n", "x+=1"), LINE3COL1);

    // Nesting Test Start
    t.verify0(concat!(
        "if (x<100){ if (x<1) return; else if (x<2) return; else if (x<3) return; }\n",
        "else { return }\n",
        "x+=1"
    ));

    t.verify_w(
        concat!(
            "if (false){\n",
            "if (x<1) return; else if (x<2) return; else if (x<3)\n", //dead
            "return; }\n",                                            // dead
            "else { return }\n",
            "x+=1"
        ),
        &["3:1 - 4:1", "6:1:"],
    );

    t.verify_w(
        concat!(
            "if (true){ if (x<1) return; else if (x<2) return; else if (x<3) return; } else\n",
            "return;\n",
            "x+=1"
        ),
        LINE3COL1,
    );
    // Nesting Test End
}

pub fn test_while(v: &mut Test) {
    let mut t = DeadCodeTest { v };
    t.verify0(concat!(
        "while(x<10){x+=1} x+=100\n",
        "while(true){break} x+=100\n",
        "while(true){if(x==0) break; x+=1} x+=100\n",
        "while(false){} x+=100\n"
    ));

    t.verify_w(
        concat!(
            "while(true){break;\n",
            "x+=1}\n", // warn 3:1:
            "while(false){\n",
            "if (x<1)\n", // warn 5:1 -
            "x+=1}\n",    // 6:1
            "while(x<1){continue\n",
            "x+=1}\n", // warn 8:1:
            "x+=1"
        ),
        &["3:1:", "5:1 - 6:1", "8:1:"],
    );

    t.verify(concat!("while(true){}\n", "x+=1"), LINE3COL1, NEVER_EXITS);
}

pub fn test_do_while(v: &mut Test) {
    let mut t = DeadCodeTest { v };
    t.verify0(concat!(
        "do { x += 1 } while(x<0);\n",
        "do { x += 1; continue } while(x<0);\n",
        "do { if (x%2==0) break; x+=1 } while(x<0);\n"
    ));

    t.verify_w(
        concat!(
            "do { break }while(\n",
            "x<10);\n", // warn 3:1:
            "do { continue\n",
            "x+=1}while(x<10);\n", // warn 5:1:
            "do { break\n",
            "x+=1}while(\n", // warn 7:1 -
            "x<10);\n"       // warn 8:1
        ),
        &["3:1:", "5:1:", "7:1 - 8:1"],
    );

    t.verify(concat!("do {} while(true);\n", "x+=1"), LINE3COL1, NEVER_EXITS);
}

pub fn test_for(v: &mut Test) {
    let mut t = DeadCodeTest { v };
    t.verify0(concat!(
        "for(;;){break} x+=100\n",
        "for(int i=0;;){break} x+=100\n",
        "for(int i=0;;++i){if(i>0) break } x+=100\n",
        "for(int i=0;i<10;++i) {if(i==1) continue} x+=100\n",
        "for(int i=0;i<10;++i) {continue}\n",
        "for(int i=0;i<10;++i){} x+=100\n",
        "for(int i=0;i<10;++i){x+=1} x+=100\n"
    ));

    t.verify_w(
        concat!(
            "for(int i=0; i<10;\n",
            "++i) { break }\n", // warn 3:1:
            "for(int i=0; i<10;\n",
            "++i) { break;\n", // warn 5:1
            "x+=100}\n"        // warn 6:1
        ),
        &["3:1:", "5:1:", "6:1:"],
    );

    t.verify(concat!("for(;;){}\n", "x+=100"), LINE3COL1, NEVER_EXITS);
}

pub fn test_switch(v: &mut Test) {
    let mut t = DeadCodeTest { v };
    t.verify0(concat!(
        "switch(x){} x+=100\n",
        "switch(x){case 0: break} x+=100\n",
        "switch(x){default: x+=1} x+=100\n",
        "switch(x){case 0: x+=1; case 1: case 2: x+=2; default: x+=1} x+=100\n",
        "switch(x){case 0: break; default: x+=1} x+=100\n",
        "switch(x){case 0: x+=0} x+=100\n"
    ));

    t.verify_w(
        concat!(
            "switch(x){ case 0: default: break;\n",
            "x+=2}\n", // warn 3:1:
            "switch(x){ default: return }\n",
            "x+=3\n" // warn 5:1:
        ),
        &["3:1:", "5:1:"],
    );
}

pub fn test_goto(v: &mut Test) {
    let mut t = DeadCodeTest { v };
    t.verify0("goto A; A: goto C; B: x += 1; return; C: goto B\n");

    t.verify_w(
        concat!(
            "goto A\n",
            "x += 1\n", // warn 3:1 -
            "x += 2\n", // 4:1
            "A: return\n"
        ),
        &["3:1 - 4:1"],
    );

    t.verify(
        concat!(
            "goto A\n",
            "x += 1\n", // warn 3:1:
            "A: x += 2; goto A\n",
            "x += 3\n" // warn 5:1
        ),
        &["3:1:", "5:1:"],
        NEVER_EXITS,
    );
}
