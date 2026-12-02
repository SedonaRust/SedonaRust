//! A minimal HTTP/1.1 client on `std::net`, standing in for `java.net.HttpURLConnection`
//! as used by [`super::download`] and [`super::upload`].
//!
//! One request per connection (`Connection: close`), `Content-Length` and chunked response
//! bodies, and redirects followed as JDK 21's `HttpURLConnection` follows them (see
//! [`get`]).

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::TcpStream;

/// The parts of an `http://host[:port]/path?query` URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Url {
    pub host: String,
    pub port: u16,
    /// path and query, always starting with `/`
    pub path: String,
}

impl Url {
    /// Parse an `http://` URL.  A URL without a protocol or with an unknown one, or with a
    /// port `java.net.URL` rejects, is an `InvalidInput` error marked as a
    /// `java.net.MalformedURLException` with its JDK 21 text ([`java_protocol`],
    /// [`java_port`]); a port above 65535, which `URL` accepts but the connection rejects,
    /// is marked as the unchecked `java.lang.IllegalArgumentException`; another protocol
    /// is a plain `InvalidInput` error; an `http` URL this client cannot use (no `//`, no
    /// host) is an `Other` error, like the `IOException` of a site that cannot be reached.
    pub fn parse(url: &str) -> io::Result<Url> {
        match java_protocol(url) {
            Ok(p) if p == "http" => {}
            Ok(p) => return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("unsupported protocol: {}", p))),
            Err(e) => return Err(malformed(e)),
        }
        let bad = |why: &str| io::Error::new(io::ErrorKind::Other, format!("{}: {}", why, url));
        let rest = match url.split_once("://") {
            Some((_, rest)) => rest,
            None => return Err(bad("no host")),
        };
        let (authority, path) = match rest.find(|c| c == '/' || c == '?') {
            Some(i) if rest.as_bytes()[i] == b'/' => (&rest[..i], rest[i..].to_string()),
            Some(i) => (&rest[..i], format!("/{}", &rest[i..])),
            None => (rest, "/".to_string()),
        };
        // drop user info, if any
        let authority = authority.rsplit('@').next().unwrap_or(authority);
        // URLStreamHandler.parseURL: the port follows the `]` of an IPv6 literal, or the
        // first `:` of the host
        let (host, port) = if authority.starts_with('[') {
            match authority.find(']') {
                Some(i) if i > 2 => match &authority[i + 1..] {
                    "" | ":" => (&authority[..=i], -1),
                    p if p.starts_with(':') => (&authority[..=i], java_port(&p[1..])?),
                    _ => return Err(malformed(format!("Invalid authority field: {}", authority))),
                },
                _ => return Err(malformed(format!("Invalid authority field: {}", authority))),
            }
        } else {
            match authority.split_once(':') {
                Some((h, "")) => (h, -1),
                Some((h, p)) => (h, java_port(p)?),
                None => (authority, -1),
            }
        };
        if port < -1 {
            return Err(malformed(format!("Invalid port number :{}", port)));
        }
        if host.is_empty() {
            return Err(bad("no host"));
        }
        let port = match port {
            -1 => 80,
            p => u16::try_from(p).map_err(|_| java_error(io::ErrorKind::InvalidInput, ILLEGAL_ARGUMENT, format!("port out of range:{}", p)))?,
        };
        Ok(Url { host: host.to_string(), port, path })
    }
}

/// The port number of a URL, as `Integer.parseInt(host, ind + 1, host.length(), 10)` reads
/// it in `URLStreamHandler.parseURL`, or the `MalformedURLException` its
/// `NumberFormatException` becomes.  Only ASCII digits are digits here; `Character.digit`
/// also accepts the other Unicode decimal digits.
fn java_port(s: &str) -> io::Result<i32> {
    let chars: Vec<char> = s.chars().collect();
    // NumberFormatException.forCharSequence; the index counts UTF-16 units
    let err = |i: usize| {
        let units: usize = chars[..i].iter().map(|c| c.len_utf16()).sum();
        malformed(format!("Error at index {} in: \"{}\"", units, s))
    };
    let mut i = 0;
    let mut negative = false;
    let mut limit = -i32::MAX;
    if let Some(&first) = chars.first() {
        if first < '0' {
            if first == '-' {
                negative = true;
                limit = i32::MIN;
            } else if first != '+' {
                return Err(err(i));
            }
            i += 1;
            if i == chars.len() {
                return Err(err(i));
            }
        }
    }
    let multmin = limit / 10;
    let mut result: i32 = 0;
    while i < chars.len() {
        let digit = match chars[i].to_digit(10) {
            Some(d) if result >= multmin => d as i32,
            _ => return Err(err(i)),
        };
        result *= 10;
        if result < limit + digit {
            return Err(err(i));
        }
        result -= digit;
        i += 1;
    }
    Ok(if negative { result } else { -result })
}

/// The Java class of an exception other than a plain `IOException` that an
/// [`io::Error`] of this module stands for (its payload).
#[derive(Debug)]
pub struct JavaError {
    pub class: &'static str,
    pub message: String,
}

impl std::fmt::Display for JavaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for JavaError {}

pub const MALFORMED_URL: &str = "java.net.MalformedURLException";
pub const PROTOCOL: &str = "java.net.ProtocolException";
pub const ILLEGAL_ARGUMENT: &str = "java.lang.IllegalArgumentException";

fn java_error(kind: io::ErrorKind, class: &'static str, message: String) -> io::Error {
    io::Error::new(kind, JavaError { class, message })
}

fn malformed(message: String) -> io::Error {
    java_error(io::ErrorKind::InvalidInput, MALFORMED_URL, message)
}

/// The Java class an error of this module stands for, if it is not a plain `IOException`.
pub fn java_class(e: &io::Error) -> Option<&'static str> {
    e.get_ref().and_then(|r| r.downcast_ref::<JavaError>()).map(|j| j.class)
}

/// The Java exception an error of this module stands for.
pub fn exception(e: io::Error) -> crate::util::Exception {
    match java_class(&e) {
        Some(class) => crate::util::Exception::new(class, e.to_string()),
        None => e.into(),
    }
}

/// The protocols `java.net.URL` has a handler for in JDK 21.
pub const JAVA_PROTOCOLS: [&str; 7] = ["http", "https", "ftp", "file", "jar", "mailto", "jrt"];

/// The protocol `new URL(spec)` finds in `spec` (lower case), or the message of the
/// `MalformedURLException` it throws: `no protocol: <spec>` or `unknown protocol: <p>`.
/// As in `URL(URL, String, URLStreamHandler)`: surrounding blanks and a leading `url:` are
/// skipped, and the protocol is what precedes the first `:` if no `/` comes before it and
/// it is a valid protocol name (a letter, then letters, digits, `.`, `+` or `-`).
pub fn java_protocol(spec: &str) -> Result<String, String> {
    let trimmed = spec.trim_matches(|c: char| c <= ' ');
    let mut rest = trimmed;
    if rest.len() >= 4 && rest.is_char_boundary(4) && rest[..4].eq_ignore_ascii_case("url:") {
        rest = &rest[4..];
    }
    let mut protocol = None;
    if !rest.starts_with('#') {
        for (i, c) in rest.char_indices() {
            if c == '/' {
                break;
            }
            if c == ':' {
                let p = &rest[..i];
                let mut chars = p.chars();
                let valid = chars.next().is_some_and(|c| c.is_alphabetic())
                    && chars.all(|c| c.is_alphanumeric() || c == '.' || c == '+' || c == '-');
                if valid {
                    protocol = Some(p.to_lowercase());
                }
                break;
            }
        }
    }
    match protocol {
        None => Err(format!("no protocol: {}", spec)),
        Some(p) if !JAVA_PROTOCOLS.contains(&p.as_str()) => Err(format!("unknown protocol: {}", p)),
        Some(p) => Ok(p),
    }
}

/// An HTTP response read to its end.
#[derive(Debug, Clone)]
pub struct Response {
    /// The URL that produced this response (after redirects).
    pub url: String,
    pub status: i32,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Response {
    /// The first header with the given name (case-insensitive).
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
}

/// `http.maxRedirects`, default 20.
const MAX_REDIRECTS: u32 = 20;

/// `GET url`, following redirects as `HttpURLConnection.followRedirect` does (JDK 21):
///
/// * 300, 301, 302, 303 and 307 with a `Location` go to that location; a location with a
///   protocol other than the current one (`https` from `http`) is not followed, the 3xx
///   response is returned; a location with an unknown protocol fails with the text of a
///   `MalformedURLException` ([`MALFORMED_URL`]);
/// * 305 (use proxy) asks the same URL again through the proxy the `Location` names;
/// * 304, 306, 308 and anything else are returned as they are;
/// * the 20th redirect fails with the `java.net.ProtocolException` ([`PROTOCOL`])
///   `Server redirected too many times (20)`.
pub fn get(url: &str) -> io::Result<Response> {
    fetch("GET", url, &[], None)
}

/// `POST url` with the given body, following redirects as [`get`] does; as in
/// `HttpURLConnection` (without `http.strictPostRedirect`) a redirect other than 305 and
/// 307 turns the request into a `GET` without the body and the request headers.
pub fn post(url: &str, content_type: &str, body: &[u8]) -> io::Result<Response> {
    fetch("POST", url, &[("Content-Type", content_type)], Some(body))
}

fn fetch(method: &str, url: &str, headers: &[(&str, &str)], body: Option<&[u8]>) -> io::Result<Response> {
    let (mut method, mut headers, mut body) = (method, headers, body);
    let mut url = url.to_string();
    let mut proxy: Option<(String, u16)> = None;
    let mut redirects = 0;
    loop {
        let resp = request_via(method, &url, headers, body, proxy.take())?;
        let status = resp.status;
        if !(300..=307).contains(&status) || status == 304 || status == 306 {
            return Ok(resp);
        }
        let loc = match resp.header("Location") {
            Some(l) => l.to_string(),
            None => return Ok(resp),
        };
        let target = match java_protocol(&loc) {
            Ok(p) if !p.eq_ignore_ascii_case("http") => return Ok(resp),
            Ok(_) => loc,
            // `newURL(url, loc)`: a relative location, unless it names an unknown protocol
            Err(e) if e.starts_with("unknown protocol") => return Err(malformed(e)),
            Err(_) => resolve(&url, &loc)?,
        };
        if status == 305 {
            // the same URL again, through the proxy at the location's host and port
            let p = Url::parse(&target)?;
            proxy = Some((p.host, p.port));
        } else {
            url = target;
            if method == "POST" && status != 307 {
                method = "GET";
                headers = &[];
                body = None;
            }
        }
        redirects += 1;
        if redirects >= MAX_REDIRECTS {
            return Err(java_error(io::ErrorKind::Other, PROTOCOL, format!("Server redirected too many times ({})", redirects)));
        }
    }
}

fn resolve(base: &str, location: &str) -> io::Result<String> {
    if java_protocol(location).is_ok() {
        return Ok(location.to_string());
    }
    let u = Url::parse(base)?;
    let origin = if u.port == 80 { format!("http://{}", u.host) } else { format!("http://{}:{}", u.host, u.port) };
    if location.starts_with('/') {
        Ok(format!("{}{}", origin, location))
    } else {
        let dir = match u.path.split('?').next().unwrap_or("/").rfind('/') {
            Some(i) => &u.path[..=i],
            None => "/",
        };
        Ok(format!("{}{}{}", origin, dir, location))
    }
}

/// Perform one request and read the whole response.
pub fn request(method: &str, url: &str, headers: &[(&str, &str)], body: Option<&[u8]>) -> io::Result<Response> {
    request_via(method, url, headers, body, None)
}

/// [`request`], connecting to `proxy` (host, port) instead of the URL's host if given.
fn request_via(method: &str, url: &str, headers: &[(&str, &str)], body: Option<&[u8]>, proxy: Option<(String, u16)>) -> io::Result<Response> {
    let u = Url::parse(url)?;
    let stream = match &proxy {
        Some((host, port)) => TcpStream::connect((host.as_str(), *port))?,
        None => TcpStream::connect((u.host.as_str(), u.port))?,
    };
    send(&stream, method, &u, headers, body)?;
    let resp = read_response(BufReader::new(&stream), method)?;
    Ok(Response { url: url.to_string(), status: resp.0, headers: resp.1, body: resp.2 })
}

fn send(mut out: impl Write, method: &str, u: &Url, headers: &[(&str, &str)], body: Option<&[u8]>) -> io::Result<()> {
    let host = if u.port == 80 { u.host.clone() } else { format!("{}:{}", u.host, u.port) };
    let mut head = format!("{} {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: sedona\r\nAccept: */*\r\nConnection: close\r\n", method, u.path, host);
    for (k, v) in headers {
        head.push_str(&format!("{}: {}\r\n", k, v));
    }
    if let Some(b) = body {
        head.push_str(&format!("Content-Length: {}\r\n", b.len()));
    }
    head.push_str("\r\n");
    out.write_all(head.as_bytes())?;
    if let Some(b) = body {
        out.write_all(b)?;
    }
    out.flush()
}

fn bad_response(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("Invalid HTTP response: {}", what))
}

/// Longest status, header or chunk-size line accepted; the length is network-controlled.
const MAX_LINE: u64 = 64 * 1024;

fn read_line(input: &mut impl BufRead) -> io::Result<String> {
    let mut line = Vec::new();
    input.by_ref().take(MAX_LINE).read_until(b'\n', &mut line)?;
    if line.len() as u64 == MAX_LINE && line.last() != Some(&b'\n') {
        return Err(bad_response("line too long"));
    }
    while matches!(line.last(), Some(b'\n') | Some(b'\r')) {
        line.pop();
    }
    Ok(String::from_utf8_lossy(&line).into_owned())
}

/// Append exactly `len` bytes of `input` to `body`.  The length comes from the network, so
/// the buffer grows with the bytes actually received (like the streamed original) instead of
/// being allocated up front.
fn read_streamed(input: &mut impl BufRead, body: &mut Vec<u8>, len: u64) -> io::Result<()> {
    let got = input.by_ref().take(len).read_to_end(body)? as u64;
    if got < len {
        return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "failed to fill whole buffer"));
    }
    Ok(())
}

type RawResponse = (i32, Vec<(String, String)>, Vec<u8>);

/// Read a status line, headers and body.
pub(crate) fn read_response(mut input: impl BufRead, method: &str) -> io::Result<RawResponse> {
    let status_line = read_line(&mut input)?;
    let mut parts = status_line.split_whitespace();
    let version = parts.next().unwrap_or("");
    if !version.starts_with("HTTP/") {
        return Err(bad_response(&status_line));
    }
    let status: i32 = parts.next().and_then(|s| s.parse().ok()).ok_or_else(|| bad_response(&status_line))?;

    let mut headers = Vec::new();
    loop {
        let line = read_line(&mut input)?;
        if line.is_empty() {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            headers.push((k.trim().to_string(), v.trim().to_string()));
        }
    }
    let header = |name: &str| headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str());

    let mut body = Vec::new();
    if method == "HEAD" || status == 204 || status == 304 || (100..200).contains(&status) {
        // no body
    } else if header("Transfer-Encoding").map(|v| v.to_ascii_lowercase().contains("chunked")).unwrap_or(false) {
        loop {
            let line = read_line(&mut input)?;
            let size_text = line.split(';').next().unwrap_or("").trim();
            let size = usize::from_str_radix(size_text, 16).map_err(|_| bad_response("chunk size"))?;
            if size == 0 {
                break;
            }
            read_streamed(&mut input, &mut body, size as u64)?;
            read_line(&mut input)?; // the CRLF after the chunk
        }
    } else if let Some(len) = header("Content-Length").and_then(|v| v.parse::<u64>().ok()) {
        read_streamed(&mut input, &mut body, len)?;
    } else {
        input.read_to_end(&mut body)?;
    }
    Ok((status, headers, body))
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::net::TcpListener;

    #[test]
    fn urls() {
        assert_eq!(Url::parse("http://sedonadev.org").unwrap(), Url { host: "sedonadev.org".into(), port: 80, path: "/".into() });
        assert_eq!(
            Url::parse("http://localhost:8080/download/kit/sys.xml?x=1").unwrap(),
            Url { host: "localhost".into(), port: 8080, path: "/download/kit/sys.xml?x=1".into() }
        );
        assert_eq!(Url::parse("http://h?type=x").unwrap().path, "/?type=x");
        assert!(Url::parse("https://sedonadev.org").is_err());
        assert!(Url::parse("sedonadev.org").is_err());
        assert!(Url::parse("http://").is_err());
        assert_eq!(resolve("http://h:81/a/b?q", "/c").unwrap(), "http://h:81/c");
        // ports as java.net.URL reads them (texts from JDK 21.0.10)
        let err = |u: &str| {
            let e = Url::parse(u).unwrap_err();
            (java_class(&e), e.to_string())
        };
        let m = |t: &str| (Some(MALFORMED_URL), t.to_string());
        assert_eq!(err("http://h:abc/x"), m("Error at index 0 in: \"abc\""));
        assert_eq!(err("http://h:1:2/"), m("Error at index 1 in: \"1:2\""));
        assert_eq!(err("http://h:99999999999/"), m("Error at index 9 in: \"99999999999\""));
        assert_eq!(err("http://h:-5/"), m("Invalid port number :-5"));
        assert_eq!(err("http://[::1]:x/"), m("Error at index 0 in: \"x\""));
        assert_eq!(err("http://u@h:abc/"), m("Error at index 0 in: \"abc\""));
        assert_eq!(err("http://h: 5/"), m("Error at index 0 in: \" 5\""));
        assert_eq!(err("http://h:+/"), m("Error at index 1 in: \"+\""));
        assert_eq!(err("http://h:99999/"), (Some(ILLEGAL_ARGUMENT), "port out of range:99999".to_string()));
        assert_eq!(err("nope"), m("no protocol: nope"));
        assert_eq!(err("http://[::1]x/"), m("Invalid authority field: [::1]x"));
        assert_eq!(err("http://[]/"), m("Invalid authority field: []"));
        assert_eq!(Url::parse("http://h:+5/").unwrap().port, 5);
        assert_eq!(Url::parse("http://h:-1/").unwrap().port, 80);
        assert_eq!(Url::parse("http://h:/").unwrap().port, 80);
        assert_eq!(Url::parse("http://[::1]:81/").unwrap(), Url { host: "[::1]".into(), port: 81, path: "/".into() });
        assert_eq!(java_class(&Url::parse("https://h/").unwrap_err()), None);
        assert_eq!(resolve("http://h/a/b", "c").unwrap(), "http://h/a/c");
        assert_eq!(resolve("http://h/a/b", "http://other/x").unwrap(), "http://other/x");
    }

    #[test]
    fn responses() {
        let (s, h, b) = read_response(&b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nX-Y: z\r\n\r\nhelloEXTRA"[..], "GET").unwrap();
        assert_eq!((s, b.as_slice()), (200, &b"hello"[..]));
        assert_eq!(h, vec![("Content-Length".to_string(), "5".to_string()), ("X-Y".to_string(), "z".to_string())]);
        let (s, _, b) = read_response(&b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n2;x=y\r\nde\r\n0\r\n\r\n"[..], "GET").unwrap();
        assert_eq!((s, b.as_slice()), (200, &b"abcde"[..]));
        let (s, _, b) = read_response(&b"HTTP/1.0 404 Not Found\n\nrest of stream"[..], "GET").unwrap();
        assert_eq!((s, b.as_slice()), (404, &b"rest of stream"[..]));
        assert!(read_response(&b"garbage\r\n\r\n"[..], "GET").is_err());
        assert!(read_response(&b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nshort"[..], "GET").is_err());
        // sizes from the network are not allocated up front
        assert!(read_response(&b"HTTP/1.1 200 OK\r\nContent-Length: 99999999999999\r\n\r\nshort"[..], "GET").is_err());
        assert!(read_response(&b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nffffffffffffffff\r\nabc"[..], "GET").is_err());
        assert!(read_response(&b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n1ffffffffffffffff\r\nabc"[..], "GET").is_err());
        let long = format!("HTTP/1.1 200 OK\r\nX: {}\r\n\r\n", "y".repeat(100_000));
        assert!(read_response(long.as_bytes(), "GET").is_err());
    }

    /// Serve canned responses on a local socket, returning what each request looked like.
    fn serve(responses: Vec<&'static str>) -> (u16, std::thread::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = std::thread::spawn(move || {
            let mut seen = Vec::new();
            for resp in responses {
                let (stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(&stream);
                let mut request = String::new();
                let mut content_length = 0;
                loop {
                    let line = read_line(&mut reader).unwrap();
                    if line.is_empty() {
                        break;
                    }
                    if let Some(v) = line.strip_prefix("Content-Length: ") {
                        content_length = v.parse().unwrap();
                    }
                    request.push_str(&line);
                    request.push('\n');
                }
                let mut body = vec![0u8; content_length];
                reader.read_exact(&mut body).unwrap();
                request.push_str(&String::from_utf8_lossy(&body));
                seen.push(request);
                (&stream).write_all(resp.as_bytes()).unwrap();
            }
            seen
        });
        (port, handle)
    }

    #[test]
    fn get_and_post_against_local_server() {
        let (port, handle) = serve(vec![
            "HTTP/1.1 302 Found\r\nLocation: /real\r\nContent-Length: 0\r\n\r\n",
            "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nhi",
            "HTTP/1.1 200 OK\r\nContent-Length: 7\r\n\r\nGot it!",
        ]);
        let base = format!("http://127.0.0.1:{}", port);
        let resp = get(&format!("{}/start", base)).unwrap();
        assert_eq!((resp.status, resp.body.as_slice()), (200, &b"hi"[..]));
        assert_eq!(resp.url, format!("{}/real", base));
        assert_eq!(resp.header("content-length"), Some("2"));
        let resp = post(&format!("{}/up?type=x", base), "text/xml", b"<a/>").unwrap();
        assert_eq!(resp.body, b"Got it!");
        let seen = handle.join().unwrap();
        assert!(seen[0].starts_with("GET /start HTTP/1.1\n"));
        assert!(seen[0].contains(&format!("Host: 127.0.0.1:{}\n", port)));
        assert!(seen[1].starts_with("GET /real HTTP/1.1\n"));
        assert!(seen[2].starts_with("POST /up?type=x HTTP/1.1\n"));
        assert!(seen[2].contains("Content-Type: text/xml\n"));
        assert!(seen[2].ends_with("Content-Length: 4\n<a/>"));
    }

    #[test]
    fn java_protocols() {
        assert_eq!(java_protocol("http://h/x"), Ok("http".to_string()));
        assert_eq!(java_protocol(" URL:Http://h/x"), Ok("http".to_string()));
        assert_eq!(java_protocol("FILE:///tmp"), Ok("file".to_string()));
        assert_eq!(java_protocol("foo://x/y"), Err("unknown protocol: foo".to_string()));
        assert_eq!(java_protocol("nope/download"), Err("no protocol: nope/download".to_string()));
        assert_eq!(java_protocol("1http://x"), Err("no protocol: 1http://x".to_string()));
        assert_eq!(java_protocol("/a:b"), Err("no protocol: /a:b".to_string()));
    }

    fn leak(s: String) -> &'static str {
        Box::leak(s.into_boxed_str())
    }

    /// HttpURLConnection's redirect rules, as JDK 21.0.10 behaves against a local server.
    #[test]
    fn redirects_like_http_url_connection() {
        let ok = "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok";
        let to = |code: u32, loc: &str| leak(format!("HTTP/1.1 {} X\r\nLocation: {}\r\nContent-Length: 0\r\n\r\n", code, loc));
        // 300-303 and 307 are followed; 304, 306 and 308 are not; nor is another protocol
        let (port, handle) = serve(vec![
            to(300, "/a"), ok, to(303, "/b"), ok, to(307, "/c"), ok,
            to(304, "/x"), to(306, "/x"), to(308, "/x"), to(301, "https://h/x"),
        ]);
        let base = format!("http://127.0.0.1:{}", port);
        for path in ["/a", "/b", "/c"] {
            let r = get(&format!("{}/start", base)).unwrap();
            assert_eq!((r.status, r.url.clone()), (200, format!("{}{}", base, path)));
        }
        for code in [304, 306, 308, 301] {
            assert_eq!(get(&format!("{}/start", base)).unwrap().status, code);
        }
        handle.join().unwrap();

        // a POST becomes a GET without body and headers, except on 307
        let (port, handle) = serve(vec![to(302, "/g"), ok, to(307, "/p"), ok]);
        let base = format!("http://127.0.0.1:{}", port);
        assert_eq!(post(&format!("{}/up", base), "text/xml", b"<a/>").unwrap().status, 200);
        assert_eq!(post(&format!("{}/up", base), "text/xml", b"<a/>").unwrap().status, 200);
        let seen = handle.join().unwrap();
        assert!(seen[1].starts_with("GET /g HTTP/1.1\n") && !seen[1].contains("Content-Type") && !seen[1].contains("<a/>"));
        assert!(seen[3].starts_with("POST /p HTTP/1.1\n") && seen[3].contains("Content-Type: text/xml\n") && seen[3].ends_with("<a/>"));

        // 19 redirects are fine, the 20th fails
        let mut chain: Vec<&'static str> = (0..19).map(|i| to(302, leak(format!("/r{}", i)))).collect();
        chain.push(ok);
        chain.extend((0..20).map(|i| to(302, leak(format!("/s{}", i)))));
        let (port, handle) = serve(chain);
        let base = format!("http://127.0.0.1:{}", port);
        assert_eq!(get(&format!("{}/start", base)).unwrap().url, format!("{}/r18", base));
        let e = get(&format!("{}/start", base)).unwrap_err();
        assert_eq!((java_class(&e), e.to_string()), (Some(PROTOCOL), "Server redirected too many times (20)".to_string()));
        handle.join().unwrap();

        // an unknown protocol is a MalformedURLException
        let (port, handle) = serve(vec![to(302, "foo://x/y")]);
        let e = get(&format!("http://127.0.0.1:{}/start", port)).unwrap_err();
        assert_eq!((java_class(&e), e.to_string()), (Some(MALFORMED_URL), "unknown protocol: foo".to_string()));
        handle.join().unwrap();

        // 305: the same request again, through the proxy at the location
        let (proxy_port, proxy) = serve(vec![ok]);
        let (port, handle) = serve(vec![to(305, leak(format!("http://127.0.0.1:{}/elsewhere", proxy_port)))]);
        let r = get(&format!("http://127.0.0.1:{}/orig", port)).unwrap();
        assert_eq!((r.status, r.url), (200, format!("http://127.0.0.1:{}/orig", port)));
        handle.join().unwrap();
        assert!(proxy.join().unwrap()[0].starts_with("GET /orig HTTP/1.1\n"));
    }
}
