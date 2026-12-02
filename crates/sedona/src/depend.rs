//! Port of `sedona.Depend`.

use crate::util::java;
use crate::util::{Exception, Result, Version};
use crate::xml::{XElem, XException, XWriter};
use std::fmt;

/// Depend models a dependency as a kit name and a version constraint.  Convention for
/// Sedona kits is a four part version format of `major.minor.build.patch`.
///
/// The string format for Depend:
///
/// ```text
///   depend        := name space* constraints
///   constraints   := constraint [space* "," space* constraint]*
///   constraint    := versionSimple | versionPlus | versionExact | versionRange | checksum
///   versionSimple := version
///   versionPlus   := version space* "+"
///   versionExact  := version space* "="
///   versionRange  := version space* "-" space* version
///   version       := digit ["." digit]*
///   checksum      := "0x" 8 hex digits
///   digit         := "0" - "9"
/// ```
///
/// Note a simple version constraint such as "foo 1.2" really means "1.2.*" - it will match
/// all build numbers and patch numbers within "1.2".  Likewise "foo 1.2.64" will match all
/// patch numbers within the "1.2.64" build.  The "+" plus sign is used to specify a given
/// version and anything greater.  The "=" equals sign is used to specify an exact version
/// match.  Hence, "foo 1.2.64=" would match "1.2.64", but not "1.2", or "1.2.64.1".  The
/// "-" dash is used to specify an inclusive range.  When using a range, then end version
/// is matched using the same rules as a simple version - for example "4", "4.2", and
/// "4.0.99" are all matches for "foo 1.2-4".  You may specify a list of potential
/// constraints separated by commas.  Multiple version dependencies are evaluated using a
/// logical OR - any one match is considered an overall match.  A version constraint and a
/// checksum constraint are evaluated using a logical AND.
///
/// ```text
/// Examples:
///    "foo 1.2"        Any version of foo 1.2 with any build or patch number
///    "foo 1.2.64"     Any version of foo 1.2.64 with any patch number
///    "foo 0+"         Any version of foo - version wildcard
///    "foo 1.2+"       Any version of foo 1.2 or greater
///    "foo 1.2.64="    Only foo version 1.2.64
///    "foo 1.2.64=,0xaabbccdd" Only foo version 1.2.64 with checksum 0xaabbccdd
///    "foo 1.2-1.4"    Any version between 1.2 and 1.4 inclusive
///    "foo 1.2,1.4"    Any version of 1.2 or 1.4
///    "foo 0x1b02d4fc" Any version of foo with a checksum of 0x1b02d4fc
///    "foo 1.0, 0x1b02d4fc" Any version of foo 1.0 and a checksum of 0x1b02d4fc
/// ```
#[derive(Debug, Clone)]
pub struct Depend {
    name: String,
    constraints: Vec<Constraint>,
}

#[derive(Debug, Clone)]
struct Constraint {
    version: Option<Version>,
    is_plus: bool,
    is_exact: bool,
    end_version: Option<Version>,
    checksum: i32,
}

impl Constraint {
    fn new() -> Constraint {
        Constraint { version: None, is_plus: false, is_exact: false, end_version: None, checksum: -1 }
    }
}

impl Depend {
    ////////////////////////////////////////////////////////////////
    // Construction
    ////////////////////////////////////////////////////////////////

    /// Parse the string format (see the type documentation).  Any problem is an
    /// `IllegalArgumentException: Invalid Depend: '<s>'`.
    pub fn parse(s: &str) -> Result<Depend> {
        Parser::new(s).parse().ok_or_else(|| Exception::illegal_argument(format!("Invalid Depend: '{}'", s)))
    }

    /// A dependency on a kit with exactly the given checksum.
    pub fn make_checksum(name: &str, checksum: i32) -> Depend {
        let mut c = Constraint::new();
        c.checksum = checksum;
        Depend { name: name.to_string(), constraints: vec![c] }
    }

    ////////////////////////////////////////////////////////////////
    // Identity
    ////////////////////////////////////////////////////////////////

    /// Get the kit name of this dependency.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Hash is based on toString representation.
    pub fn hash_code(&self) -> i32 {
        java::string_hash_code(&self.to_string())
    }

    ////////////////////////////////////////////////////////////////
    // Constraints
    ////////////////////////////////////////////////////////////////

    /// Get the number of version constraints.  There is always at least one constraint.
    pub fn size(&self) -> usize {
        self.constraints.len()
    }

    /// Get the version constraint at specified index:
    ///   - versionSimple: returns the version
    ///   - versionPlus:   returns the version
    ///   - versionExact:  returns the version
    ///   - versionRange:  returns the start version
    ///   - checksum:      returns `None`
    pub fn version(&self, index: usize) -> Option<&Version> {
        self.constraints[index].version.as_ref()
    }

    /// Return if the constraint at the specified index is a versionPlus.
    pub fn is_plus(&self, index: usize) -> bool {
        self.constraints[index].is_plus
    }

    /// Return if the constraint at the specified index is a versionExact.
    pub fn is_exact(&self, index: usize) -> bool {
        self.constraints[index].is_exact
    }

    /// Return if the constraint at the specified index is a versionRange.
    pub fn is_range(&self, index: usize) -> bool {
        self.constraints[index].end_version.is_some()
    }

    /// Return the ending version if versionRange, `None` for the other constraints.
    pub fn end_version(&self, index: usize) -> Option<&Version> {
        self.constraints[index].end_version.as_ref()
    }

    /// Get the checksum constraint at specified index: the checksum for a checksum
    /// constraint, -1 for the version constraints.
    pub fn checksum(&self, index: usize) -> i32 {
        self.constraints[index].checksum
    }

    ////////////////////////////////////////////////////////////////
    // Match
    ////////////////////////////////////////////////////////////////

    /// Convenience for `match_(Some(v), -1)`.
    pub fn match_version(&self, v: &Version) -> bool {
        self.match_(Some(v), -1)
    }

    /// Convenience for `match_(None, checksum)`.
    pub fn match_checksum(&self, checksum: i32) -> bool {
        self.match_(None, checksum)
    }

    /// Return if the specified version is a match against this dependencies constraints
    /// (the original's `match(Version, int)`; a checksum of -1 means "no checksum").  See
    /// the type documentation for matching rules.
    pub fn match_(&self, v: Option<&Version>, checksum: i32) -> bool {
        let mut ver_test = false;
        let mut checksum_test = false;
        let mut ver_match = false;
        let mut checksum_match = false;

        for c in &self.constraints {
            // keep track of what kind of tests are passed in
            // and what kind of constrainsts we have
            if c.checksum != -1 {
                checksum_test = checksum != -1;
            } else {
                ver_test = v.is_some();
            }

            // match checksum
            if checksum != -1 {
                checksum_match |= c.checksum == checksum;
            }

            // match version
            if let Some(v) = v {
                ver_match |= match_version(c, v);
            }
        }

        if ver_test {
            if checksum_test {
                ver_match & checksum_match
            } else {
                ver_match
            }
        } else {
            checksum_match
        }
    }

    ////////////////////////////////////////////////////////////////
    // XML
    ////////////////////////////////////////////////////////////////

    /// Encode this dependency into a XML document.
    pub fn encode_xml(&self, out: &mut XWriter<'_>) {
        out.w("  <depend ").attr("on", self.to_string()).w("/>\n");
    }

    /// Decode this dependency information from a XML document.
    pub fn decode_xml(xml: &XElem) -> std::result::Result<Depend, XException> {
        Ok(Depend::parse(xml.get("on")?)?)
    }
}

fn match_version(c: &Constraint, v: &Version) -> bool {
    let version = match &c.version {
        None => return false,
        Some(version) => version,
    };
    if c.is_plus {
        // versionPlus
        version.compare_to(v) <= 0
    } else if c.is_exact {
        // versionExact
        version.compare_to(v) == 0
    } else if let Some(end_version) = &c.end_version {
        // versionRange
        version.compare_to(v) <= 0 && (end_version.compare_to(v) >= 0 || do_match(end_version, v))
    } else {
        // versionSimple
        do_match(version, v)
    }
}

fn do_match(a: &Version, b: &Version) -> bool {
    if a.size() > b.size() {
        return false;
    }
    (0..a.size()).all(|i| a.get(i) == b.get(i))
}

impl fmt::Display for Depend {
    /// Get the normalized string format of this dependency.  Normalized dependency
    /// strings do not contain any optional spaces.  See the type documentation for the
    /// format.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ", self.name)?;
        for (i, c) in self.constraints.iter().enumerate() {
            if i > 0 {
                f.write_str(",")?;
            }
            match &c.version {
                None => write!(f, "0x{}", java::int_to_hex_string(c.checksum))?,
                Some(version) => {
                    write!(f, "{}", version)?;
                    if c.is_plus {
                        f.write_str("+")?;
                    }
                    if c.is_exact {
                        f.write_str("=")?;
                    }
                    if let Some(end_version) = &c.end_version {
                        write!(f, "-{}", end_version)?;
                    }
                }
            }
        }
        Ok(())
    }
}

impl PartialEq for Depend {
    /// Equality is based on toString representation.
    fn eq(&self, other: &Depend) -> bool {
        self.to_string() == other.to_string()
    }
}

impl Eq for Depend {}

impl std::hash::Hash for Depend {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.to_string().hash(state);
    }
}

impl std::str::FromStr for Depend {
    type Err = Exception;

    fn from_str(s: &str) -> Result<Depend> {
        Depend::parse(s)
    }
}

impl XElem {
    /// Get a Depend attribute by the specified name.  If not found or if the value cannot
    /// be parsed then return an XException.
    pub fn get_depend(&self, name: &str) -> std::result::Result<Depend, XException> {
        let v = self.get(name)?;
        Depend::parse(v)
            .map_err(|_| XException::new(format!("Invalid depend attr {}='{}'", name, v), Some(self.location())))
    }
}

////////////////////////////////////////////////////////////////
// Parser
////////////////////////////////////////////////////////////////

/// The original's parser, which reports every problem by throwing; here every step
/// returns `None` instead.
struct Parser {
    /// The current char, -1 at the end of the string.
    cur: i32,
    pos: usize,
    len: usize,
    str: Vec<u16>,
}

impl Parser {
    fn new(str: &str) -> Parser {
        let str: Vec<u16> = str.encode_utf16().collect();
        let mut p = Parser { cur: 0, pos: 0, len: str.len(), str };
        p.consume();
        p
    }

    fn parse(&mut self) -> Option<Depend> {
        let name = self.name()?;
        let mut constraints = vec![self.constraint()?];
        while self.cur == ',' as i32 {
            self.consume();
            self.consume_spaces();
            constraints.push(self.constraint()?);
        }
        if self.pos <= self.len {
            return None;
        }
        Some(Depend { name, constraints })
    }

    fn name(&mut self) -> Option<String> {
        let mut s: Vec<u16> = Vec::new();
        while self.cur != ' ' as i32 {
            if self.cur < 0 {
                return None;
            }
            s.push(self.cur as u16);
            self.consume();
        }
        self.consume_spaces();
        if s.is_empty() {
            return None;
        }
        Some(String::from_utf16_lossy(&s))
    }

    fn constraint(&mut self) -> Option<Constraint> {
        let mut c = Constraint::new();
        if self.cur == '0' as i32 && self.peek() == 'x' as i32 {
            c.checksum = self.checksum();
            return Some(c);
        }

        c.version = Some(self.version()?);
        self.consume_spaces();
        if self.cur == '+' as i32 {
            c.is_plus = true;
            self.consume();
            self.consume_spaces();
        } else if self.cur == '=' as i32 {
            c.is_exact = true;
            self.consume();
            self.consume_spaces();
        } else if self.cur == '-' as i32 {
            self.consume();
            self.consume_spaces();
            c.end_version = Some(self.version()?);
            self.consume_spaces();
        }
        Some(c)
    }

    fn version(&mut self) -> Option<Version> {
        let mut segs = [0i32; 8];
        let mut seg = self.consume_digit()?;
        let mut n = 0;
        loop {
            if ('0' as i32..='9' as i32).contains(&self.cur) {
                seg = seg.wrapping_mul(10).wrapping_add(self.consume_digit()?);
            } else {
                if n >= segs.len() {
                    return None;
                }
                segs[n] = seg;
                n += 1;
                seg = 0;
                if self.cur != '.' as i32 {
                    break;
                }
                self.consume();
            }
        }
        Version::from_segments(&segs, n).ok()
    }

    fn checksum(&mut self) -> i32 {
        self.consume(); // 0
        self.consume(); // x
        let mut v: i32 = 0;
        while let Some(digit) = self.consume_hex_digit() {
            v = (v << 4) | digit;
        }
        v
    }

    fn consume_digit(&mut self) -> Option<i32> {
        if ('0' as i32..='9' as i32).contains(&self.cur) {
            let digit = self.cur - '0' as i32;
            self.consume();
            return Some(digit);
        }
        None
    }

    fn consume_hex_digit(&mut self) -> Option<i32> {
        let digit = u8::try_from(self.cur).ok().and_then(|c| (c as char).to_digit(16))?;
        self.consume();
        Some(digit as i32)
    }

    fn consume_spaces(&mut self) {
        while self.cur == ' ' as i32 {
            self.consume();
        }
    }

    fn peek(&self) -> i32 {
        if self.pos >= self.len {
            return -1;
        }
        self.str[self.pos] as i32
    }

    fn consume(&mut self) {
        if self.pos < self.len {
            self.cur = self.str[self.pos] as i32;
            self.pos += 1;
        } else {
            self.cur = -1;
            self.pos = self.len + 1;
        }
    }
}
