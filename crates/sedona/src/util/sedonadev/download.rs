//! Port of `sedona.util.sedonadev.Download`: utility for downloading files from a website
//! implementing the sedonadev.org RESTful API.
//!
//! All operations in this module check the Sedona environment to see if a property called
//! `sedonadev.org` is defined.  If so, it assumes the values for that property are a comma
//! separated list of failover websites to try when attempting to download the file.  For
//! example:
//!
//! ```text
//! sedonadev.org=http://sedonadev.org, http://localhost
//! ```
//!
//! Note: No trailing '/' on the url!  If the property is not defined,
//! `http://sedonadev.org` is the default.
//!
//! You must set sedona property `sedonadev.autodownload` to true to enable auto-fetching
//! from sedonadev.org.  If not enabled (the default), then all fetching operations will
//! immediately return `None`.
//!
//! Differences from the original: `fetchManifest(KitPart)` returned a `KitManifest`; those
//! types live in the core and manifest packages, so [`fetch_manifest_xml`] takes the kit
//! part's key and returns the parsed XML for `KitManifest.fromXml`.  `fetchPar` returned a
//! `ZipInputStream`; [`fetch_par`] returns the bytes of the zip.

use super::http::{self, Response};
use crate::env::Env;
use crate::util::log::Log;
use crate::util::{text_util, Exception, Result};
use crate::xml::{XElem, XParser};

/// Get the kit manifest XML for the kit part with the given key (`<kit>-<checksum>`).
///
/// Returns the root element of the manifest, or `None` if one could not be found.
pub fn fetch_manifest_xml(part_key: &str) -> Result<Option<XElem>> {
    fetch_manifest_xml_in(Env::global(), part_key)
}

/// [`fetch_manifest_xml`] against an explicit environment.
pub fn fetch_manifest_xml_in(env: &Env, part_key: &str) -> Result<Option<XElem>> {
    let path = format!("/download/kit/{}.xml", part_key);
    let conn = match open(env, &path)? {
        Some(c) => c,
        None => return Ok(None),
    };
    log().info(&format!("Downloading {}", conn.url));
    let xml = XParser::from_bytes(&format!("{}.xml", part_key), conn.body).parse()?;
    Ok(Some(xml))
}

/// Get the PAR file with the given platform id.
///
/// Returns the PAR file (a zip), or `None` if one could not be found.
pub fn fetch_par(platform_id: &str) -> Result<Option<Vec<u8>>> {
    fetch_par_in(Env::global(), platform_id)
}

/// [`fetch_par`] against an explicit environment.
pub fn fetch_par_in(env: &Env, platform_id: &str) -> Result<Option<Vec<u8>>> {
    let path = format!("/download/platform/{}.par", platform_id);
    let conn = match open(env, &path)? {
        Some(c) => c,
        None => return Ok(None),
    };
    log().info(&format!("Downloading {}", conn.url));
    Ok(Some(conn.body))
}

/// Read a URL on the website as an in-memory string (UTF-8).  Return `None` if the URL
/// does not exist on the website.
pub fn fetch_string(path: &str) -> Result<Option<String>> {
    fetch_string_in(Env::global(), path)
}

/// [`fetch_string`] against an explicit environment.
pub fn fetch_string_in(env: &Env, path: &str) -> Result<Option<String>> {
    Ok(open(env, path)?.map(|conn| String::from_utf8_lossy(&conn.body).into_owned()))
}

/// The failover list of websites: property `sedonadev.org`, default
/// `http://sedonadev.org`.
pub fn sites(env: &Env) -> Vec<String> {
    let list = env.get_property_or("sedonadev.org", "http://sedonadev.org");
    text_util::split_and_trim(list, ',')
}

/// Returns the response of the first sedonadev.org website that answered `200 OK`, or
/// `None` if none did (or auto download is not enabled).
///
/// As in the original, `(HttpURLConnection)new URL(site + path).openConnection()`:
///
/// * a URL without a protocol or with an unknown one prints the `MalformedURLException`
///   and goes on with the next site;
/// * a protocol whose connection is not an `HttpURLConnection` (`ftp`, `file`, `jar`,
///   `mailto`, `jrt`) throws the `ClassCastException` of the cast, which nothing catches;
/// * a site that cannot be reached, or that answers something else than 200, is skipped.
///
/// Difference from the original: `https` sites work in the original (an
/// `HttpsURLConnection` is an `HttpURLConnection`); the port has no TLS client and skips
/// them like a site that cannot be reached.
fn open(env: &Env, path: &str) -> Result<Option<Response>> {
    if !env.get_property_bool("sedonadev.autodownload", false) {
        return Ok(None);
    }

    for site in sites(env) {
        let url = format!("{}{}", site, path);
        match http::java_protocol(&url) {
            Err(malformed) => {
                // the original prints the stack trace
                eprintln!("{}", Exception::new("java.net.MalformedURLException", malformed).to_java_string());
                continue;
            }
            Ok(p) if p == "http" => {}
            Ok(p) if p == "https" => continue,
            Ok(p) if p == "jar" && !url.contains("!/") => {
                eprintln!("{}", Exception::new("java.net.MalformedURLException", "no !/ in spec").to_java_string());
                continue;
            }
            Ok(p) => return Err(class_cast(&p)),
        }
        match http::get(&url) {
            Ok(conn) => {
                if conn.status == 200 {
                    return Ok(Some(conn));
                }
            }
            Err(e) => match http::java_class(&e) {
                // a bad port, or a redirect to an unknown protocol
                Some(http::MALFORMED_URL) => eprintln!("{}", http::exception(e).to_java_string()),
                // unchecked (a port above 65535): not caught
                Some(http::ILLEGAL_ARGUMENT) => return Err(http::exception(e)),
                // any other IOException: a site that cannot be used, try the next one
                _ => {}
            },
        }
    }
    Ok(None)
}

/// The `ClassCastException` of `(HttpURLConnection)url.openConnection()` for a URL of
/// protocol `protocol`, as JDK 21 words it.
pub(crate) fn class_cast(protocol: &str) -> Exception {
    let class = match protocol {
        "ftp" => "sun.net.www.protocol.ftp.FtpURLConnection",
        "file" => "sun.net.www.protocol.file.FileURLConnection",
        "jar" => "sun.net.www.protocol.jar.JarURLConnection",
        "mailto" => "sun.net.www.protocol.mailto.MailToURLConnection",
        _ => "sun.net.www.protocol.jrt.JavaRuntimeURLConnection",
    };
    Exception::new(
        "java.lang.ClassCastException",
        format!(
            "class {} cannot be cast to class java.net.HttpURLConnection ({} and java.net.HttpURLConnection are in module java.base of loader 'bootstrap')",
            class, class
        ),
    )
}

fn log() -> &'static Log {
    static LOG: std::sync::OnceLock<Log> = std::sync::OnceLock::new();
    LOG.get_or_init(|| Log::new("sedonadev.org"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    fn env_with(props: &str) -> (Env, std::path::PathBuf) {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("sedona-download-test-{}-{}", std::process::id(), n));
        std::fs::create_dir_all(dir.join("lib")).unwrap();
        std::fs::write(dir.join("lib/sedona.properties"), props).unwrap();
        (Env::load(&dir), dir)
    }

    #[test]
    fn disabled_by_default() {
        let (env, dir) = env_with("buildVersion=1.2.29\n");
        assert_eq!(sites(&env), vec!["http://sedonadev.org"]);
        assert_eq!(fetch_string_in(&env, "/x").unwrap(), None);
        assert_eq!(fetch_par_in(&env, "p").unwrap(), None);
        assert_eq!(fetch_manifest_xml_in(&env, "sys-12345").unwrap(), None);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn failover_and_fetch() {
        // answers every request: 404 for unknown paths
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let stream = match stream {
                    Ok(s) => s,
                    Err(_) => break,
                };
                let mut reader = BufReader::new(&stream);
                let mut first = String::new();
                reader.read_line(&mut first).unwrap();
                let mut line = String::new();
                while reader.read_line(&mut line).unwrap() > 2 {
                    line.clear();
                }
                let path = first.split_whitespace().nth(1).unwrap_or("").to_string();
                let body: &[u8] = match path.as_str() {
                    "/download/kit/sys-abc.xml" => b"<kitManifest name='sys'/>",
                    "/download/platform/acme-x.par" => b"PK\x03\x04par",
                    "/hello" => "h\u{e9}llo".as_bytes(),
                    _ => b"",
                };
                let status = if body.is_empty() { "404 Not Found" } else { "200 OK" };
                let head = format!("HTTP/1.1 {}\r\nContent-Length: {}\r\n\r\n", status, body.len());
                (&stream).write_all(head.as_bytes()).unwrap();
                (&stream).write_all(body).unwrap();
            }
        });

        // the first site has no protocol, the second one an unknown one, the third is
        // https (no TLS here), the fourth refuses connections, the fifth is the server
        let (env, dir) = env_with(&format!(
            "sedonadev.autodownload=true\nsedonadev.org=nope, foo://x, https://127.0.0.1:1, http://127.0.0.1:1 , http://127.0.0.1:{}\n",
            port
        ));
        assert_eq!(sites(&env).len(), 5);
        assert_eq!(fetch_string_in(&env, "/hello").unwrap().as_deref(), Some("h\u{e9}llo"));
        assert_eq!(fetch_string_in(&env, "/missing").unwrap(), None);
        assert_eq!(fetch_par_in(&env, "acme-x").unwrap().as_deref(), Some(&b"PK\x03\x04par"[..]));
        assert_eq!(fetch_par_in(&env, "other").unwrap(), None);
        let xml = fetch_manifest_xml_in(&env, "sys-abc").unwrap().unwrap();
        assert_eq!((xml.name(), xml.get("name").unwrap()), ("kitManifest", "sys"));
        assert_eq!(xml.location().to_string(), "sys-abc.xml:1");
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// `(HttpURLConnection)` of an ftp/file/jar/mailto/jrt connection: a ClassCastException
    /// nothing catches, so the fetch fails.
    #[test]
    fn non_http_protocol_is_class_cast() {
        let (env, dir) = env_with("sedonadev.autodownload=true\nsedonadev.org=ftp://nope, http://127.0.0.1:1\n");
        let e = fetch_string_in(&env, "/x").unwrap_err();
        assert_eq!(
            e.to_java_string(),
            "java.lang.ClassCastException: class sun.net.www.protocol.ftp.FtpURLConnection cannot be cast to class \
             java.net.HttpURLConnection (sun.net.www.protocol.ftp.FtpURLConnection and java.net.HttpURLConnection are in \
             module java.base of loader 'bootstrap')"
        );
        assert_eq!(fetch_par_in(&env, "p").unwrap_err().class, "java.lang.ClassCastException");
        assert_eq!(fetch_manifest_xml_in(&env, "sys-1").unwrap_err().class, "java.lang.ClassCastException");
        std::fs::remove_dir_all(dir).unwrap();
        let (env, dir) = env_with("sedonadev.autodownload=true\nsedonadev.org=FILE:/tmp\n");
        assert!(fetch_string_in(&env, "/x").unwrap_err().message().contains("FileURLConnection"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Ports as `new URL` and the connection check them: a malformed one is printed and
    /// the next site tried; one above 65535 is an IllegalArgumentException nothing catches.
    #[test]
    fn bad_ports() {
        let (env, dir) = env_with("sedonadev.autodownload=true\nsedonadev.org=http://h:abc, http://127.0.0.1:1\n");
        assert_eq!(fetch_string_in(&env, "/x").unwrap(), None);
        std::fs::remove_dir_all(dir).unwrap();
        let (env, dir) = env_with("sedonadev.autodownload=true\nsedonadev.org=http://127.0.0.1:99999, http://127.0.0.1:1\n");
        assert_eq!(fetch_string_in(&env, "/x").unwrap_err().to_java_string(), "java.lang.IllegalArgumentException: port out of range:99999");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
