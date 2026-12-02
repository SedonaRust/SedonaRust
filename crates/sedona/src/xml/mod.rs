//! Port of package `sedona.xml`: a small XML pull parser, an in-memory element tree and a
//! writer.  Kit manifests, `kit.xml`, platform definitions, `.sax` applications and scode
//! descriptions all go through this code, and the files it writes are compared byte for
//! byte against the original's, so it is a line by line port rather than a wrapper around
//! an XML crate.
//!
//! | Java                 | Rust                                              |
//! |----------------------|---------------------------------------------------|
//! | `XParser`            | [`XParser`]                                       |
//! | `XInputStreamReader` | [`XInputStreamReader`]                            |
//! | `XElem`              | [`XElem`]                                         |
//! | `XText`              | [`XText`]                                         |
//! | `XContent`           | [`XContent`] (an enum of the two)                 |
//! | `XNs`                | [`XNs`]                                           |
//! | `XWriter`            | [`XWriter`]                                       |
//! | `XException`         | [`XException`]                                    |
//! | `XLocation`          | [`XLocation`]                                     |
//!
//! Deliberate differences from the Java API:
//!
//! * The tree is owned top-down: an element owns its content and there is no `parent()`
//!   pointer.  (Nothing in the original outside the parser itself uses `XContent.parent()`.)
//! * Strings are Rust strings.  The parser decodes exactly like the original (UTF-8 limited
//!   to three byte sequences, UTF-16 with BOM, numeric entities truncated to 16 bits), but a
//!   lone UTF-16 surrogate, which a Java `String` can hold, becomes U+FFFD.
//! * Input is read completely into memory before parsing, and the pull parser's
//!   `close()` / `parse(boolean close)` have no counterpart.
//! * Zip support (`XWriter.setZipped`, zip detection in the reader) uses the `flate2` crate
//!   for deflate; the container itself is read and written here the way
//!   `java.util.zip.ZipInputStream` / `ZipOutputStream` do.

mod xcontent;
mod xelem;
mod xexception;
mod xinput_stream_reader;
mod xlocation;
mod xns;
mod xparser;
mod xtext;
mod xwriter;

pub use xcontent::XContent;
pub use xelem::{XAttr, XElem};
pub use xexception::XException;
pub use xinput_stream_reader::XInputStreamReader;
pub use xlocation::XLocation;
pub use xns::XNs;
pub use xparser::XParser;
pub use xtext::XText;
pub use xwriter::{XWritable, XWriter};
