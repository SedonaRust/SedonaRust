//! Port of `sedona.xml.XLocation`.

use std::fmt;

/// XLocation stores a filename and line number (and optionally a column).  A line or
/// column of 0 means unknown.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct XLocation {
    pub file: Option<String>,
    pub line: i32,
    pub col: i32,
}

impl XLocation {
    pub fn new(file: Option<&str>, line: i32, col: i32) -> XLocation {
        XLocation { file: file.map(|s| s.to_string()), line, col }
    }

    pub fn with_line(file: Option<&str>, line: i32) -> XLocation {
        XLocation::new(file, line, 0)
    }

    pub fn with_file(file: &str) -> XLocation {
        XLocation::new(Some(file), 0, 0)
    }
}

impl fmt::Display for XLocation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.file {
            None => {
                if self.line == 0 {
                    f.write_str("Unknown")
                } else {
                    write!(f, "Line {}", self.line)
                }
            }
            Some(file) => {
                if self.line == 0 {
                    f.write_str(file)
                } else if self.col == 0 {
                    write!(f, "{}:{}", file, self.line)
                } else {
                    write!(f, "{}:{}:{}", file, self.line, self.col)
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_string() {
        assert_eq!(XLocation::default().to_string(), "Unknown");
        assert_eq!(XLocation::new(None, 7, 3).to_string(), "Line 7");
        assert_eq!(XLocation::with_file("a.xml").to_string(), "a.xml");
        assert_eq!(XLocation::with_line(Some("a.xml"), 7).to_string(), "a.xml:7");
        assert_eq!(XLocation::new(Some("a.xml"), 7, 3).to_string(), "a.xml:7:3");
        assert_eq!(XLocation::new(Some("a.xml"), 0, 3).to_string(), "a.xml");
    }
}
