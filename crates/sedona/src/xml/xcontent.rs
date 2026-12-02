//! Port of `sedona.xml.XContent`.

use super::{XElem, XText, XWriter};

/// XContent is the super class of the various element content classes: an element child is
/// either a nested element or text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum XContent {
    Elem(XElem),
    Text(XText),
}

impl XContent {
    /// The element, if this content is one.
    pub fn as_elem(&self) -> Option<&XElem> {
        match self {
            XContent::Elem(e) => Some(e),
            XContent::Text(_) => None,
        }
    }

    /// The element, mutably, if this content is one.
    pub fn as_elem_mut(&mut self) -> Option<&mut XElem> {
        match self {
            XContent::Elem(e) => Some(e),
            XContent::Text(_) => None,
        }
    }

    /// The text, if this content is text.
    pub fn as_text(&self) -> Option<&XText> {
        match self {
            XContent::Elem(_) => None,
            XContent::Text(t) => Some(t),
        }
    }

    pub fn is_elem(&self) -> bool {
        matches!(self, XContent::Elem(_))
    }

    pub fn is_text(&self) -> bool {
        matches!(self, XContent::Text(_))
    }

    /// Write to the XWriter (an element with indent 0).
    pub fn write(&self, out: &mut XWriter<'_>) {
        match self {
            XContent::Elem(e) => e.write(out),
            XContent::Text(t) => t.write(out),
        }
    }
}

impl From<XElem> for XContent {
    fn from(e: XElem) -> XContent {
        XContent::Elem(e)
    }
}

impl From<XText> for XContent {
    fn from(t: XText) -> XContent {
        XContent::Text(t)
    }
}
