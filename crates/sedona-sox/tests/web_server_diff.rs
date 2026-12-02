//! Differential test of `web::WebServer` against the original `sedona.web.WebServer`.
//!
//! Both servers run side by side (Java: `tests/java/WebServerDriver.java` compiled against
//! `reference/sedona/lib/sedona.jar`; Rust: `examples/web_server.rs`), each on its own
//! ephemeral TCP port.  The same raw HTTP requests go to both; the responses must be
//! byte-identical (the server sets no Date-like header, so nothing is masked), and so must
//! what the servers print: stdout (the request bodies as hex) and the first line of each
//! stack trace on stderr (the port prints no stack frames).
//!
//! The original is an echo server, not a file server: it answers every request it can parse
//! with `HTTP/1.0 200 -`, `Content-Type: text/plain` and the request line and headers, then
//! closes the connection (no keep-alive: a second pipelined request becomes the body).
//!
//! How each exchange ended is compared too: a clean end of stream, or a reset (the
//! original closes with unread input, which makes the kernel send RST).  One case with a
//! large body is timing-dependent (how much of the body the server sees depends on when it
//! asks `available()`): its body line on stdout is masked (the uncapped `available()` is
//! checked by the unit test `web::socket::tests::available_is_not_capped`).
//!
//! Fails when `java`/`javac` or the reference jar are missing, unless
//! `SEDONA_SOX_SKIP_JAVA=1` is set.  No VM is started, so the VM lock is not taken.

mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

struct Server {
    child: Child,
    port: u16,
    stdout: Arc<Mutex<Vec<String>>>,
    stderr: Arc<Mutex<Vec<String>>>,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn collect(r: impl Read + Send + 'static, sink: Arc<Mutex<Vec<String>>>, ready: Option<mpsc::Sender<()>>) {
    thread::spawn(move || {
        let mut r = BufReader::new(r);
        let mut line = Vec::new();
        loop {
            line.clear();
            match r.read_until(b'\n', &mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    let s = String::from_utf8_lossy(&line).trim_end_matches('\n').to_string();
                    let opened = s.starts_with("WebServer: ");
                    sink.lock().unwrap().push(s);
                    if opened {
                        if let Some(tx) = &ready {
                            let _ = tx.send(());
                        }
                    }
                }
            }
        }
    });
}

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

fn start(mut cmd: Command) -> Server {
    let port = free_port();
    cmd.arg(port.to_string()).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().expect("spawn server");
    let stdout = Arc::new(Mutex::new(Vec::new()));
    let stderr = Arc::new(Mutex::new(Vec::new()));
    let (tx, rx) = mpsc::channel();
    collect(child.stdout.take().unwrap(), stdout.clone(), Some(tx));
    collect(child.stderr.take().unwrap(), stderr.clone(), None);
    let server = Server { child, port, stdout, stderr };
    rx.recv_timeout(Duration::from_secs(30)).expect("server did not start");
    let first = server.stdout.lock().unwrap()[0].clone();
    assert_eq!(first, format!("WebServer: opened on port {}", port));
    server
}

fn tool_ok(name: &str) -> bool {
    Command::new(name).arg("-version").stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false)
}

/// `target/<profile>/examples/web_server`, always (re)built: a no-op when it is fresh,
/// and `cargo test --test web_server_diff` does not build examples itself.
fn rust_server() -> PathBuf {
    let exe = std::env::current_exe().unwrap();
    let profile_dir = exe.parent().unwrap().parent().unwrap().to_path_buf(); // .../deps/..
    let bin = profile_dir.join("examples").join("web_server");
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let mut c = Command::new(cargo);
    c.args(["build", "-p", "sedona-sox", "--example", "web_server"]);
    if profile_dir.file_name().map(|n| n == "release").unwrap_or(false) {
        c.arg("--release");
    }
    assert!(c.status().expect("cargo build").success());
    assert!(bin.exists(), "{} not built", bin.display());
    bin
}

/// How the client ends its side after sending.
#[derive(Clone, Copy, PartialEq)]
enum Close {
    /// keep it open until the server closes
    None,
    /// `shutdown(Write)`: the server sees end of stream
    Half,
    /// close with `SO_LINGER` 0: the server sees a reset
    Reset,
}

struct Case {
    name: &'static str,
    chunks: Vec<(Vec<u8>, u64)>, // bytes, then a pause in ms
    close: Close,
    /// timing-dependent: see the module documentation
    large_body: bool,
    /// the client writes after the server has closed: whether it reads the end of stream
    /// before the RST for that write arrives is a race (for either server)
    racy_end: bool,
    /// extra attempts allowed when only the ends differ (see `with_filler`)
    retries: u32,
}

fn case(name: &'static str, req: &[u8]) -> Case {
    Case { name, chunks: vec![(req.to_vec(), 0)], close: Close::None, large_body: false, racy_end: false, retries: 0 }
}

fn chunked(name: &'static str, chunks: Vec<(Vec<u8>, u64)>, close: Close) -> Case {
    Case { name, chunks, close, large_body: false, racy_end: false, retries: 0 }
}

/// `req` followed by `n` bytes of filler, in one write.  The original usually resets the
/// connection (unread input at close) but now and then the close wins the race against
/// the last segments and ends cleanly, so the case is retried until both servers agree
/// (a server that never resets still fails).
fn with_filler(name: &'static str, req: &[u8], n: usize) -> Case {
    let mut b = req.to_vec();
    b.extend(std::iter::repeat_n(b'x', n));
    Case { retries: 5, ..case(name, &b) }
}

fn cases() -> Vec<Case> {
    let mut v = vec![
        case("get root 1.0", b"GET / HTTP/1.0\r\n\r\n"),
        case(
            "get file 1.1",
            b"GET /index.html HTTP/1.1\r\nHost: localhost\r\nUser-Agent: curl/8.0\r\nAccept: */*\r\nConnection: keep-alive\r\n\r\n",
        ),
        case("get dir", b"GET /docs/ HTTP/1.1\r\nHost: localhost\r\n\r\n"),
        case("get missing", b"GET /no/such/file.txt HTTP/1.1\r\nHost: localhost\r\n\r\n"),
        case("query string", b"GET /path?query=1&b=%20x&c HTTP/1.1\r\nHost: h\r\n\r\n"),
        case("head", b"HEAD / HTTP/1.1\r\nHost: localhost\r\n\r\n"),
        case("post with body", b"POST /form HTTP/1.1\r\nContent-Type: text/plain\r\nContent-Length: 11\r\n\r\nhello world"),
        case("header case and dups", b"GET / HTTP/1.1\r\nhost: a\r\nHOST: b\r\nX-B: 2\r\nx-a: 1\r\nAccept:text/html\r\n\r\n"),
        case("header spacing", b"GET / HTTP/1.1\r\n   Spaced  :   value with  spaces   \r\nEmpty:\r\n: noname\r\n\r\n"),
        case("lowercase version", b"get / http/1.1\r\n\r\n"),
        case("many spaces", b"GET    /a    HTTP/1.1    trailing\r\n\r\n"),
        case("latin1 uri", b"GET /caf\xe9/\xff HTTP/1.1\r\nX-L: \xe9\r\n\r\n"),
        case("bare LF lines", b"GET / HTTP/1.1\nHost: x\n\r\n\r\n"),
        case("pipelined (no keep-alive)", b"GET /1 HTTP/1.1\r\nHost: a\r\n\r\nGET /2 HTTP/1.1\r\nHost: a\r\n\r\n"),
        case("bad request line", b"GET /\r\n\r\n"),
        case("garbage", b"GARBAGE\r\n\r\n"),
        case("short version", b"GET / HTTP\r\n\r\n"),
        case("empty version", b"GET / HTTP/\r\n\r\n"),
        case("tab separated", b"GET\t/\tHTTP/1.1\r\n\r\n"),
        case("empty line", b"\r\n\r\n"),
        case("header without colon", b"GET / HTTP/1.1\r\nNoColonHere\r\n\r\n"),
    ];
    let big_header = format!("GET /big HTTP/1.1\r\nX-Big: {}\r\nHost: h\r\n\r\n", "v".repeat(20000));
    v.push(case("large header", big_header.as_bytes()));
    let mut post = b"PUT /upload HTTP/1.1\r\nContent-Length: 4000\r\n\r\n".to_vec();
    post.extend((0..4000).map(|i| (i % 251) as u8));
    v.push(case("binary body", &post));
    v.push(chunked(
        "split request",
        vec![(b"GET /sp".to_vec(), 150), (b"lit HTTP/1.1\r\nHo".to_vec(), 150), (b"st: x\r\n\r\n".to_vec(), 0)],
        Close::None,
    ));
    v.push(Case {
        racy_end: true,
        ..chunked(
            "body after a pause (not read)",
            vec![(b"POST / HTTP/1.1\r\nContent-Length: 3\r\n\r\n".to_vec(), 300), (b"abc".to_vec(), 0)],
            Close::None,
        )
    });
    v.push(chunked("empty connection", vec![], Close::Half));
    v.push(chunked("eof in headers", vec![(b"GET / HTTP/1.1\r\nHost: x\r\n".to_vec(), 0)], Close::Half));
    v.push(chunked("eof in request line", vec![(b"GET / HT".to_vec(), 0)], Close::Half));
    // more than BufferedInputStream's 8 KiB past a parse error: closed with unread input
    v.push(with_filler("bad request line + 30000 bytes", b"GET /\r\n\r\n", 30000));
    v.push(with_filler("header without colon + 30000 bytes", b"GET / HTTP/1.1\r\nNoColon\r\n\r\n", 30000));
    // the client resets the connection while the server waits for the headers
    v.push(chunked("client reset in headers", vec![(b"GET / HTTP/1.0\r\nHost: x\r\n".to_vec(), 300)], Close::Reset));
    v.push(chunked("client reset in request line", vec![(b"GET / HT".to_vec(), 300)], Close::Reset));
    // a body far larger than any fixed peek buffer
    let mut big = b"\n".to_vec();
    big.extend(std::iter::repeat_n(b'y', 1_000_000));
    v.push(Case {
        name: "large body",
        chunks: vec![(b"POST / HTTP/1.0\r\n\r".to_vec(), 300), (big, 0)],
        close: Close::None,
        large_body: true,
        racy_end: true,
        retries: 0,
    });
    v
}

/// How the server ended an exchange.
#[derive(Debug, Clone, Copy, PartialEq)]
enum End {
    Eof,
    Reset,
    /// the client reset the connection itself
    ClientReset,
}

/// Send one case and read the response until the server closes; returns the response
/// and how the connection ended (end of stream, or reset: the original closes with unread
/// input after a bad request).
fn exchange(port: u16, c: &Case) -> (Vec<u8>, End) {
    let mut s = TcpStream::connect(("127.0.0.1", port)).expect("connect");
    s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    for (b, pause) in &c.chunks {
        // the server may close (and reset) while a large write is under way
        let _ = s.write_all(b);
        let _ = s.flush();
        if *pause > 0 {
            thread::sleep(Duration::from_millis(*pause));
        }
    }
    match c.close {
        Close::None => {}
        Close::Half => {
            let _ = s.shutdown(Shutdown::Write);
        }
        Close::Reset => {
            socket2::SockRef::from(&s).set_linger(Some(Duration::ZERO)).unwrap();
            drop(s);
            // let the server report it before the next case
            thread::sleep(Duration::from_millis(300));
            return (Vec::new(), End::ClientReset);
        }
    }
    let mut out = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        match s.read(&mut buf) {
            Ok(0) => return (out, End::Eof),
            Ok(n) => out.extend_from_slice(&buf[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock || e.kind() == std::io::ErrorKind::TimedOut => {
                panic!("{}: no end of response from port {}", c.name, port)
            }
            Err(e) if e.kind() == std::io::ErrorKind::ConnectionReset => return (out, End::Reset),
            Err(e) => panic!("{}: read from port {}: {}", c.name, port, e),
        }
    }
}

/// The stdout lines of a run, with the timing-dependent large body masked; returns them
/// and the length of that body (the hex line's length / 2), if one was printed.
fn mask_large(lines: &[String]) -> (Vec<String>, Option<usize>) {
    let mut len = None;
    let v = lines
        .iter()
        .map(|l| {
            // the large body is all 'y': its hex is "7979..."
            if l.len() >= 2 && l.len() % 2 == 0 && l.as_bytes().chunks(2).all(|p| p == b"79") {
                len = Some(l.len() / 2);
                "<large body>".to_string()
            } else {
                l.clone()
            }
        })
        .collect();
    (v, len)
}

fn compile_driver(jar: &Path) -> PathBuf {
    let tmp = std::env::temp_dir().join(format!("sedona-web-diff-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).unwrap();
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/java/WebServerDriver.java");
    let st = Command::new("javac")
        .args(["-nowarn", "-cp"])
        .arg(jar)
        .arg("-d")
        .arg(&tmp)
        .arg(&src)
        .status()
        .expect("javac");
    assert!(st.success(), "javac failed");
    tmp
}

#[test]
fn web_server_matches_java() {
    let root = common::repo_root();
    let jar = root.join("reference/sedona/lib/sedona.jar");
    if !jar.exists() || !tool_ok("java") || !tool_ok("javac") {
        if std::env::var("SEDONA_SOX_SKIP_JAVA").is_ok_and(|v| v == "1") {
            eprintln!("SKIPPED web_server_matches_java: needs java, javac and {}", jar.display());
            return;
        }
        panic!(
            "web_server_matches_java needs java, javac and {} (set SEDONA_SOX_SKIP_JAVA=1 to skip)",
            jar.display()
        );
    }
    let classes = compile_driver(&jar);
    let rust_bin = rust_server();

    let mut jcmd = Command::new("java");
    jcmd.arg("-cp").arg(format!("{}:{}", jar.display(), classes.display())).arg("WebServerDriver");
    let java = start(jcmd);
    let rust = start(Command::new(&rust_bin));

    let mut failures = Vec::new();
    let mut answered = 0;
    let mut ends = Vec::new();
    for c in cases() {
        let (mut j, mut jend) = exchange(java.port, &c);
        let (mut r, mut rend) = exchange(rust.port, &c);
        let mut attempts = 0;
        while jend != rend && j == r && attempts < c.retries {
            attempts += 1;
            (j, jend) = exchange(java.port, &c);
            (r, rend) = exchange(rust.port, &c);
        }
        if !j.is_empty() {
            answered += 1;
        }
        ends.push(jend);
        if c.large_body {
            // how much of the body was read, and so whether the close resets the
            // connection (losing response bytes), depends on timing
            continue;
        }
        if jend != rend && !c.racy_end {
            failures.push(format!("{}: java ended with {:?}, rust with {:?}", c.name, jend, rend));
        }
        if j != r {
            failures.push(format!(
                "{}:\n  java: {:?}\n  rust: {:?}",
                c.name,
                String::from_utf8_lossy(&j),
                String::from_utf8_lossy(&r)
            ));
        }
    }
    // let the servers finish printing
    thread::sleep(Duration::from_millis(500));

    let (jout, jlarge) = mask_large(&java.stdout.lock().unwrap()[1..]);
    let (rout, rlarge) = mask_large(&rust.stdout.lock().unwrap()[1..]);
    eprintln!("large body read: java {:?} bytes, rust {:?} bytes", jlarge, rlarge);
    // how much is read depends on timing; that available() is not capped is checked by
    // the unit test web::socket::tests::available_is_not_capped
    if jlarge.is_some() != rlarge.is_some() {
        failures.push(format!("large body: rust read {:?} bytes, java {:?}", rlarge, jlarge));
    }
    if jout != rout {
        failures.push(format!("stdout:\n  java: {:?}\n  rust: {:?}", jout, rout));
    }
    // stack traces: the exception line only (the port prints no frames)
    let jerr: Vec<String> = java
        .stderr
        .lock()
        .unwrap()
        .iter()
        .filter(|l| !l.starts_with('\t') && !l.starts_with("Caused by") && !l.starts_with("Picked up"))
        .cloned()
        .collect();
    let rerr: Vec<String> = rust.stderr.lock().unwrap().clone();
    if jerr != rerr {
        failures.push(format!("stderr:\n  java: {:?}\n  rust: {:?}", jerr, rerr));
    }
    let _ = std::fs::remove_dir_all(&classes);
    // guard against a vacuous pass: most cases are answered, bodies are printed, and the
    // bad requests leave stack traces
    eprintln!("{} of {} requests answered; {} stdout and {} stderr lines", answered, cases().len(), jout.len(), jerr.len());
    let resets = ends.iter().filter(|e| **e == End::Reset).count();
    eprintln!("{} exchanges ended with a reset by the server", resets);
    assert!(
        answered >= 15 && !jout.is_empty() && jerr.len() >= 8 && resets >= 2,
        "the Java server did not behave as expected"
    );
    assert!(failures.is_empty(), "WebServer differs from the original:\n{}", failures.join("\n"));
}
