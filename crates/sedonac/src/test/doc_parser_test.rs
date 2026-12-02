//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   9 Jun 07  Andy Frank  Creation
//

//! Port of `sedonac.test.DocParserTest` (`testParser`, 38 verifies in
//! `testdata/golden/sedonac-test.out`) for `sedonac -test`.  The cargo test
//! `tests/doc_parser_test.rs` checks the same cases.

use super::{Test, TestMethod};
use crate::util::{DocNode, DocParser};

pub fn methods() -> Vec<TestMethod> {
    vec![("testParser", test_parser)]
}

pub fn test_parser(t: &mut Test) {
    verify(t, "Foo", &[p("Foo")]);
    verify(t, "Foo\nBar", &[p("Foo\nBar")]);
    verify(t, "Foo\n\nBar", &[p("Foo"), p("Bar")]);
    verify(t, "\nFoo\n\nBar\n", &[p("Foo"), p("Bar")]);
    verify(t, "\n\n\nFoo\n\n\n\nBar\n\n\n", &[p("Foo"), p("Bar")]);

    verify(t, "Foo\n Bar", &[p("Foo"), pre(" Bar")]);
    verify(t, "Foo\n Bar\n Cool", &[p("Foo"), pre(" Bar\n Cool")]);
    verify(t, "Foo\n Bar\n Cool\nFoo", &[p("Foo"), pre(" Bar\n Cool"), p("Foo")]);
}

fn p(s: &str) -> DocNode {
    DocNode::Para { text: s.to_string() }
}

fn pre(s: &str) -> DocNode {
    DocNode::Pre { text: s.to_string() }
}

fn verify(t: &mut Test, text: &str, nodes: &[DocNode]) {
    let n = DocParser::new(text).parse();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        // the original indexes nodes[i] for every i < n.length after verifying the
        // lengths; a failed length verify throws before the loop
        t.verify(n.len() == nodes.len());
        for i in 0..n.len() {
            t.verify(n[i].id() == nodes[i].id());
            t.verify(n[i].text() == nodes[i].text());
        }
    }));
    if let Err(e) = result {
        out_println!("\nOriginal Text:");
        out_println!("{}", text);
        out_println!();
        for node in &n {
            // Java prints Object.toString() (class@hash) here; the Debug form stands in
            out_println!("--- {:?}----", node);
            out_println!("{}", node.text());
        }
        std::panic::resume_unwind(e);
    }
}
