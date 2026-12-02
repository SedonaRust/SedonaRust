//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   9 Jun 07  Andy Frank  Creation
//

//! Port of `sedonac.util.DocParser`: splits a doc comment into paragraphs and
//! preformatted blocks.

/// `DocParser.DocNode` (`ParaNode` / `PreNode`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocNode {
    /// `ParaNode`, id `PARA` = 1
    Para { text: String },
    /// `PreNode`, id `PRE` = 2
    Pre { text: String },
}

impl DocNode {
    pub const PARA: i32 = 1;
    pub const PRE: i32 = 2;

    pub fn id(&self) -> i32 {
        match self {
            DocNode::Para { .. } => DocNode::PARA,
            DocNode::Pre { .. } => DocNode::PRE,
        }
    }

    pub fn text(&self) -> &str {
        match self {
            DocNode::Para { text } | DocNode::Pre { text } => text,
        }
    }
}

/// `sedonac.util.DocParser`
#[derive(Debug, Clone)]
pub struct DocParser {
    pub text: String,
    /// `text.toCharArray()`: UTF-16 units
    chars: Vec<u16>,
    nodes: Vec<DocNode>,
    off: isize,
}

impl DocParser {
    pub fn new(text: impl Into<String>) -> DocParser {
        let text = text.into();
        let chars = text.encode_utf16().collect();
        DocParser { text, chars, nodes: Vec::new(), off: -1 }
    }

    /// `parse()`
    pub fn parse(&mut self) -> Vec<DocNode> {
        while self.next() {
            match self.curr() {
                NL => {}
                SP => self.pre(),
                _ => self.para(),
            }
        }
        self.nodes.clone()
    }

    ////////////////////////////////////////////////////////////////
    // Node Parsers
    ////////////////////////////////////////////////////////////////

    fn pre(&mut self) {
        let mut buf = Vec::new();
        loop {
            let curr = self.curr();
            let peek = self.peek();
            if curr == NL && (peek == 0 || peek != SP) {
                break;
            }
            buf.push(curr);
            if !self.next() {
                break;
            }
        }
        self.nodes.push(DocNode::Pre { text: String::from_utf16_lossy(&buf) });
    }

    fn para(&mut self) {
        let mut buf = Vec::new();
        loop {
            let curr = self.curr();
            let peek = self.peek();
            if curr == NL && (peek == 0 || peek == NL || peek == SP) {
                break;
            }
            buf.push(curr);
            if !self.next() {
                break;
            }
        }
        self.nodes.push(DocNode::Para { text: String::from_utf16_lossy(&buf) });
    }

    ////////////////////////////////////////////////////////////////
    // Enumeration
    ////////////////////////////////////////////////////////////////

    /// Advance to the next character.  Return false if
    /// we have moved passed the length of the string.
    fn next(&mut self) -> bool {
        if self.off + 1 >= self.chars.len() as isize {
            return false;
        }
        self.off += 1;
        true
    }

    /// Return the character at the current position.
    fn curr(&self) -> u16 {
        self.chars[self.off as usize]
    }

    /// Return the next character beyond the current position,
    /// or 0 if its padded the end of the string.
    fn peek(&self) -> u16 {
        let i = (self.off + 1) as usize;
        if i < self.chars.len() {
            self.chars[i]
        } else {
            0
        }
    }
}

const NL: u16 = b'\n' as u16;
const SP: u16 = b' ' as u16;
