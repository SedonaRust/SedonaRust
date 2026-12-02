//! Deterministic randomized robustness tests ("fuzzing") of every decoder entry point of
//! the sedona core: binary and string value decoders, the XML parser, manifests, kit and
//! platform databases, zip, properties, schema, offline apps, time zones, HTTP responses
//! and the command lines.
//!
//! Inputs are real files (the golden kits, manifests, scode and apps, the test data) and
//! hand written seeds, mutated by a seeded xorshift generator: bit flips, interesting
//! bytes, truncation, splices of two inputs, inserted and deleted chunks, dictionary tokens
//! and plain random bytes.  The property checked is the one every decoder owes its caller:
//! no panic, no hang and no unbounded allocation; damaged input must come back as an
//! error.
//!
//! * a panic is caught and reported with the target, the case number and the input;
//! * a single allocation over [`ALLOC_LIMIT`] aborts the process after printing the case
//!   (the global allocator of this test binary checks every allocation);
//! * a case that makes no progress for [`HANG_SECS`] seconds aborts the process after
//!   printing the case.
//!
//! The number of cases per target is `SEDONA_FUZZ_ITERS` (default 2000; slow targets run
//! a tenth of that) and the seed is `SEDONA_FUZZ_SEED` (default fixed), so a failure is
//! reproducible: `SEDONA_FUZZ_ITERS=200000 cargo test -p sedona --release --test fuzz_decoders`.

use sedona::buf::Buf;
use sedona::kit::{KitDb, KitFile};
use sedona::manifest::{manifest_zip_util, KitManifest, ManifestDb, SlotManifest, TypeManifest};
use sedona::offline::OfflineApp;
use sedona::platform::{NativeManifest, ParFile, PlatformDb, PlatformManifest};
use sedona::util::abstime::Abstime;
use sedona::util::properties::Properties;
use sedona::util::sedonadev::{download, http, upload};
use sedona::util::time_zone::TimeZone;
use sedona::util::zip::{ZipFile, ZipInputStream, ZipOutputStream};
use sedona::util::{base64, file_util, java, text_util, Version};
use sedona::xml::{XElem, XInputStreamReader, XParser};
use sedona::{Depend, Env, Facets, KitPart, Schema, Value};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::io::{Read, Write};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Once, OnceLock};
use std::time::{Duration, Instant};

////////////////////////////////////////////////////////////////
// Allocation limit
////////////////////////////////////////////////////////////////

/// No decoder needs a single allocation this large for the inputs used here (the largest
/// is well under a megabyte, and deflate expands at most about 1000 times).
const ALLOC_LIMIT: usize = 256 << 20;

thread_local! {
    /// (target, case) of the case running on this thread, for the allocation report
    static CURRENT: Cell<(&'static str, u64)> = const { Cell::new(("", 0)) };
    /// its input, for the same report
    static CURRENT_INPUT: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

static REPORTING: AtomicBool = AtomicBool::new(false);

struct LimitedAlloc;

impl LimitedAlloc {
    fn check(size: usize) {
        if size > ALLOC_LIMIT && !REPORTING.swap(true, Ordering::SeqCst) {
            let (target, case) = CURRENT.with(|c| c.get());
            // straight to the unbuffered stderr (eprintln! would go to the test's capture,
            // lost by the abort); write! formats without allocating
            let _ = writeln!(std::io::stderr(), "\nFUZZ unbounded allocation of {} bytes in target {} case {}", size, target, case);
            let _ = CURRENT_INPUT.try_with(|d| d.try_borrow().map(|d| writeln!(std::io::stderr(), "input: {}", d)));
            std::process::abort();
        }
    }
}

// SAFETY: forwards to the system allocator unchanged; the only addition is a size check
// that aborts the process.  A global allocator is the only way to observe every
// allocation a decoder makes, which is the property under test.
unsafe impl GlobalAlloc for LimitedAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        Self::check(layout.size());
        System.alloc(layout)
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        Self::check(layout.size());
        System.alloc_zeroed(layout)
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        Self::check(new_size);
        System.realloc(ptr, layout, new_size)
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        System.dealloc(ptr, layout)
    }
}

#[global_allocator]
static GLOBAL: LimitedAlloc = LimitedAlloc;

////////////////////////////////////////////////////////////////
// PRNG and mutation
////////////////////////////////////////////////////////////////

/// xorshift64*
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// uniform in `0..n` (n > 0)
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }

    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }

    fn bytes(&mut self, n: usize) -> Vec<u8> {
        (0..n).map(|_| self.next() as u8).collect()
    }
}

const INTERESTING: [u8; 12] = [0, 1, 0x7f, 0x80, 0xff, 0xfe, 0x20, b'<', b'>', b'&', b'"', b'\n'];

/// Tokens that steer text decoders into their interesting branches.
const DICT: [&str; 48] = [
    "<", ">", "</", "/>", "<?xml version='1.0'?>", "<!--", "-->", "<![CDATA[", "]]>", "<!DOCTYPE x>", "&amp;", "&#x",
    "&#", ";", "&lt", "=\"", "'", "xmlns:", ":", "\\u", "\\ud83d", "\\", "0x", "0x[", "]", "-", "+", ".", "..", "e", "E",
    "NaN", "Infinity", "2147483648", "-9223372036854775809", "9999999999999999999999", ",", "=", "#", " ", "\t", "\r\n",
    "\u{e9}", "\u{1F600}", "\u{661}", "T", "Z", "null",
];

fn mutate(rng: &mut Rng, corpus: &[Vec<u8>]) -> Vec<u8> {
    if rng.chance(3) {
        let n = rng.below(64);
        return rng.bytes(n);
    }
    let mut d = rng.pick(corpus).clone();
    let rounds = 1 + rng.below(4);
    for _ in 0..rounds {
        match rng.below(10) {
            // flip bits
            0 | 1 => {
                if !d.is_empty() {
                    for _ in 0..1 + rng.below(8) {
                        let i = rng.below(d.len());
                        d[i] ^= 1 << rng.below(8);
                    }
                }
            }
            // interesting or random byte
            2 => {
                if !d.is_empty() {
                    let i = rng.below(d.len());
                    d[i] = if rng.chance(50) { *rng.pick(&INTERESTING) } else { rng.next() as u8 };
                }
            }
            // truncate
            3 => {
                let n = rng.below(d.len() + 1);
                d.truncate(n);
            }
            // splice with another input
            4 => {
                let other = rng.pick(corpus);
                let a = rng.below(d.len() + 1);
                let b = rng.below(other.len() + 1);
                d.truncate(a);
                d.extend_from_slice(&other[b..]);
            }
            // insert random bytes
            5 => {
                let at = rng.below(d.len() + 1);
                let n = 1 + rng.below(16);
                let ins = rng.bytes(n);
                d.splice(at..at, ins);
            }
            // delete a chunk
            6 => {
                if !d.is_empty() {
                    let a = rng.below(d.len());
                    let b = (a + 1 + rng.below(32)).min(d.len());
                    d.drain(a..b);
                }
            }
            // duplicate a chunk
            7 => {
                if !d.is_empty() && d.len() < 1 << 20 {
                    let a = rng.below(d.len());
                    let b = (a + 1 + rng.below(64)).min(d.len());
                    let chunk = d[a..b].to_vec();
                    let at = rng.below(d.len() + 1);
                    d.splice(at..at, chunk);
                }
            }
            // dictionary token
            _ => {
                let at = rng.below(d.len() + 1);
                let tok = rng.pick(&DICT).as_bytes().to_vec();
                d.splice(at..at, tok);
            }
        }
    }
    d
}

/// A mutated input read as text (invalid UTF-8 replaced).
fn mutate_str(rng: &mut Rng, corpus: &[Vec<u8>]) -> String {
    String::from_utf8_lossy(&mutate(rng, corpus)).into_owned()
}

fn strs(items: &[&str]) -> Vec<Vec<u8>> {
    items.iter().map(|s| s.as_bytes().to_vec()).collect()
}

////////////////////////////////////////////////////////////////
// Driver
////////////////////////////////////////////////////////////////

const HANG_SECS: u64 = 60;

fn iters() -> u64 {
    std::env::var("SEDONA_FUZZ_ITERS").ok().and_then(|v| v.parse().ok()).unwrap_or(2000)
}

fn seed() -> u64 {
    std::env::var("SEDONA_FUZZ_SEED").ok().and_then(|v| v.parse().ok()).unwrap_or(0x5ED0_7A)
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{:02x}", x)).collect()
}

fn init() {
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        // every PlatformDb::db(), ManifestDb::global() and Env::global() in this process
        // works in a scratch home, never in the repository
        let home = scratch("home");
        std::fs::create_dir_all(home.join("lib")).unwrap();
        std::env::set_var("SEDONA_HOME", &home);
        std::env::set_var("TZ", "America/New_York");
        // panics are collected and reported per target; keep the default hook quiet
        std::panic::set_hook(Box::new(|_| {}));
    });
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sedona-fuzz-{}-{}", std::process::id(), name));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// What the current case is about, readable by the watchdog thread.
#[derive(Clone, Default)]
struct Desc(Arc<std::sync::Mutex<String>>);

impl Desc {
    /// Record the input of the case; called before the decoder runs.
    fn set(&self, s: String) {
        CURRENT_INPUT.with(|d| d.borrow_mut().clone_from(&s));
        if let Ok(mut d) = self.0.lock() {
            *d = s;
        }
    }

    fn get(&self) -> String {
        self.0.lock().map(|d| d.clone()).unwrap_or_default()
    }
}

/// Run `cases` cases of `target`.  `case` makes one input from the generator, records it
/// with [`Desc::set`] and exercises the decoders with it.
fn run(target: &'static str, cases: u64, mut case: impl FnMut(&mut Rng, &Desc)) {
    init();
    let heartbeat = Arc::new(AtomicU64::new(0));
    let done = Arc::new(AtomicBool::new(false));
    let desc = Desc::default();
    let watchdog = {
        let (heartbeat, done, desc) = (heartbeat.clone(), done.clone(), desc.clone());
        std::thread::spawn(move || {
            let mut seen = u64::MAX;
            let mut since = Instant::now();
            while !done.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(200));
                let beat = heartbeat.load(Ordering::SeqCst);
                if beat != seen {
                    seen = beat;
                    since = Instant::now();
                } else if since.elapsed() > Duration::from_secs(HANG_SECS) {
                    let _ = writeln!(std::io::stderr(), "\nFUZZ hang in target {} case {}: {}", target, beat.wrapping_sub(1), desc.get());
                    std::process::abort();
                }
            }
        })
    };

    let mut rng = Rng::new(seed() ^ java::string_hash_code(target) as u64);
    let mut failures: Vec<String> = Vec::new();
    let mut slowest = (Duration::ZERO, 0);
    for i in 0..cases {
        CURRENT.with(|c| c.set((target, i)));
        // (the case number moves on before the case starts, so a hang is seen even when
        // the first case hangs)
        heartbeat.store(i + 1, Ordering::SeqCst);
        desc.set(String::new());
        let started = Instant::now();
        let result = catch_unwind(AssertUnwindSafe(|| case(&mut rng, &desc)));
        let took = started.elapsed();
        if took > slowest.0 {
            slowest = (took, i);
        }
        if let Err(p) = result {
            let msg = p
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_default();
            failures.push(format!("case {}: panic '{}' on {}", i, msg, desc.get()));
            if failures.len() >= 20 {
                break;
            }
        }
    }
    done.store(true, Ordering::SeqCst);
    let _ = watchdog.join();
    if std::env::var("SEDONA_FUZZ_VERBOSE").is_ok() {
        eprintln!("fuzz {}: {} cases, slowest case {} took {:?}", target, cases, slowest.1, slowest.0);
    }
    assert!(failures.is_empty(), "fuzz target {}: {} failure(s)\n{}", target, failures.len(), failures.join("\n"));
}

////////////////////////////////////////////////////////////////
// Corpora
////////////////////////////////////////////////////////////////

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(rel: &str) -> Vec<u8> {
    let p = repo_root().join(rel);
    std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {}", p.display(), e))
}

fn files_in(rel: &str, ext: &str) -> Vec<Vec<u8>> {
    let mut paths: Vec<PathBuf> = walk(&repo_root().join(rel)).into_iter().filter(|p| p.to_string_lossy().ends_with(ext)).collect();
    paths.sort();
    paths.iter().map(|p| std::fs::read(p).unwrap()).collect()
}

fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                out.extend(walk(&p));
            } else {
                out.push(p);
            }
        }
    }
    out
}

fn kits() -> &'static Vec<Vec<u8>> {
    static C: OnceLock<Vec<Vec<u8>>> = OnceLock::new();
    C.get_or_init(|| files_in("testdata/golden/kits", ".kit"))
}

fn manifests() -> &'static Vec<Vec<u8>> {
    static C: OnceLock<Vec<Vec<u8>>> = OnceLock::new();
    C.get_or_init(|| files_in("testdata/golden/manifests", ".xml"))
}

fn small_manifests() -> &'static Vec<Vec<u8>> {
    static C: OnceLock<Vec<Vec<u8>>> = OnceLock::new();
    C.get_or_init(|| manifests().iter().filter(|m| m.len() < 12_000).cloned().collect())
}

fn sabs() -> &'static Vec<Vec<u8>> {
    static C: OnceLock<Vec<Vec<u8>>> = OnceLock::new();
    C.get_or_init(|| {
        let mut v = files_in("testdata/golden/apps", ".sab");
        v.extend(files_in("crates/sedona/tests/data/offline", ".sab"));
        v
    })
}

fn saxes() -> &'static Vec<Vec<u8>> {
    static C: OnceLock<Vec<Vec<u8>>> = OnceLock::new();
    C.get_or_init(|| {
        let mut v = files_in("apps", ".sax");
        v.extend(files_in("crates/sedona/tests/data/offline", ".sax"));
        v
    })
}

fn platform_xml() -> Vec<u8> {
    let z = ZipFile::from_bytes("par", read("crates/sedona/tests/data/core_platform_par.zip")).unwrap();
    z.read_entry("platformManifest.xml").unwrap().unwrap()
}

/// XML documents of every kind, plain and zipped.
fn xml_docs() -> &'static Vec<Vec<u8>> {
    static C: OnceLock<Vec<Vec<u8>>> = OnceLock::new();
    C.get_or_init(|| {
        let mut v: Vec<Vec<u8>> = small_manifests().clone();
        v.extend(saxes().iter().filter(|s| s.len() < 20_000).cloned());
        v.push(platform_xml());
        v.extend(strs(&[
            "<?xml version='1.0' encoding='UTF-8'?>\n<a x='1' y=\"&lt;&#x41;&#66;\">t<b/><![CDATA[c]]><!-- c --><?pi x?></a>",
            "<n:a xmlns:n='urn:x' xmlns='urn:d'><n:b n:c='1'><c/></n:b></n:a>",
            "<!DOCTYPE a [<!ELEMENT a ANY>]><a>&amp;&quot;&apos;&gt;</a>",
            "\u{feff}<a>\u{e9}\u{20ac}\u{1F600}</a>",
        ]));
        // UTF-16 with byte order marks
        let utf16: Vec<u16> = "<a b='c'>d\u{e9}</a>".encode_utf16().collect();
        v.push([vec![0xfe, 0xff], utf16.iter().flat_map(|u| u.to_be_bytes()).collect()].concat());
        v.push([vec![0xff, 0xfe], utf16.iter().flat_map(|u| u.to_le_bytes()).collect()].concat());
        // zipped (the way XWriter.setZipped writes it)
        let mut z = ZipOutputStream::new();
        z.put_entry("doc.xml", &v[0]).unwrap();
        v.push(z.finish());
        v
    })
}

/// A Sedona home with the golden kits and manifests, as the tools see it.
fn golden_home() -> &'static PathBuf {
    static H: OnceLock<PathBuf> = OnceLock::new();
    H.get_or_init(|| {
        let home = scratch("golden");
        for entry in std::fs::read_dir(repo_root().join("testdata/golden/kits")).unwrap() {
            let path = entry.unwrap().path();
            let n = path.file_name().unwrap().to_string_lossy().into_owned();
            if let Some(dash) = n.find('-') {
                let d = home.join("kits").join(&n[..dash]);
                std::fs::create_dir_all(&d).unwrap();
                std::fs::copy(&path, d.join(&n)).unwrap();
            }
        }
        for p in walk(&repo_root().join("testdata/golden/manifests")) {
            let rel = p.strip_prefix(repo_root().join("testdata/golden")).unwrap().to_path_buf();
            std::fs::create_dir_all(home.join(&rel).parent().unwrap()).unwrap();
            std::fs::copy(&p, home.join(&rel)).unwrap();
        }
        home.canonicalize().unwrap()
    })
}

fn golden_db() -> &'static ManifestDb {
    static DB: OnceLock<ManifestDb> = OnceLock::new();
    DB.get_or_init(|| ManifestDb::new(golden_home()))
}

/// Exercise everything a parsed element offers to a reader.
fn touch(x: &XElem) {
    let _ = x.name();
    for k in x.elems() {
        touch(k);
    }
}

////////////////////////////////////////////////////////////////
// Targets
////////////////////////////////////////////////////////////////

/// 1. Buf readers and the Buf string/binary decoders.
#[test]
fn fuzz_buf() {
    let mut corpus = sabs().clone();
    corpus.extend(files_in("testdata/golden/scode", ".scode").into_iter().map(|s| s[..s.len().min(4096)].to_vec()));
    corpus.extend(strs(&["0x[00 ab\n\tff]", "0x[]", "AKv/", "0x[0", "0x[zz]"]));
    run("buf", iters(), |rng, desc: &Desc| {
        let data = mutate(rng, &corpus);
        let ops: Vec<usize> = (0..1 + rng.below(40)).map(|_| rng.below(20)).collect();
        let lens: Vec<u64> = (0..ops.len()).map(|_| if rng.chance(20) { rng.next() } else { rng.below(300) as u64 }).collect();
        desc.set(format!("ops {:?} lens {:?} data {}", ops, lens, hex(&data)));
        let text = String::from_utf8_lossy(&data).into_owned();
        let _ = Buf::from_string(&text);
        let _ = Buf::decode_string(&text);
        let mut b = Buf::from_bytes(data.clone());
        let mut src: &[u8] = &data;
        for (op, len) in ops.iter().zip(lens.iter()) {
            let len = *len;
            let _ = match op {
                0 => b.read_u1().map(|_| ()),
                1 => b.read_s1().map(|_| ()),
                2 => b.read_u2().map(|_| ()),
                3 => b.read_s2().map(|_| ()),
                4 => b.read_i4().map(|_| ()),
                5 => b.read_i8().map(|_| ()),
                6 => b.read_f4().map(|_| ()),
                7 => b.read_f8().map(|_| ()),
                8 => b.read_str().map(|_| ()),
                9 => b.read_bool().map(|_| ()),
                10 => {
                    let mut out = vec![0u8; (len % 300) as usize];
                    b.read_bytes(&mut out);
                    Ok(())
                }
                11 => b.peek().map(|_| ()),
                // (skipping or seeking far past the end and then writing allocates up to the
                // position, as in the original: positions are the caller's, not the input's)
                12 => {
                    b.skip_bytes((len % 1000) as usize);
                    Ok(())
                }
                // read_from reserves its length up front (as the original does): only
                // lengths a caller could reasonably ask for
                13 => b.read_from(&mut src, (len % (1 << 20)) as usize).map(|_| ()),
                14 => b.read_fully_from(&mut src, len as i64),
                15 => b.read_exact_from(&mut src, len as usize),
                16 => b.read_to_end(&mut src),
                17 => Buf::decode_binary(&mut b).map(|_| ()),
                18 => {
                    b.seek((len as usize) % (b.size() + 1));
                    Ok(())
                }
                _ => {
                    let _ = b.dump_to_string();
                    Ok(())
                }
            };
        }
    });
}

/// 2. Base64.
#[test]
fn fuzz_base64() {
    let mut rng0 = Rng::new(1);
    let mut corpus: Vec<Vec<u8>> = (0..20).map(|i| base64::encode(&rng0.bytes(i * 3 + i % 3)).into_bytes()).collect();
    corpus.extend(strs(&["", "=", "==", "A===", "QQ", "QQ=", "QUJD", "Q\nUJD", "@@@@"]));
    run("base64", iters(), |rng, desc: &Desc| {
        let s = mutate_str(rng, &corpus);
        desc.set(format!("{:?}", s));
        let _ = base64::decode(&s);
        let _ = base64::decode_to_string(&s);
    });
}

/// 3. Value decoders, binary and string, for every type id (and invalid ones).
#[test]
fn fuzz_values() {
    let mut corpus = sabs().iter().map(|s| s[..s.len().min(512)].to_vec()).collect::<Vec<_>>();
    corpus.extend(strs(&[
        "true", "false", "null", "127", "-128", "32767", "2147483647", "-9223372036854775808", "1.5", "NaN", "-Infinity",
        "0x[0102]", "AQI=", "hello", "1e40", "0.1f", "", " 1",
    ]));
    run("values", iters(), |rng, desc: &Desc| {
        let data = mutate(rng, &corpus);
        let type_id = rng.below(24) as i32 - 2;
        desc.set(format!("type {} data {}", type_id, hex(&data)));
        let mut b = Buf::from_bytes(data.clone());
        if let Ok(v) = Value::decode_binary_as(type_id, &mut b) {
            let _ = v.decode_binary(&mut Buf::from_bytes(data.clone()));
            let _ = v.decode_string(&String::from_utf8_lossy(&data));
        }
        if let Ok(v) = Value::decode_string_as(type_id, &String::from_utf8_lossy(&data)) {
            let _ = v.decode_binary(&mut Buf::from_bytes(data.clone()));
        }
    });
}

/// 4. Number and literal parsers.
#[test]
fn fuzz_numbers_and_text() {
    let corpus = strs(&[
        "0", "-0", "+1", "2147483647", "-2147483648", "9223372036854775807", "-9223372036854775808", "0x7f", "#ff", "017",
        "-0x80000000", "1.0", "1e10", "1.4e-45", "3.4028235e38", "0x1.8p1", "NaN", "-Infinity", ".5", "5.", "1d", "1f",
        "\"a\\nb\\u0041\\t\"", "'c'", "abcdef0123", "FFFFFFFFFFFFFFFF", "a,b,,c,", "\u{661}\u{662}",
    ]);
    run("numbers", iters(), |rng, desc: &Desc| {
        let s = mutate_str(rng, &corpus);
        let radix = 2 + rng.below(35) as u32;
        desc.set(format!("{:?} radix {}", s, radix));
        let _ = java::parse_float(&s);
        let _ = java::parse_double(&s);
        let _ = java::parse_int(&s);
        let _ = java::parse_long(&s);
        let _ = java::parse_int_radix(&s, radix);
        let _ = java::parse_long_radix(&s, radix);
        let _ = java::decode_int(&s);
        let _ = java::decode_long(&s);
        let _ = text_util::from_literal(&s);
        let _ = text_util::parse_hex_long(&s);
        for c in s.chars().take(8) {
            let _ = text_util::hex_char_to_int(c);
        }
        let delim = s.chars().next().unwrap_or(',');
        let _ = text_util::split(&s, delim);
        let _ = text_util::split_and_trim(&s, ',');
    });
}

/// 5. Version, Depend, KitPart, Abstime.
#[test]
fn fuzz_small_parsers() {
    let corpus = strs(&[
        "1.2.29", "1", "1..2", ".", "1.2.3.4.5.6.7.8.9.10.11.12.13.14.15.16.17", "sys 1.0", "sys 1.0+", "sys 1.0-",
        "sys 1.0-1.2", "sys 1.0=", "sys 0xd3984c51", "sys 1.2, 0x12345678", "sys 1.0, 1.2+, 0xabcdef00", "sys-d3984c51",
        "sys-", "-1", "sox-397a84dd", "2009-06-25T13:45:02.123-04:00", "1582-10-10T00:00:00Z", "0000-01-01T00:00:00Z",
        "2000-02-29T12:34:56.789Z", "9999-99-99T99:99:99.999+99:99",
    ]);
    run("small_parsers", iters(), |rng, desc: &Desc| {
        let s = mutate_str(rng, &corpus);
        desc.set(format!("{:?}", s));
        if let Ok(v) = Version::parse(&s) {
            let _ = v.to_string();
            let _ = Version::from_segments(&[1, 2, 3], rng.below(6));
        }
        if let Ok(d) = Depend::parse(&s) {
            let _ = d.to_string();
        }
        let _ = KitPart::parse(&s);
        if let Ok(a) = Abstime::parse(&s) {
            let _ = a.encode();
            let _ = a.to_string();
            let _ = (a.get_year(), a.get_weekday(), a.in_daylight_time());
        }
        let xml = format!("<depend on={:?} other='{}'/>", s, s.replace('\'', ""));
        if let Ok(x) = XParser::from_str("d.xml", &xml).parse() {
            let _ = Depend::decode_xml(&x);
            let _ = x.get_depend("other");
            let _ = x.get_depend("on");
        }
    });
}

/// 6. The XML reader and parser: whole documents, the pull API, skip and skip_to.
#[test]
fn fuzz_xml() {
    let corpus = xml_docs();
    run("xml", iters(), |rng, desc: &Desc| {
        let data = mutate(rng, corpus);
        let mode = rng.below(4);
        let skips: Vec<usize> = (0..8).map(|_| rng.below(6)).collect();
        desc.set(format!("mode {} skips {:?} data {}", mode, skips, hex(&data)));
        match mode {
            0 => {
                if let Ok(x) = XParser::from_bytes("f.xml", data).parse() {
                    touch(&x);
                }
            }
            1 => {
                let mut r = XInputStreamReader::new(data);
                let _ = r.get_encoding();
                let _ = r.is_zipped();
                for _ in 0..1 << 20 {
                    match r.read() {
                        Ok(c) if c >= 0 => {}
                        _ => break,
                    }
                }
            }
            2 => {
                let mut p = XParser::from_bytes("f.xml", data);
                for (i, &s) in skips.iter().cycle().take(10_000).enumerate() {
                    let r = match s {
                        0 if i % 7 == 3 => p.skip().map(|_| XParser::TEXT),
                        1 if i % 5 == 2 => {
                            let d = p.depth();
                            p.skip_to(d.saturating_sub(1)).map(|_| XParser::TEXT)
                        }
                        2 if i % 11 == 5 => p.parse_current().map(|x| {
                            touch(&x);
                            XParser::TEXT
                        }),
                        _ => p.next(),
                    };
                    let _ = p.elem().map(|e| e.name().len());
                    match r {
                        Ok(XParser::EOF) | Err(_) => break,
                        _ => {}
                    }
                }
            }
            _ => {
                let s = String::from_utf8_lossy(&data).into_owned();
                if let Ok(mut p) = XParser::make("m.xml", s.as_bytes()) {
                    let _ = p.parse();
                }
            }
        }
    });
}

/// 7. Facets and kit, type and slot manifests decoded from (damaged) manifest XML.
#[test]
fn fuzz_manifest_xml() {
    let mut corpus = small_manifests().clone();
    corpus.extend(strs(&[
        "<facets><str name='a' val='x'/><int name='b' val='12'/><float name='c' val='1.5'/><bool name='d' val='true'/><buf name='e' val='0x[01]'/></facets>",
    ]));
    run("manifest_xml", iters(), |rng, desc: &Desc| {
        let data = mutate(rng, &corpus);
        desc.set(hex(&data));
        let x = match XParser::from_bytes("m.xml", data).parse() {
            Ok(x) => x,
            Err(_) => return,
        };
        let _ = Facets::decode_xml(Some(&x));
        let _ = Facets::decode_xml(x.elem("facets"));
        let _ = KitManifest::from_xml(&x);
        let mut km = KitManifest::new("sys");
        let _ = km.decode_xml(&x);
        for t in x.elems_named("type") {
            let _ = TypeManifest::decode_xml("sys", t);
            for s in t.elems_named("slot") {
                let _ = SlotManifest::decode_xml("sys::T", s);
                let _ = Facets::decode_xml(s.elem("facets"));
            }
        }
    });
}

/// 8. Manifests from zips and from the manifest database's files.
#[test]
fn fuzz_manifest_files() {
    let mut corpus = vec![read("crates/sedona/tests/data/core_manifests.zip")];
    corpus.extend(small_manifests().iter().take(6).cloned());
    let home = scratch("mdb");
    let db = ManifestDb::new(&home);
    let parts = ["sys-d3984c51", "sox-397a84dd", "inet-25648ba7", "bad-11111111", "web-671fe803"];
    run("manifest_files", iters() / 4, |rng, desc: &Desc| {
        let data = mutate(rng, &corpus);
        let n = rng.below(4);
        let ps: Vec<KitPart> = (0..n).map(|_| KitPart::parse(*rng.pick(&parts)).unwrap()).collect();
        desc.set(format!("parts {:?} data {}", ps.iter().map(|p| p.to_string()).collect::<Vec<_>>(), hex(&data)));
        let _ = manifest_zip_util::extract(&data, &ps);
        let _ = manifest_zip_util::extract_one(&data, &KitPart::parse("sys-d3984c51").unwrap());
        // the same bytes as an installed manifest file
        let part = KitPart::parse(*rng.pick(&parts)).unwrap();
        let f = db.to_file(&part);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(&f, &data).unwrap();
        let _ = db.load(&part);
        let _ = db.load_for_local_kit(&part.name);
        let _ = db.list_installed_parts(&part.name);
        let _ = std::fs::remove_file(&f);
    });
}

/// 9. Kit file names and the kit database.
#[test]
fn fuzz_kit_db() {
    let corpus = strs(&[
        "sys-d3984c51-1.2.29.kit", "sox-397a84dd-1.0.kit", "a-b-c.kit", "x.kit", "-.kit", "sys-zzzz-1.kit", "sys-1-.kit",
        "sys-ffffffffffff-1.2.kit", "sys-d3984c51-null.kit",
    ]);
    let home = scratch("kdb");
    let db = KitDb::new(&home);
    run("kit_db", iters() / 4, |rng, desc: &Desc| {
        let name = mutate_str(rng, &corpus).replace(['/', '\0'], "_");
        let dep = mutate_str(rng, &strs(&["sys 1.0", "sys 0xd3984c51", "sys 1.2.29=", "sys"]));
        desc.set(format!("{:?} depend {:?}", name, dep));
        let _ = KitFile::new(Path::new(&name));
        let kit = name.split('-').next().unwrap_or("").to_string();
        if !kit.is_empty() && kit != "." && kit != ".." && name.len() < 200 {
            let d = home.join("kits").join(&kit);
            if std::fs::create_dir_all(&d).is_ok() && std::fs::write(d.join(&name), b"").is_ok() {
                let _ = db.list(&kit);
                let _ = db.match_best_named(&kit);
                if let Ok(dep) = Depend::parse(&dep) {
                    let _ = db.match_best(&dep);
                }
                let _ = std::fs::remove_file(d.join(&name));
            }
        }
    });
}

/// 10. Platform manifests, PAR files and the platform database.
#[test]
fn fuzz_platform() {
    let par = read("crates/sedona/tests/data/core_platform_par.zip");
    let mut zipped = ZipOutputStream::new();
    zipped.put_entry("platformManifest.xml", &platform_xml()).unwrap();
    zipped.put_entry("svm/svm", b"binary").unwrap();
    let corpus = vec![par, zipped.finish(), platform_xml()];
    let home = scratch("pdb");
    let db = PlatformDb::new(&home);
    run("platform", iters() / 4, |rng, desc: &Desc| {
        let data = mutate(rng, &corpus);
        let id = mutate_str(rng, &strs(&["acme-jace-1.0", "tridium-jace-win32-1.0.37", "acme", "acme-", "-"]));
        desc.set(format!("id {:?} data {}", id, hex(&data)));
        if let Ok(x) = XParser::from_bytes("p.xml", data.clone()).parse() {
            let _ = PlatformManifest::decode_xml(&x);
            for n in x.elems_named("natives") {
                let _ = NativeManifest::decode_xml(n);
            }
        }
        if let Ok(p) = ParFile::from_bytes("x.par", data.clone()) {
            let _ = p.get_platform_manifest();
            let _ = db.install_par(&p);
        }
        let _ = db.install_zip(&data);
        let _ = db.load(&id);
        let _ = db.load_exact(&id);
        let _ = db.get_vm(&id);
        let _ = db.list();
    });
}

/// 11. Zip containers: central directory and sequential reading.
#[test]
fn fuzz_zip() {
    let mut corpus: Vec<Vec<u8>> = kits().iter().filter(|k| k.len() < 40_000).cloned().collect();
    corpus.push(read("crates/sedona/tests/data/core_platform_par.zip"));
    corpus.push(read("crates/sedona/tests/data/core_manifests.zip"));
    run("zip", iters(), |rng, desc: &Desc| {
        let data = mutate(rng, &corpus);
        desc.set(hex(&data));
        if let Ok(z) = ZipFile::from_bytes("z.zip", data.clone()) {
            for e in z.entries() {
                let _ = z.read(e);
                let _ = e.is_directory();
            }
            let _ = z.read_entry("manifest.xml");
            let _ = z.get_entry("meta");
        }
        let mut zin = ZipInputStream::new(&data);
        for _ in 0..10_000 {
            match zin.next_entry() {
                Ok(Some(_)) => {}
                _ => break,
            }
        }
    });
}

/// 12. Properties files and the environment.
#[test]
fn fuzz_properties() {
    let mut corpus = vec![read("lib/sedona.properties")];
    corpus.extend(strs(&["a=b\n", "a\\\n b", "k=\\u0041\\ud83d\\ude00", "k=\\u00", "#c\n!d\n e : f \\\n", "\\", "a=b\\"]));
    let home = scratch("env");
    std::fs::create_dir_all(home.join("lib")).unwrap();
    run("properties", iters(), |rng, desc: &Desc| {
        let data = mutate(rng, &corpus);
        desc.set(hex(&data));
        let mut p = Properties::new();
        let _ = p.load_bytes(&data);
        let _ = Properties::new().load(&data[..]);
        let _ = file_util::read_lines_from(&data[..]);
        if rng.chance(10) {
            std::fs::write(home.join("lib/sedona.properties"), &data).unwrap();
            let env = Env::load(&home);
            let _ = env.get_property_bool("sedonadev.autodownload", false);
        }
    });
}

/// 13 (and the offline apps). Schemas: binary from damaged `.sab` files, XML from damaged
/// `.sax` files, by kit parts, kit sorting and type lookup.
#[test]
fn fuzz_schema_and_apps() {
    let mut corpus = sabs().clone();
    corpus.extend(saxes().iter().filter(|s| s.len() < 40_000).cloned());
    let db = golden_db();
    let names = ["sys", "sox", "inet", "control", "/etc", "..", "", "sys-x"];
    run("schema_apps", iters() / 4, |rng, desc: &Desc| {
        let data = mutate(rng, &corpus);
        let qname = mutate_str(rng, &strs(&["sys::Component", "control::Add2", "sys::App", "::", "a::b::c", "sys"]));
        desc.set(format!("qname {:?} data {}", qname, hex(&data)));
        {
            if let Ok(app) = OfflineApp::decode_app_binary_from(db, &mut Buf::from_bytes(data.clone())) {
                let _ = app.flash_size();
                let _ = app.get_links();
            }
            if data.len() > 8 {
                if let Ok(s) = Schema::decode_binary_from(db, &mut Buf::from_bytes(data[8..].to_vec())) {
                    let _ = s.type_named(&qname);
                }
            }
        }
        if let Ok(x) = XParser::from_bytes("a.sax", data.clone()).parse() {
            let _ = OfflineApp::decode_app_xml_from(db, &x);
            if let Some(sx) = x.elem("schema") {
                if let Ok(s) = Schema::decode_xml_from(db, sx) {
                    let _ = s.type_named(&qname);
                }
            }
        }
        let mut parts: Vec<KitPart> = (0..rng.below(4))
            .map(|_| KitPart::new(*rng.pick(&names), rng.next() as i32))
            .collect();
        if rng.chance(50) {
            parts.push(KitPart::parse("sys-d3984c51").unwrap());
        }
        let _ = Schema::load_from(db, &mut parts);
        let mut kit_names: Vec<String> = (0..rng.below(12)).map(|_| rng.pick(&names).to_string()).collect();
        let _ = Schema::sort_kits(&mut kit_names, |s| s.as_str());
    });
}

/// 14. Time zones: TZif files, POSIX rules and zone names; the results are used.
#[test]
fn fuzz_time_zones() {
    let mut corpus: Vec<Vec<u8>> = ["America/New_York", "Europe/Berlin", "Australia/Sydney", "Asia/Kolkata", "UTC"]
        .iter()
        .filter_map(|z| std::fs::read(Path::new("/usr/share/zoneinfo").join(z)).ok())
        .collect();
    corpus.extend(strs(&[
        "EST5EDT,M3.2.0,M11.1.0", "CET-1CEST,M3.5.0,M10.5.0/3", "<+0330>-3:30", "AEST-10AEDT,M10.1.0,M4.1.0/3",
        "EST5EDT,J60/2,300/-1:30", "UTC0", "WART4WARST,J1/0,J365/25",
    ]));
    let millis = [i64::MIN, i64::MIN / 1000, -12_219_292_800_000, -1, 0, 1_700_000_000_000, i64::MAX / 1000, i64::MAX];
    run("time_zones", iters(), |rng, desc: &Desc| {
        let data = mutate(rng, &corpus);
        let m = if rng.chance(50) { *rng.pick(&millis) } else { rng.next() as i64 };
        desc.set(format!("millis {} data {}", m, hex(&data)));
        let s = String::from_utf8_lossy(&data).into_owned();
        let zones = [TimeZone::from_tzif("x", &data), TimeZone::from_posix(&s), TimeZone::for_id(&s)];
        for z in zones.into_iter().flatten() {
            let _ = z.fields(m);
            let _ = z.info_at(m);
            let _ = z.raw_offset();
            let _ = Abstime::make_tz(m, z.clone()).encode();
        }
    });
}

/// 15. HTTP: URLs, and responses from a local server through the downloads.
#[test]
fn fuzz_http_downloads() {
    let corpus = strs(&[
        "HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello",
        "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n2;x=y\r\nde\r\n0\r\n\r\n",
        "HTTP/1.0 404 Not Found\n\nrest of stream",
        "HTTP/1.1 302 Found\r\nLocation: /other\r\nContent-Length: 0\r\n\r\n",
        "HTTP/1.1 200 OK\r\n\r\n<kitManifest name='sys' checksum='d3984c51'/>",
        "HTTP/1.1 204 No Content\r\n\r\n",
    ]);
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let next_response: Arc<std::sync::Mutex<Vec<u8>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
    {
        let next_response = next_response.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
                // read the request head
                let mut head = Vec::new();
                let mut b = [0u8; 1];
                while !head.ends_with(b"\r\n\r\n") && head.len() < 1 << 16 {
                    match stream.read(&mut b) {
                        Ok(1) => head.push(b[0]),
                        _ => break,
                    }
                }
                let resp = next_response.lock().map(|r| r.clone()).unwrap_or_default();
                let _ = stream.write_all(&resp);
            }
        });
    }
    let home = scratch("http");
    std::fs::create_dir_all(home.join("lib")).unwrap();
    std::fs::write(
        home.join("lib/sedona.properties"),
        format!("sedonadev.autodownload=true\nsedonadev.org=http://127.0.0.1:{}\n", port),
    )
    .unwrap();
    let env = Env::load(&home);
    run("http", iters() / 10, |rng, desc: &Desc| {
        let data = mutate(rng, &corpus);
        let url = mutate_str(rng, &strs(&["http://h:81/a/b?q", "http://h", "https://x", "http://:80/", "http://u@h:99999/"]));
        desc.set(format!("url {:?} response {}", url, hex(&data)));
        let _ = http::Url::parse(&url);
        *next_response.lock().unwrap() = data;
        match rng.below(3) {
            0 => drop(download::fetch_manifest_xml_in(&env, "sys-d3984c51")),
            1 => drop(download::fetch_par_in(&env, "acme-x")),
            _ => drop(download::fetch_string_in(&env, "/x")),
        }
    });
}

/// 17. Command lines (never with an existing file, so nothing is uploaded or installed).
#[test]
fn fuzz_command_lines() {
    let vocab = [
        "-list", "-install", "-extract", "-par", "-id", "-out", "-?", "-help", "-u", "-v", "-p", "-x", "", "-", "acme",
        "acme-jace-1.0", "/nonexistent/sedona-fuzz/x.par", "/nonexistent/sedona-fuzz/out", "http://127.0.0.1:9/u", "=",
    ];
    run("command_lines", iters() / 4, |rng, desc: &Desc| {
        let args: Vec<String> = (0..rng.below(7)).map(|_| rng.pick(&vocab).to_string()).collect();
        desc.set(format!("{:?}", args));
        let _ = PlatformDb::main(&args);
        let _ = upload::main(&args);
    });
}
