//! Port of package `sedona.util.sedonadev`: download from / upload to a website
//! implementing the sedonadev.org RESTful API.
//!
//! The original uses `java.net.HttpURLConnection`.  The port speaks plain HTTP/1.1 over
//! `std::net::TcpStream` ([`http`]) instead of pulling an HTTP client crate: the API is two
//! GETs and one POST against `http://` URLs.  `https://` URLs are not supported: a download
//! skips an `https` site like an unreachable one (the original downloads over TLS), an
//! upload to one fails, and an `https` redirect is not followed (as in the original, which
//! never follows a redirect to another protocol).

pub mod download;
pub mod http;
pub mod upload;

pub use upload::Upload;
