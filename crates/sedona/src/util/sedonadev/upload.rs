//! Port of `sedona.util.sedonadev.Upload`: utility to upload files to sedonadev.org.

use super::http;
use crate::util::sha1::sha1;
use crate::util::{Exception, Result};
use crate::xml::XParser;
use std::path::{Path, PathBuf};

/// The class of the errors the original reports with `err()`: message, blank line,
/// `System.exit(-1)`.
const EXIT: &str = "sedona.util.sedonadev.Upload.exit";

fn err(msg: String) -> Exception {
    Exception::new(EXIT, msg)
}

/// One upload of a build zip, platform archive, kit manifest or platform manifest.
#[derive(Debug, Clone)]
pub struct Upload {
    pub base_uri: String,
    pub vendor: Option<String>,
    pub password: Option<String>,
    pub file: PathBuf,
    ext: Option<&'static str>,
    file_type: Option<String>,
}

/// `Upload.main`: parse the command line and upload.  Prints to standard output like the
/// original and returns the process exit code (0, or -1 where the original calls
/// `System.exit(-1)`).
pub fn main(args: &[String]) -> i32 {
    match run(args) {
        Ok(()) => 0,
        Err(e) => {
            if e.class == EXIT {
                println!("{}", e.message());
                println!();
            } else {
                // the original prints a stack trace
                eprintln!("{}", e.to_java_string());
            }
            -1
        }
    }
}

fn run(args: &[String]) -> Result<()> {
    let mut base_uri = "http://sedonadev.org/download/upload".to_string();
    let mut vendor: Option<String> = None;
    let mut password: Option<String> = None;
    let mut options = 0;

    if args.is_empty() {
        print!("{}", help_text());
        return Err(Exception::new(EXIT, ""));
    }

    // `args[i].charAt(0) == '-'`: charAt(0) of an empty argument throws
    let starts_with_dash = |s: &String| -> Result<bool> {
        match s.chars().next() {
            Some(c) => Ok(c == '-'),
            None => Err(Exception::new("java.lang.StringIndexOutOfBoundsException", "Index 0 out of bounds for length 0")),
        }
    };
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        if starts_with_dash(arg)? {
            if arg == "-?" || arg == "-help" {
                print!("{}", help_text());
                return Err(Exception::new(EXIT, ""));
            } else if arg == "-u" {
                if i + 1 >= args.len() || starts_with_dash(&args[i + 1])? {
                    return Err(err("ERROR: Missing uri argument".to_string()));
                }
                i += 1;
                base_uri = args[i].clone();
                options += 2;
            } else if arg == "-v" {
                if i + 1 >= args.len() || starts_with_dash(&args[i + 1])? {
                    return Err(err("ERROR: Missing vendor name argument".to_string()));
                }
                i += 1;
                vendor = Some(args[i].clone());
                options += 2;
            } else if arg == "-p" {
                if i + 1 >= args.len() || starts_with_dash(&args[i + 1])? {
                    return Err(err("ERROR: Missing password argument".to_string()));
                }
                i += 1;
                password = Some(args[i].clone());
                options += 2;
            } else {
                println!("WARNING: Unknown option {}", arg);
                options += 1;
            }
        }
        i += 1;
    }

    if options >= args.len() {
        // (sic) the misspelling is the original's
        return Err(err("ERRROR: Missing file argument".to_string()));
    }
    let file = PathBuf::from(&args[options]);
    if !file.exists() {
        return Err(err(format!("ERROR: File not found: {}", file.display())));
    }
    Upload::new(&base_uri, vendor.as_deref(), password.as_deref(), &file).upload()
}

impl Upload {
    pub fn new(base_uri: &str, vendor: Option<&str>, password: Option<&str>, file: &Path) -> Upload {
        Upload {
            base_uri: base_uri.to_string(),
            vendor: vendor.map(|s| s.to_string()),
            password: password.map(|s| s.to_string()),
            file: file.to_path_buf(),
            ext: None,
            file_type: None,
        }
    }

    pub fn upload(&mut self) -> Result<()> {
        self.parse_file()?;
        self.transfer()
    }

    fn canonical_path(&self) -> String {
        self.file.canonicalize().unwrap_or_else(|_| self.file.clone()).display().to_string()
    }

    /// Work out what kind of file this is: `build` (.zip), `platform` (.par), or the root
    /// element name of a `kitManifest` / `sedonaPlatform` XML file.
    fn parse_file(&mut self) -> Result<()> {
        let name = self.file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if name.ends_with(".zip") {
            self.ext = Some(".zip");
            self.file_type = Some("build".to_string());
        } else if name.ends_with(".par") {
            self.ext = Some(".zip"); // for Content-Type (platform archive is a zip file)
            self.file_type = Some("platform".to_string());
        } else if name.ends_with(".xml") {
            self.ext = Some(".xml");
            let xml = XParser::from_file(&self.file)?.parse()?;
            let root = xml.name();
            if root == "kitManifest" || root == "sedonaPlatform" {
                self.file_type = Some(root.to_string());
            }
        }

        if self.file_type.is_none() {
            return Err(err(format!("ERROR: Unknown file type: {}", self.canonical_path())));
        }
        Ok(())
    }

    /// The URL the file is posted to.  `makeDigest(vendor, password)` throws a
    /// `NullPointerException` for a null vendor (`vendor.toLowerCase()`); a null file type
    /// or password is concatenated as `null`.
    fn target_url(&self) -> Result<String> {
        let vendor = self.vendor.as_deref().ok_or_else(|| Exception::bare("java.lang.NullPointerException"))?;
        let digest = make_digest(vendor, self.password.as_deref().unwrap_or("null"));
        Ok(format!("{}?type={};vendor={};digest={}", self.base_uri, self.file_type.as_deref().unwrap_or("null"), vendor, digest))
    }

    /// The `Content-Type` request header.
    fn content_type(&self) -> Result<&'static str> {
        match self.ext {
            Some(".zip") => Ok("application/zip"),
            Some(".xml") => Ok("text/xml"),
            other => Err(Exception::illegal_state(format!("Ext = {}", other.unwrap_or("null")))),
        }
    }

    /// The exception `new URL(url)` and `(HttpURLConnection)url.openConnection()` throw, if
    /// any.
    fn check_url(url: &str) -> Result<()> {
        match http::java_protocol(url) {
            Err(m) => Err(Exception::new(http::MALFORMED_URL, m)),
            Ok(p) if p == "jar" && !url.contains("!/") => Err(Exception::new(http::MALFORMED_URL, "no !/ in spec")),
            Ok(p) if p == "http" => match http::Url::parse(url) {
                // a bad port; other problems come up when the connection is made
                Err(e) if http::java_class(&e) == Some(http::MALFORMED_URL) => Err(http::exception(e)),
                _ => Ok(()),
            },
            // Difference from the original: an HttpsURLConnection posts over TLS; this port
            // has no TLS client and fails with an IOException when it connects (http::post).
            Ok(p) if p == "https" => Ok(()),
            Ok(p) => Err(super::download::class_cast(&p)),
        }
    }

    fn transfer(&self) -> Result<()> {
        println!("Upload {} [{}]", self.file_type.as_deref().unwrap_or("null"), self.canonical_path());

        let url = self.target_url()?;
        Self::check_url(&url)?;
        let content_type = self.content_type()?;
        // new FileInputStream(file), before the connection is made
        let mut body = Vec::new();
        std::io::Read::read_to_end(&mut crate::util::open_input(&self.file)?, &mut body)?;
        let conn = http::post(&url, content_type, &body).map_err(http::exception)?;
        // new byte[conn.getContentLength()] comes before getInputStream(): without a usable
        // Content-Length (getContentLength() is -1) the original fails here, whatever the
        // status
        let content_length = conn.header("Content-Length").and_then(|v| v.trim().parse::<i64>().ok()).filter(|&n| (0..=i32::MAX as i64).contains(&n));
        if content_length.is_none() {
            return Err(Exception::new("java.lang.NegativeArraySizeException", "-1"));
        }
        if conn.status >= 400 {
            // the URL after redirects, as HttpURLConnection reports it
            return Err(Exception::io(format!("Server returned HTTP response code: {} for URL: {}", conn.status, conn.url)));
        }

        let resp = String::from_utf8_lossy(&conn.body).into_owned();
        if resp != "Got it!" {
            println!("--- resp ---");
            println!("{}", resp);
            println!("------------");
            return Err(Exception::exception("Unexpected response"));
        }
        println!("*** Success! ***");
        println!();
        Ok(())
    }
}

/// The hex SHA-1 digest of `vendor.toLowerCase() + ":" + password` that authenticates an
/// upload.
pub fn make_digest(vendor: &str, password: &str) -> String {
    let plain = format!("{}:{}", crate::util::locale_case::to_lower_case_default(vendor), password);
    let digest = sha1(plain.as_bytes());
    let mut hex = String::with_capacity(40);
    for b in digest {
        hex.push_str(&format!("{:02x}", b));
    }
    hex
}

/// The usage text the original prints.
pub fn help_text() -> String {
    concat!(
        "usage:\n",
        "  upload [options] <file>\n",
        "options:\n",
        "  -u <uri>       The uri to upload to.\n",
        "                 If omitted, http://sedonadev.org/download/upload is used.\n",
        "  -v <vendor>    The vendor name used to authenticate\n",
        "  -p <password>  The password used to authenticate\n",
        "  -? -help       Print this usage synopsis\n",
        "\n"
    )
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    fn temp_file(name: &str, content: &[u8]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sedona-upload-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join(name);
        std::fs::write(&p, content).unwrap();
        p
    }

    #[test]
    fn digest() {
        // sha1("tridium:secret")
        assert_eq!(make_digest("Tridium", "secret"), make_digest("tridium", "secret"));
        assert_eq!(make_digest("a", "b").len(), 40);
        assert_eq!(make_digest("", ""), "05a79f06cf3f67f726dae68d18a2290f6c9a50c9"); // sha1(":")
    }

    #[test]
    fn file_types() {
        let cases: [(&str, &[u8], Option<&str>, &str); 5] = [
            ("build.zip", b"PK", Some("build"), "application/zip"),
            ("x.par", b"PK", Some("platform"), "application/zip"),
            ("m.xml", b"<kitManifest/>", Some("kitManifest"), "text/xml"),
            ("p.xml", b"<sedonaPlatform/>", Some("sedonaPlatform"), "text/xml"),
            ("other.xml", b"<other/>", None, ""),
        ];
        for (name, content, file_type, content_type) in cases {
            let f = temp_file(name, content);
            let mut u = Upload::new("http://h/up", Some("Acme"), Some("pw"), &f);
            match file_type {
                Some(t) => {
                    u.parse_file().unwrap();
                    let (url, ct) = (u.target_url().unwrap(), u.content_type().unwrap());
                    assert_eq!(url, format!("http://h/up?type={};vendor=Acme;digest={}", t, make_digest("Acme", "pw")));
                    assert_eq!(ct, content_type);
                }
                None => {
                    let e = u.parse_file().unwrap_err();
                    assert!(e.message().starts_with("ERROR: Unknown file type: "), "{}", e);
                }
            }
        }
        let f = temp_file("noext", b"x");
        assert!(Upload::new("http://h/up", Some("a"), Some("b"), &f).upload().is_err());
        let f = temp_file("m2.xml", b"<kitManifest/>");
        let mut u = Upload::new("http://h/up", None, None, &f);
        u.parse_file().unwrap();
        assert_eq!(u.target_url().unwrap_err().to_java_string(), "java.lang.NullPointerException");
    }

    #[test]
    fn command_line() {
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(main(&[]), -1);
        assert_eq!(main(&args(&["-help"])), -1);
        assert_eq!(run(&args(&["-u"])).unwrap_err().message(), "ERROR: Missing uri argument");
        assert_eq!(run(&args(&["-v", "-p"])).unwrap_err().message(), "ERROR: Missing vendor name argument");
        assert_eq!(run(&args(&["-p"])).unwrap_err().message(), "ERROR: Missing password argument");
        // charAt(0) of an empty option value
        for opt in ["-u", "-v", "-p"] {
            assert_eq!(
                run(&args(&[opt, "", "kit.xml"])).unwrap_err().to_java_string(),
                "java.lang.StringIndexOutOfBoundsException: Index 0 out of bounds for length 0"
            );
        }
        assert_eq!(run(&args(&["-v", "acme", "-p", "pw"])).unwrap_err().message(), "ERRROR: Missing file argument");
        assert_eq!(
            run(&args(&["-v", "acme", "/no/such/file.zip"])).unwrap_err().message(),
            "ERROR: File not found: /no/such/file.zip"
        );
        assert!(help_text().starts_with("usage:\n  upload [options] <file>\n"));
    }

    #[test]
    fn transfer_against_local_server() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let mut seen = Vec::new();
            for reply in ["Got it!", "Go away", ""] {
                let (stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(&stream);
                let mut head = String::new();
                let mut len = 0;
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if line.trim().is_empty() {
                        break;
                    }
                    if let Some(v) = line.trim().strip_prefix("Content-Length: ") {
                        len = v.parse().unwrap();
                    }
                    head.push_str(&line);
                }
                let mut body = vec![0u8; len];
                reader.read_exact(&mut body).unwrap();
                seen.push((head, body));
                // (an empty reply: a response without Content-Length)
                let resp = if reply.is_empty() {
                    "HTTP/1.1 200 OK\r\n\r\nGot it!".to_string()
                } else {
                    format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{}", reply.len(), reply)
                };
                (&stream).write_all(resp.as_bytes()).unwrap();
            }
            seen
        });

        let f = temp_file("up.xml", b"<kitManifest name='x'/>");
        let uri = format!("http://127.0.0.1:{}/download/upload", port);
        let args: Vec<String> = ["-u", &uri, "-v", "Acme", "-p", "pw", &f.display().to_string()].iter().map(|s| s.to_string()).collect();
        assert_eq!(main(&args), 0);
        let e = Upload::new(&uri, Some("Acme"), Some("pw"), &f).upload().unwrap_err();
        assert_eq!(e.to_java_string(), "java.lang.Exception: Unexpected response");
        let e = Upload::new(&uri, Some("Acme"), Some("pw"), &f).upload().unwrap_err();
        assert_eq!(e.to_java_string(), "java.lang.NegativeArraySizeException: -1");

        let seen = server.join().unwrap();
        let expected = format!("POST /download/upload?type=kitManifest;vendor=Acme;digest={} HTTP/1.1\r\n", make_digest("Acme", "pw"));
        assert!(seen[0].0.starts_with(&expected), "{}", seen[0].0);
        assert!(seen[0].0.contains("Content-Type: text/xml\r\n"));
        assert_eq!(seen[0].1, b"<kitManifest name='x'/>");
    }

    /// The exceptions of new URL(..), openConnection() and the redirects, as JDK 21 throws
    /// them from Upload.transfer.
    #[test]
    fn url_and_redirect_errors() {
        let f = temp_file("err.xml", b"<kitManifest/>");
        let fail = |uri: &str| {
            let mut u = Upload::new(uri, Some("Acme"), Some("pw"), &f);
            u.upload().unwrap_err().to_java_string()
        };
        assert_eq!(fail("nope"), format!("java.net.MalformedURLException: no protocol: nope?type=kitManifest;vendor=Acme;digest={}", make_digest("Acme", "pw")));
        assert_eq!(fail("foo://x/up"), "java.net.MalformedURLException: unknown protocol: foo");
        assert_eq!(fail("jar:file:/x"), "java.net.MalformedURLException: no !/ in spec");
        assert_eq!(fail("http://h:abc/up"), "java.net.MalformedURLException: Error at index 0 in: \"abc\"");
        assert_eq!(fail("http://h:-5/up"), "java.net.MalformedURLException: Invalid port number :-5");
        assert!(fail("file:/tmp/up").starts_with("java.lang.ClassCastException: class sun.net.www.protocol.file.FileURLConnection cannot be cast"));
        assert!(fail("ftp://h/up").starts_with("java.lang.ClassCastException: class sun.net.www.protocol.ftp.FtpURLConnection cannot be cast"));

        // 20 redirects, then a redirect to an unknown protocol
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let locations = (0..20).map(|i| format!("/r{}", i)).chain(["foo://x/y".to_string()]);
            for loc in locations {
                let (stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(&stream);
                let mut len = 0;
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if line.trim().is_empty() {
                        break;
                    }
                    if let Some(v) = line.trim().strip_prefix("Content-Length: ") {
                        len = v.parse().unwrap();
                    }
                }
                let mut body = vec![0u8; len];
                reader.read_exact(&mut body).unwrap();
                let resp = format!("HTTP/1.1 302 Found\r\nLocation: {}\r\nContent-Length: 0\r\n\r\n", loc);
                (&stream).write_all(resp.as_bytes()).unwrap();
            }
        });
        let uri = format!("http://127.0.0.1:{}/up", port);
        assert_eq!(fail(&uri), "java.net.ProtocolException: Server redirected too many times (20)");
        assert_eq!(fail(&uri), "java.net.MalformedURLException: unknown protocol: foo");
        server.join().unwrap();
    }
}
