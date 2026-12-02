//! Port of `sedona.xml.XParser`.

use super::xelem::XAttr;
use super::{XElem, XException, XInputStreamReader, XLocation, XNs, XText};
use std::io::Read;
use std::path::Path;
use std::sync::Arc;

/// XParser is a very simple lightweight XML parser.  It may be used as a pull parser by
/// iterating through the element and text sections of an XML stream or it may be used to
/// read an entire XML tree into memory as XElems.
///
/// XParser works in conjunction with XWriter to support plain text or PKZIP documents.
/// This check happens automatically by sniffing the first few bytes of the input stream.
/// If a zip file is detected, the first zip entry is parsed.
///
/// The port follows the original statement by statement, quirks included: one character of
/// pushback (so a name directly followed by a lone `\r` loses the character after it),
/// comments, processing instructions and DOCTYPE are skipped without validation, only the
/// five predefined entities and numeric character references are known, and numeric
/// references are neither range checked nor required to have digits.
pub struct XParser {
    filename: Arc<str>,
    input: XInputStreamReader,
    pushback: i32,
    line: i32,
    col: i32,
    type_: i32,
    text: XText,
    /// the UTF-16 code units of the current text
    text_units: Vec<u16>,
    depth: usize,
    stack: Vec<XElem>,
    ns_stack: Vec<Vec<Arc<XNs>>>,
    default_ns: Option<Arc<XNs>>,
    /// working string buffer
    buf: Vec<u16>,
    /// result of parse_qname()
    name: String,
    /// result of parse_qname()
    prefix: Option<String>,
    /// used for next event
    pop_stack: bool,
    /// used for next event
    empty_elem: bool,
}

/// The original's element stack is a fixed array of this size; deeper nesting fails with
/// `ArrayIndexOutOfBoundsException`.
const MAX_DEPTH: usize = 256;

const CT_SPACE: u8 = 0x01;
const CT_NAME: u8 = 0x02;

const fn make_char_map() -> [u8; 128] {
    let mut m = [0u8; 128];
    let mut i = 0;
    while i < 128 {
        let c = i as u8;
        if (c >= b'a' && c <= b'z') || (c >= b'A' && c <= b'Z') || (c >= b'0' && c <= b'9') || c == b'-' || c == b'.' || c == b'_' {
            m[i] = CT_NAME;
        }
        if c == b'\n' || c == b'\r' || c == b' ' || c == b'\t' {
            m[i] = CT_SPACE;
        }
        i += 1;
    }
    m
}

static CHAR_MAP: [u8; 128] = make_char_map();

fn is_name(c: i32) -> bool {
    if (0..128).contains(&c) {
        (CHAR_MAP[c as usize] & CT_NAME) != 0
    } else {
        // everything outside ASCII is a name character
        c >= 128
    }
}

fn is_space(c: i32) -> bool {
    if (0..128).contains(&c) {
        (CHAR_MAP[c as usize] & CT_SPACE) != 0
    } else {
        false
    }
}

fn ch(c: char) -> i32 {
    c as i32
}

fn units_to_string(units: &[u16]) -> String {
    String::from_utf16_lossy(units)
}

impl XParser {
    ////////////////////////////////////////////////////////////////
    // Pull API Constants
    ////////////////////////////////////////////////////////////////

    /// Indicates end of file (or input stream)
    pub const EOF: i32 = -1;
    /// Indicates parser currently on element start.
    pub const ELEM_START: i32 = 1;
    /// Indicates parser currently on element end.
    pub const ELEM_END: i32 = 2;
    /// Indicates parser currently at character data.
    pub const TEXT: i32 = 3;

    ////////////////////////////////////////////////////////////////
    // Factories
    ////////////////////////////////////////////////////////////////

    /// Make an XParser to parse the specified file.  The file name becomes the location
    /// reported in errors and by the parsed elements.
    pub fn from_file(file: &Path) -> Result<XParser, XException> {
        let name = file.to_string_lossy().into_owned();
        // new FileInputStream(file): open errors are FileNotFoundException "<path> (<reason>)"
        let mut bytes = Vec::new();
        crate::util::open_input(file)?.read_to_end(&mut bytes)?;
        Ok(XParser::from_bytes(&name, bytes))
    }

    /// Make an XParser to parse a string.
    pub fn from_str(filename: &str, xml: &str) -> XParser {
        XParser::from_bytes(filename, xml.as_bytes().to_vec())
    }

    /// Make an XParser to parse XML from the specified input stream, which is read to its
    /// end first.
    pub fn make(filename: &str, input: impl Read) -> Result<XParser, XException> {
        Ok(XParser::new(filename, XInputStreamReader::from_reader(input)?))
    }

    /// Make an XParser to parse XML held in memory.
    pub fn from_bytes(filename: &str, bytes: Vec<u8>) -> XParser {
        XParser::new(filename, XInputStreamReader::new(bytes))
    }

    fn new(filename: &str, input: XInputStreamReader) -> XParser {
        XParser {
            filename: Arc::from(filename),
            input,
            pushback: -1,
            line: 1,
            col: 0,
            type_: 0,
            text: XText::default(),
            text_units: Vec::new(),
            depth: 0,
            stack: Vec::new(),
            ns_stack: Vec::new(),
            default_ns: None,
            buf: Vec::new(),
            name: String::new(),
            prefix: None,
            pop_stack: false,
            empty_elem: false,
        }
    }

    ////////////////////////////////////////////////////////////////
    // "DOM" API
    ////////////////////////////////////////////////////////////////

    /// Get the character encoding of the underlying input stream.
    pub fn get_encoding(&mut self) -> Result<&'static str, XException> {
        self.input.get_encoding()
    }

    /// Return if the stream was zipped.
    pub fn is_zipped(&mut self) -> Result<bool, XException> {
        self.input.is_zipped()
    }

    /// Parse the entire next element into memory as a tree of XElems.
    pub fn parse(&mut self) -> Result<XElem, XException> {
        if self.next()? != XParser::ELEM_START {
            return Err(self.error("Expecting element start"));
        }
        self.parse_current()
    }

    /// Parse the entire current element into memory as a tree of XElems.  The parser must
    /// be positioned on an element start.
    pub fn parse_current(&mut self) -> Result<XElem, XException> {
        let root = match self.elem() {
            Some(e) => e.clone(),
            None => return Err(XException::of_class("java.lang.NullPointerException", "")),
        };
        // the elements whose end has not been seen yet, innermost last
        let mut open: Vec<XElem> = vec![root];
        loop {
            let type_ = self.next()?;
            if type_ == XParser::ELEM_START {
                if let Some(e) = self.elem() {
                    open.push(e.clone());
                }
            } else if type_ == XParser::ELEM_END {
                if let Some(done) = open.pop() {
                    match open.last_mut() {
                        Some(parent) => {
                            parent.add_content(done);
                        }
                        None => return Ok(done),
                    }
                }
            } else if type_ == XParser::TEXT {
                if let Some(cur) = open.last_mut() {
                    cur.add_content(self.text.clone());
                }
            } else if type_ == XParser::EOF {
                return Err(XException::eof("Unexpected EOF in XML element"));
            }
        }
    }

    ////////////////////////////////////////////////////////////////
    // Pull API
    ////////////////////////////////////////////////////////////////

    /// Advance the parser to the next node and return the node type.  Return the current
    /// node type: ELEM_START, ELEM_END, or TEXT.  If no more data to parse then return EOF.
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> Result<i32, XException> {
        if self.pop_stack {
            self.pop_stack = false;
            self.pop();
        }

        if self.empty_elem {
            self.empty_elem = false;
            self.pop_stack = true; // pop stack on next call to next()
            self.type_ = XParser::ELEM_END;
            return Ok(self.type_);
        }

        loop {
            let mut c = match self.read() {
                Ok(c) => c,
                Err(e) if e.is_eof() => {
                    self.type_ = XParser::EOF;
                    return Ok(self.type_);
                }
                Err(e) => return Err(e),
            };

            // markup
            if c == ch('<') {
                c = self.read()?;

                // comment, CDATA, or DOCType
                if c == ch('!') {
                    c = self.read()?;
                    if c == ch('-') {
                        c = self.read()?;
                        if c != ch('-') {
                            return Err(self.error("Expecting comment"));
                        }
                        self.skip_comment()?;
                        continue;
                    } else if c == ch('[') {
                        self.consume("CDATA[")?;
                        self.parse_cdata()?;
                        self.type_ = XParser::TEXT;
                        return Ok(self.type_);
                    } else if c == ch('D') {
                        self.consume("OCTYPE")?;
                        self.skip_doc_type()?;
                        continue;
                    }
                    return Err(self.error("Unexpected markup"));
                }
                // processor instruction
                else if c == ch('?') {
                    self.skip_pi()?;
                    continue;
                }
                // element end
                else if c == ch('/') {
                    self.parse_elem_end()?;
                    self.pop_stack = true; // pop stack on next call to next()
                    self.type_ = XParser::ELEM_END;
                    return Ok(self.type_);
                }
                // must be element start
                else {
                    self.parse_elem_start(c)?;
                    self.type_ = XParser::ELEM_START;
                    return Ok(self.type_);
                }
            }

            // char data
            if !self.parse_text(c)? {
                continue;
            }
            self.type_ = XParser::TEXT;
            return Ok(self.type_);
        }
    }

    /// Convenience for `skip_to(depth())`.
    pub fn skip(&mut self) -> Result<(), XException> {
        self.skip_to(self.depth)
    }

    /// Skip parses all the content until reaching the end tag of the specified depth.  When
    /// this method returns, the next call to `next()` will return the element or text
    /// immediately following the end tag.
    pub fn skip_to(&mut self, to_depth: usize) -> Result<(), XException> {
        loop {
            if self.type_ == XParser::ELEM_END && self.depth == to_depth {
                return Ok(());
            }
            let type_ = self.next()?;
            if type_ == XParser::EOF {
                return Err(XException::eof("Unexpected EOF in XML"));
            }
        }
    }

    /// Get the current node type constant which is always the result of the last call to
    /// next().  This constant may be ELEM_START, ELEM_END, TEXT, or EOF (0 before the first
    /// call to next()).
    pub fn type_(&self) -> i32 {
        self.type_
    }

    /// Get the depth of the current element with the document root being a depth of one.
    /// A depth of 0 indicates a position before or after the root element.
    pub fn depth(&self) -> usize {
        self.depth
    }

    /// Get the current element if `type_()` is ELEM_START or ELEM_END.  If `type_()` is
    /// TEXT then this is the parent element of the current character data.  The element
    /// carries its name, namespace and attributes but no content.  After ELEM_END this
    /// XElem instance is no longer valid and will be reused for further processing.  If
    /// depth is zero return `None`.
    pub fn elem(&self) -> Option<&XElem> {
        if self.depth < 1 {
            return None;
        }
        self.stack.get(self.depth - 1)
    }

    /// Get the element at the given depth.  Depth must be between 0 and `depth()`
    /// exclusively: `elem_at(0)` is the root element and `elem_at(depth()-1)` the current
    /// element.  If depth is invalid, return `None`.
    pub fn elem_at(&self, depth: usize) -> Option<&XElem> {
        if depth >= self.depth {
            return None;
        }
        self.stack.get(depth)
    }

    /// If the current type is TEXT return the XText instance used to store the character
    /// data.  After a call to `next()` this XText instance is no longer valid and will be
    /// reused for further processing.  If the current type is not TEXT then return `None`.
    pub fn text(&self) -> Option<&XText> {
        if self.type_ == XParser::TEXT {
            Some(&self.text)
        } else {
            None
        }
    }

    /// Get current line number.
    pub fn line(&self) -> i32 {
        self.line
    }

    /// Get current column number.
    pub fn column(&self) -> i32 {
        self.col
    }

    ////////////////////////////////////////////////////////////////
    // Parse Utils
    ////////////////////////////////////////////////////////////////

    /// Parse a [40] element start production.  We are passed the first character after the
    /// < (beginning of name).
    fn parse_elem_start(&mut self, c: i32) -> Result<(), XException> {
        // get our next XElem onto stack to reuse
        self.push()?;
        let at = self.depth - 1;

        // prefix / name
        self.parse_qname(c)?;
        {
            let elem = &mut self.stack[at];
            elem.name = self.name.clone();
            elem.filename = Some(self.filename.clone());
            elem.line = self.line;
        }
        let prefix = self.prefix.clone();
        let mut resolve_attr_ns = false;
        // the raw prefix of each attribute; resolved once all attributes are read
        let mut attr_prefixes: Vec<Option<String>> = Vec::new();

        // Fields
        loop {
            let sp = self.skip_space()?;
            let mut c = self.read()?;
            if c == ch('>') {
                break;
            } else if c == ch('/') {
                c = self.read()?;
                if c != ch('>') {
                    return Err(self.error("Expecting /> empty element"));
                }
                self.empty_elem = true;
                break;
            } else {
                if !sp {
                    return Err(self.error("Expecting space before attribute"));
                }
                let attr_prefix = self.parse_attr(c, at)?;
                resolve_attr_ns |= attr_prefix.is_some();
                attr_prefixes.push(attr_prefix);
            }
        }

        // after reading all the attributes, now it is safe to resolve prefixes into their
        // actual XNs instances; first resolve the element itself...
        let ns = match &prefix {
            None => self.default_ns.clone(),
            Some(p) => Some(self.prefix_to_ns(p)?),
        };
        self.stack[at].ns = ns;

        // resolve attribute prefixes (optimize to short circuit if no prefixes were
        // specified since that is the common case)...
        if resolve_attr_ns {
            for (i, p) in attr_prefixes.iter().enumerate() {
                if let Some(p) = p {
                    let ns = self.prefix_to_ns(p)?;
                    self.stack[at].attr[i].ns = Some(ns);
                }
            }
        }
        Ok(())
    }

    /// Parse an element end production.  Next character should be first char of element
    /// name.
    fn parse_elem_end(&mut self) -> Result<(), XException> {
        // prefix / name
        let c = self.read()?;
        self.parse_qname(c)?;
        let ns = match self.prefix.clone() {
            None => self.default_ns.clone(),
            Some(p) => Some(self.prefix_to_ns(&p)?),
        };

        // get end element
        if self.depth == 0 {
            return Err(self.error("Element end without start"));
        }
        let elem = &self.stack[self.depth - 1];

        // verify (namespaces are compared by identity, as in the original)
        let same_ns = match (&elem.ns, &ns) {
            (None, None) => true,
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            _ => false,
        };
        if elem.name != self.name || !same_ns {
            let msg = format!("Expecting end of element '{}'[{}]", elem.qname(), elem.line);
            return Err(self.error(&msg));
        }

        self.skip_space()?;
        if self.read()? != ch('>') {
            return Err(self.error("Expecting > end of element"));
        }
        Ok(())
    }

    /// Parse a [41] attribute production.  We are passed the first character of the
    /// attribute name.  Return the attribute's namespace prefix, if it had one.
    fn parse_attr(&mut self, c: i32, at: usize) -> Result<Option<String>, XException> {
        // prefix / name
        self.parse_qname(c)?;
        let mut prefix = self.prefix.clone();
        let mut name = self.name.clone();

        // Eq [25] production
        self.skip_space()?;
        if self.read()? != ch('=') {
            return Err(self.error("Expecting '='"));
        }
        self.skip_space()?;

        // String literal
        let c = self.read()?;
        if c != ch('"') && c != ch('\'') {
            return Err(self.error("Expecting quoted attribute value"));
        }
        let value = self.parse_string(c)?;

        // check namespace declaration "xmlns" or "xmlns:prefix"
        match &prefix {
            None => {
                if name == "xmlns" {
                    self.push_ns("", &value);
                }
            }
            Some(p) => {
                if p == "xmlns" {
                    self.push_ns(&name, &value);
                    prefix = None;
                    name = format!("xmlns:{}", name);
                } else if p.eq_ignore_ascii_case("xml") {
                    prefix = None;
                    name = format!("xml:{}", name);
                }
            }
        }

        // add attribute using raw prefix string - we will resolve later in
        // parse_elem_start
        self.stack[at].attr.push(XAttr { name, ns: None, value });
        Ok(prefix)
    }

    /// Parse an element or attribute name of the format `[<prefix>:]name` and store result
    /// in prefix and name fields.
    fn parse_qname(&mut self, c: i32) -> Result<(), XException> {
        self.prefix = None;
        self.name = self.parse_name(c)?;

        let c = self.read()?;
        if c == ch(':') {
            self.prefix = Some(std::mem::take(&mut self.name));
            let c = self.read()?;
            self.name = self.parse_name(c)?;
        } else {
            self.pushback = c;
        }
        Ok(())
    }

    /// Parse a string literal token "..." or '...'
    fn parse_string(&mut self, quote: i32) -> Result<String, XException> {
        self.buf.clear();
        loop {
            let c = self.read()?;
            if c == quote {
                break;
            }
            let d = self.to_char_data(c)?;
            self.buf.push(d as u16);
        }
        Ok(units_to_string(&self.buf))
    }

    /// Parse an XML name token.
    fn parse_name(&mut self, c: i32) -> Result<String, XException> {
        if !is_name(c) {
            return Err(self.error("Expected XML name"));
        }

        self.buf.clear();
        self.buf.push(c as u16);
        let mut c;
        loop {
            c = self.read()?;
            if !is_name(c) {
                break;
            }
            self.buf.push(c as u16);
        }
        self.pushback = c;

        Ok(units_to_string(&self.buf))
    }

    /// Parse a CDATA section.
    fn parse_cdata(&mut self) -> Result<(), XException> {
        self.text_units.clear();

        let (mut c1, mut c0) = (-1, -1);
        loop {
            let c2 = c1;
            c1 = c0;
            c0 = self.read()?;
            if c2 == ch(']') && c1 == ch(']') && c0 == ch('>') {
                let len = self.text_units.len() - 2;
                self.text_units.truncate(len);
                self.text = XText { data: units_to_string(&self.text_units), cdata: true };
                return Ok(());
            }
            self.text_units.push(c0 as u16);
        }
    }

    /// Parse a character data text section.  Return false if all the text was whitespace
    /// only.
    fn parse_text(&mut self, c: i32) -> Result<bool, XException> {
        self.text_units.clear();
        let d = self.to_char_data(c)?;
        self.text_units.push(d as u16);
        let mut got_text = !is_space(c);

        loop {
            let c = match self.read() {
                Ok(c) => c,
                Err(e) if e.is_eof() => {
                    if got_text {
                        return Err(e);
                    }
                    return Ok(false);
                }
                Err(e) => return Err(e),
            };

            if c == ch('<') {
                self.pushback = c;
                if got_text {
                    self.text = XText { data: units_to_string(&self.text_units), cdata: false };
                }
                return Ok(got_text);
            }

            if !is_space(c) {
                got_text = true;
            }
            let d = self.to_char_data(c)?;
            self.text_units.push(d as u16);
        }
    }

    ////////////////////////////////////////////////////////////////
    // Skip Utils
    ////////////////////////////////////////////////////////////////

    /// Skip [3] Space = ' ' '\n' '\r' '\t'.  Return true if one or more space chars found.
    fn skip_space(&mut self) -> Result<bool, XException> {
        let mut c = self.read()?;
        if !is_space(c) {
            self.pushback = c;
            return Ok(false);
        }

        loop {
            c = self.read()?;
            if !is_space(c) {
                break;
            }
        }
        self.pushback = c;
        Ok(true)
    }

    /// Skip [15] Comment := `<!-- ... -->`
    fn skip_comment(&mut self) -> Result<(), XException> {
        let (mut c1, mut c0) = (-1, -1);
        loop {
            let c2 = c1;
            c1 = c0;
            c0 = self.read()?;
            if c2 == ch('-') && c1 == ch('-') {
                if c0 != ch('>') {
                    return Err(self.error("Cannot have -- in middle of comment"));
                }
                return Ok(());
            }
        }
    }

    /// Skip [16] PI := `<? ... ?>`
    fn skip_pi(&mut self) -> Result<(), XException> {
        let mut c0 = -1;
        loop {
            let c1 = c0;
            c0 = self.read()?;
            if c1 == ch('?') && c0 == ch('>') {
                return Ok(());
            }
        }
    }

    /// Skip [28] DocType := `<!DOCTYPE ... >`
    fn skip_doc_type(&mut self) -> Result<(), XException> {
        let mut depth = 1;
        loop {
            let c = self.read()?;
            if c == ch('<') {
                depth += 1;
            }
            if c == ch('>') {
                depth -= 1;
            }
            if depth == 0 {
                return Ok(());
            }
        }
    }

    ////////////////////////////////////////////////////////////////
    // Consume Utils
    ////////////////////////////////////////////////////////////////

    /// Read from the stream and verify that the next characters match the specified
    /// String.
    fn consume(&mut self, s: &str) -> Result<(), XException> {
        for expected in s.chars() {
            if self.read()? != ch(expected) {
                let msg = format!("Expected '{}'", s);
                return Err(self.error(&msg));
            }
        }
        Ok(())
    }

    ////////////////////////////////////////////////////////////////
    // Read
    ////////////////////////////////////////////////////////////////

    /// Read the next character from the stream:
    ///  - handle pushbacks
    ///  - updates the line and col count
    ///  - normalizes line breaks
    ///  - return an EOF exception if end of stream reached
    fn read(&mut self) -> Result<i32, XException> {
        // check pushback
        let c = self.pushback;
        if c != -1 {
            self.pushback = -1;
            return Ok(c);
        }

        // read the next character
        let c = self.input.read()?;
        if c < 0 {
            return Err(XException::eof("Unexpected EOF in XML input"));
        }

        // update line:col and normalize line breaks (2.11)
        if c == ch('\n') {
            self.line += 1;
            self.col = 0;
            Ok(ch('\n'))
        } else if c == ch('\r') {
            let look_ahead = self.input.read()?;
            if look_ahead != ch('\n') {
                self.pushback = look_ahead;
            }
            self.line += 1;
            self.col = 0;
            Ok(ch('\n'))
        } else {
            self.col += 1;
            Ok(c)
        }
    }

    /// Read the specified char is the amp (&) then resolve the entity otherwise just return
    /// the char.  If the character is markup then return an exception.
    fn to_char_data(&mut self, c: i32) -> Result<i32, XException> {
        if c == ch('<') {
            return Err(self.error("Invalid markup in char data"));
        }

        if c != ch('&') {
            return Ok(c);
        }

        let mut c = self.read()?;

        // &#_; and &#x_;
        if c == ch('#') {
            c = self.input.read()?;
            self.col += 1;
            let mut x: i32 = 0;
            let mut base = 10;
            if c == ch('x') {
                base = 16;
            } else {
                x = self.to_num(x, c, base)?;
            }
            c = self.input.read()?;
            self.col += 1;
            while c != ch(';') {
                x = self.to_num(x, c, base)?;
                c = self.input.read()?;
                self.col += 1;
            }
            // (char)x
            return Ok(x as u16 as i32);
        }

        let mut ebuf: Vec<u16> = vec![c as u16];
        loop {
            c = self.read()?;
            if c == ch(';') {
                break;
            }
            ebuf.push(c as u16);
        }
        let entity = units_to_string(&ebuf);

        match entity.as_str() {
            "lt" => Ok(ch('<')),
            "gt" => Ok(ch('>')),
            "amp" => Ok(ch('&')),
            "quot" => Ok(ch('"')),
            "apos" => Ok(ch('\'')),
            _ => {
                let msg = format!("Unsupported entity &{};", entity);
                Err(self.error(&msg))
            }
        }
    }

    fn to_num(&self, x: i32, c: i32, base: i32) -> Result<i32, XException> {
        let x = x.wrapping_mul(base);
        if (ch('0')..=ch('9')).contains(&c) {
            return Ok(x.wrapping_add(c - ch('0')));
        } else if base == 16 {
            if (ch('a')..=ch('f')).contains(&c) {
                return Ok(x.wrapping_add(10 + (c - ch('a'))));
            } else if (ch('A')..=ch('F')).contains(&c) {
                return Ok(x.wrapping_add(10 + (c - ch('A'))));
            }
        }
        Err(self.error(&format!("Expected base {} number", base)))
    }

    ////////////////////////////////////////////////////////////////
    // Namespace Scoping
    ////////////////////////////////////////////////////////////////

    /// Map the prefix string to a XNs instance declared in the current element or ancestor
    /// element.
    fn prefix_to_ns(&self, prefix: &str) -> Result<Arc<XNs>, XException> {
        for i in (0..self.depth).rev() {
            for ns in &self.ns_stack[i] {
                if ns.prefix == prefix {
                    return Ok(ns.clone());
                }
            }
        }
        Err(self.error(&format!("Undeclared namespace prefix '{}'", prefix)))
    }

    /// Push a namespace onto the stack at the current depth.
    fn push_ns(&mut self, prefix: &str, value: &str) {
        // make ns instance
        let ns = Arc::new(XNs::new(prefix, value));

        // update default_ns
        if prefix.is_empty() {
            if value.is_empty() {
                self.default_ns = None;
            } else {
                self.default_ns = Some(ns.clone());
            }
        }

        // update stack
        self.ns_stack[self.depth - 1].push(ns);
    }

    /// Recalculate what the default namespace should be because we just popped the element
    /// that declared the default namespace last.
    fn re_eval_default_ns(&mut self) {
        self.default_ns = None;
        for i in (0..self.depth).rev() {
            for ns in &self.ns_stack[i] {
                if ns.is_default() {
                    if !ns.uri.is_empty() {
                        self.default_ns = Some(ns.clone());
                    }
                    return;
                }
            }
        }
    }

    ////////////////////////////////////////////////////////////////
    // Stack
    ////////////////////////////////////////////////////////////////

    /// Push a new XElem on the stack.  The stack itself only allocates a new XElem the
    /// first time a given depth is reached.  Further pushes at that depth will always reuse
    /// the last XElem from the given depth.
    fn push(&mut self) -> Result<(), XException> {
        if self.depth >= MAX_DEPTH {
            return Err(XException::of_class(
                "java.lang.ArrayIndexOutOfBoundsException",
                format!("Index {} out of bounds for length {}", MAX_DEPTH, MAX_DEPTH),
            ));
        }

        // attempt to reuse element from given depth, allocate instance if necessary
        if self.stack.len() <= self.depth {
            self.stack.push(XElem::default());
            self.ns_stack.push(Vec::new());
        }

        // init element
        self.stack[self.depth].clear_attr();

        // increase stack size
        self.depth += 1;
        Ok(())
    }

    /// Pop decreases the element depth, but leaves the actual element in the stack for
    /// reuse.  However we do need to re-evaluate our namespace scope if the popped element
    /// declared namespaces.
    fn pop(&mut self) {
        self.depth -= 1;

        if !self.ns_stack[self.depth].is_empty() {
            self.ns_stack[self.depth].clear();
            self.re_eval_default_ns();
        }
    }

    ////////////////////////////////////////////////////////////////
    // Error
    ////////////////////////////////////////////////////////////////

    /// Make an XException using with current line and column.
    fn error(&self, msg: &str) -> XException {
        XException::new(msg, Some(XLocation::new(Some(&self.filename), self.line, self.col)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(xml: &str) -> Result<XElem, XException> {
        XParser::from_str("test.xml", xml).parse()
    }

    fn err(xml: &str) -> String {
        let e = parse(xml).unwrap_err();
        match &e.location {
            Some(loc) => format!("{} [{}]", e.to_java_string(), loc),
            None => e.to_java_string(),
        }
    }

    #[test]
    fn simple_tree() {
        let root = parse("<?xml version='1.0'?>\n<!-- c -->\n<root a='1' b=\"two\">\n  <kid/>\n  <kid x='y'>text &amp; more</kid>\n</root>\n").unwrap();
        assert_eq!(root.name(), "root");
        assert_eq!(root.line(), 3);
        assert_eq!(root.location().to_string(), "test.xml:3");
        assert_eq!(root.get("a").unwrap(), "1");
        assert_eq!(root.get("b").unwrap(), "two");
        let kids = root.elems_named("kid");
        assert_eq!(kids.len(), 2);
        assert_eq!((kids[0].line(), kids[1].line()), (4, 5));
        assert_eq!(kids[1].string(), Some("text & more"));
        assert_eq!(root.content_size(), 2); // whitespace only text is dropped
        assert_eq!(root.write_to_string(), "<root a=\"1\" b=\"two\">\n <kid/>\n <kid x=\"y\">text &amp; more</kid>\n</root>\n");
    }

    #[test]
    fn text_and_entities() {
        let root = parse("<r a='&lt;&gt;&amp;&quot;&apos;&#65;&#x42;&#x20ac;'> x <![CDATA[<raw> & ]]]]> y<k/>z\r\nw\rv</r>").unwrap();
        assert_eq!(root.get("a").unwrap(), "<>&\"'AB\u{20ac}");
        assert_eq!(root.content_size(), 5);
        assert_eq!(root.text_at(0).unwrap().string(), " x ");
        let cdata = root.text_at(1).unwrap();
        assert!(cdata.is_cdata());
        assert_eq!(cdata.string(), "<raw> & ]]");
        assert_eq!(root.text_at(2).unwrap().string(), " y");
        assert_eq!(root.text_at(4).unwrap().string(), "z\nw\nv");
        // numeric references are truncated to 16 bits, not validated
        assert_eq!(parse("<r>&#x10041;&#x;</r>").unwrap().string(), Some("A\u{0}"));
    }

    #[test]
    fn namespaces() {
        let root = parse("<a:root xmlns:a='urn:a' xmlns='urn:d' a:x='1' y='2' xml:lang='en'><kid/><a:kid/><z xmlns=''><q/></z><kid2/></a:root>").unwrap();
        assert_eq!((root.prefix(), root.uri(), root.qname().as_str()), (Some("a"), Some("urn:a"), "a:root"));
        assert_eq!(root.attr_name(0), "xmlns:a");
        assert_eq!(root.attr_name(1), "xmlns");
        assert_eq!(root.attr_ns(2).unwrap().uri(), "urn:a");
        assert!(root.attr_ns(3).is_none());
        assert_eq!(root.attr_name(4), "xml:lang");
        assert_eq!(root.get("y").unwrap(), "2");
        assert!(root.get_opt("x").is_none());
        assert_eq!(root.get_ns(Some(&XNs::new("zz", "urn:a")), "x").unwrap(), "1");
        let kids = root.elems();
        assert_eq!(kids[0].uri(), Some("urn:d"));
        assert_eq!(kids[0].qname(), "kid");
        assert_eq!(kids[1].uri(), Some("urn:a"));
        assert_eq!(kids[2].uri(), None);
        assert_eq!(kids[2].elems()[0].uri(), None);
        assert_eq!(kids[3].uri(), Some("urn:d")); // default namespace restored
        assert_eq!(root.elems_ns(Some(&XNs::new("", "urn:d"))).len(), 2);
        assert_eq!(root.to_string(), "<a:root xmlns:a='urn:a' xmlns='urn:d' a:x='1' y='2' xml:lang='en'>");
    }

    #[test]
    fn pull_api() {
        let mut p = XParser::from_str("p.xml", "<a>\n <b x='1'/>t<c>u</c>\n</a>");
        assert_eq!(p.type_(), 0);
        assert!(p.elem().is_none());
        assert_eq!(p.next().unwrap(), XParser::ELEM_START);
        assert_eq!((p.depth(), p.elem().unwrap().name()), (1, "a"));
        assert!(p.text().is_none());
        assert_eq!(p.next().unwrap(), XParser::ELEM_START);
        assert_eq!((p.depth(), p.elem().unwrap().name(), p.line()), (2, "b", 2));
        assert_eq!(p.elem().unwrap().get("x").unwrap(), "1");
        assert_eq!(p.elem_at(0).unwrap().name(), "a");
        assert!(p.elem_at(2).is_none());
        assert_eq!(p.next().unwrap(), XParser::ELEM_END);
        assert_eq!((p.depth(), p.elem().unwrap().name()), (2, "b"));
        assert_eq!(p.next().unwrap(), XParser::TEXT);
        assert_eq!((p.depth(), p.text().unwrap().string()), (1, "t"));
        assert_eq!(p.next().unwrap(), XParser::ELEM_START);
        p.skip().unwrap();
        assert_eq!((p.type_(), p.depth(), p.elem().unwrap().name()), (XParser::ELEM_END, 2, "c"));
        assert_eq!(p.next().unwrap(), XParser::ELEM_END);
        assert_eq!((p.depth(), p.column()), (1, 4));
        assert_eq!(p.next().unwrap(), XParser::EOF);
        assert_eq!(p.depth(), 0);
        assert_eq!(p.next().unwrap(), XParser::EOF);
        assert_eq!(p.get_encoding().unwrap(), "UTF-8");

        let mut p = XParser::from_str("p.xml", "<a><b><c/></b><d/></a>");
        p.next().unwrap();
        p.next().unwrap();
        let b = p.parse_current().unwrap();
        assert_eq!((b.name(), b.elems().len()), ("b", 1));
        assert_eq!(p.next().unwrap(), XParser::ELEM_START);
        assert_eq!(p.elem().unwrap().name(), "d");
        p.skip_to(1).unwrap();
        assert_eq!(p.next().unwrap(), XParser::EOF);
        assert_eq!(p.skip().unwrap_err().to_java_string(), "java.io.EOFException: Unexpected EOF in XML");
    }

    #[test]
    fn errors() {
        assert_eq!(err(""), "sedona.xml.XException: Expecting element start [test.xml:1]");
        assert_eq!(err("  \n "), "sedona.xml.XException: Expecting element start [test.xml:2:1]");
        assert_eq!(err("text"), "java.io.EOFException: Unexpected EOF in XML input");
        assert_eq!(err("<a>"), "java.io.EOFException: Unexpected EOF in XML element");
        assert_eq!(err("<a><b></a>"), "sedona.xml.XException: Expecting end of element 'b'[1] [test.xml:1:10]");
        assert_eq!(err("<a></b>"), "sedona.xml.XException: Expecting end of element 'a'[1] [test.xml:1:7]");
        assert_eq!(err("<a x=1/>"), "sedona.xml.XException: Expecting quoted attribute value [test.xml:1:6]");
        assert_eq!(err("<a x/>"), "sedona.xml.XException: Expecting '=' [test.xml:1:5]");
        assert_eq!(err("<a x='1'y='2'/>"), "sedona.xml.XException: Expecting space before attribute [test.xml:1:9]");
        assert_eq!(err("<a/ >"), "sedona.xml.XException: Expecting /> empty element [test.xml:1:4]");
        assert_eq!(err("<a>&foo;</a>"), "sedona.xml.XException: Unsupported entity &foo; [test.xml:1:8]");
        assert_eq!(err("<a>&#zz;</a>"), "sedona.xml.XException: Expected base 10 number [test.xml:1:6]");
        assert_eq!(err("<a>&#xzz;</a>"), "sedona.xml.XException: Expected base 16 number [test.xml:1:7]");
        assert_eq!(err("<a x='<'/>"), "sedona.xml.XException: Invalid markup in char data [test.xml:1:7]");
        assert_eq!(err("<p:a/>"), "sedona.xml.XException: Undeclared namespace prefix 'p' [test.xml:1:6]");
        assert_eq!(err("<a p:x='1'/>"), "sedona.xml.XException: Undeclared namespace prefix 'p' [test.xml:1:12]");
        assert_eq!(err("<!-- a -- b --><a/>"), "sedona.xml.XException: Cannot have -- in middle of comment [test.xml:1:10]");
        assert_eq!(err("<!-x--><a/>"), "sedona.xml.XException: Expecting comment [test.xml:1:4]");
        assert_eq!(err("<!ELEMENT><a/>"), "sedona.xml.XException: Unexpected markup [test.xml:1:3]");
        assert_eq!(err("<![CDATA x]]><a/>"), "sedona.xml.XException: Expected 'CDATA[' [test.xml:1:9]");
        assert_eq!(err("<!DOCTIPE><a/>"), "sedona.xml.XException: Expected 'OCTYPE' [test.xml:1:7]");
        assert_eq!(err("</a>"), "sedona.xml.XException: Element end without start [test.xml:1:4]");
        assert_eq!(err("< a/>"), "sedona.xml.XException: Expected XML name [test.xml:1:2]");
        assert_eq!(err("<a></a x>"), "sedona.xml.XException: Expecting > end of element [test.xml:1:8]");
        assert_eq!(err("<a>\u{1F600}</a>"), "java.io.UTFDataFormatException");
    }

    #[test]
    fn prolog_doctype_and_depth() {
        let root = parse("<?xml version=\"1.0\"?><!DOCTYPE a [ <!ELEMENT a (b)> ]><a/>").unwrap();
        assert_eq!(root.name(), "a");
        let deep = format!("{}{}", "<a>".repeat(256), "</a>".repeat(256));
        assert!(parse(&deep).is_ok());
        let too_deep = format!("{}{}", "<a>".repeat(257), "</a>".repeat(257));
        assert_eq!(
            parse(&too_deep).unwrap_err().to_java_string(),
            "java.lang.ArrayIndexOutOfBoundsException: Index 256 out of bounds for length 256"
        );
    }

    #[test]
    fn encodings_and_factories() {
        let utf16: Vec<u8> = [0xFEu8, 0xFF].into_iter().chain("<a x='\u{e9}'/>".encode_utf16().flat_map(|u| u.to_be_bytes())).collect();
        let mut p = XParser::from_bytes("u16", utf16);
        assert_eq!(p.get_encoding().unwrap(), "UTF-16BE");
        assert_eq!(p.parse().unwrap().get("x").unwrap(), "\u{e9}");
        let mut p = XParser::make("stream", &b"\xEF\xBB\xBF<a/>"[..]).unwrap();
        assert_eq!(p.parse().unwrap().name(), "a");

        let path = std::env::temp_dir().join(format!("sedona-xparser-test-{}.xml", std::process::id()));
        std::fs::write(&path, "<file>\n<kid/></file>").unwrap();
        let root = XParser::from_file(&path).unwrap().parse().unwrap();
        assert_eq!(root.elem("kid").unwrap().location().to_string(), format!("{}:2", path.display()));
        std::fs::remove_file(&path).unwrap();
        assert_eq!(
            XParser::from_file(&path).map(|_| ()).map_err(|e| format!("{}: {}", e.class, e.msg)),
            Err(format!("java.io.FileNotFoundException: {} (No such file or directory)", path.display()))
        );
        let dir = std::env::temp_dir();
        assert_eq!(
            XParser::from_file(&dir).map(|_| ()).map_err(|e| format!("{}: {}", e.class, e.msg)),
            Err(format!("java.io.FileNotFoundException: {} (Is a directory)", dir.display()))
        );
    }
}
