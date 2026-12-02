//! Port of `sedona.sox.Main`: the `soxclient` command line (`sedonac sedona.sox.Main ...`).
//! Owner: track (c).
//!
//! `main` catches connection/command failures like the original
//! (`Connection failed: <toString>` plus the stack trace on stderr) and always closes the
//! client; the DASP socket is left open, as in Java (the process exits anyway).

use super::{sox_file, SoxClient, TransferListener};
use crate::dasp::DaspSocket;
use crate::error::Result;
use crate::java::inet;
use sedona::util::java::parse_int;
use sedona::util::{file_util, text_util};
use std::io::Write;
use std::path::Path;

/// `main(String[] args)`
pub fn main(args: &[String]) -> Result<()> {
    if args.len() < 4 {
        usage();
        return Ok(());
    }
    let mut host = args[0].clone();
    let mut port = 1876;
    let user = &args[1];
    let pass = &args[2];
    let cmd = text_util::to_lower_case(&args[3]);
    let cmd_args = &args[4..];

    if let Some(colon) = host.find(':').filter(|&c| c > 0) {
        port = parse_int(&host[colon + 1..])?;
        host = host[..colon].to_string();
    }

    let sock = DaspSocket::open(-1, None, DaspSocket::SESSION_QUEUING)?;
    let c = SoxClient::new(sock, inet::get_by_name(&host)?, port, user, pass);
    let r = (|| -> Result<()> {
        println("Connecting...");
        c.connect()?;
        println("Connected.");
        command(&c, &cmd, cmd_args)?;
        Ok(())
    })();
    if let Err(e) = r {
        println(&format!("Connection failed: {}", e.to_java_string()));
        e.print_stack_trace();
    }
    c.close();
    Ok(())
}

fn println(s: &str) {
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    let _ = writeln!(out, "{}", s);
    let _ = out.flush();
}

/// Print the usage text.
pub fn usage() {
    println("");
    println("usage:");
    println("  soxclient <host>[:<port>] <user> <pass> <command>");
    println("commands:");
    println("  version     Print installed kit versions");
    println("  get <file>  Tranfer a file from the device");
    println("  put <file>  Tranfer a file to the device");
    println("");
}

/// Dispatch `version`, `get`, `put` (`Unknown command '<cmd>'` -> 1).
pub fn command(c: &SoxClient, cmd: &str, args: &[String]) -> Result<i32> {
    match cmd {
        "version" => version(c, args),
        "get" => get(c, args),
        "put" => put(c, args),
        _ => {
            println(&format!("Unknown command '{}'", cmd));
            Ok(1)
        }
    }
}

/// `version`: `c.readVersion().dump()`.
pub fn version(c: &SoxClient, args: &[String]) -> Result<i32> {
    let _ = args;
    c.read_version()?.dump();
    Ok(0)
}

/// `get <file>`: prints `TODO GET <file>` (not implemented in the original either).
pub fn get(c: &SoxClient, args: &[String]) -> Result<i32> {
    let _ = c;
    if args.is_empty() {
        usage();
        return Ok(1);
    }
    println(&format!("TODO GET {}", args[0]));
    Ok(0)
}

/// `put <file>`
pub fn put(c: &SoxClient, args: &[String]) -> Result<i32> {
    if args.is_empty() {
        usage();
        return Ok(1);
    }
    // new File(args[0]): printed normalized; getName() is the part after the last '/'
    let path = file_util::normalize_str(&args[0]);
    let f = Path::new(&path);
    if !f.exists() {
        println(&format!("File does not exist: {}", path));
        return Ok(1);
    }
    println(&format!("Put {}...", path));
    c.put_file(java_file_name(&path), sox_file::make(f), None, None)?;
    println("Complete.");
    Ok(0)
}

/// `java.io.File.getName()` of a normalized path: everything after the last separator
/// (`".."` for `x/..`, `""` for `/`).
fn java_file_name(path: &str) -> &str {
    &path[path.rfind('/').map(|i| i + 1).unwrap_or(0)..]
}

/// `Main.Progress`: `  <percent>% [<transfered> of <total>]`.
#[derive(Debug, Default)]
pub struct Progress;

impl TransferListener for Progress {
    fn progress(&self, transfered: i32, total: i32) {
        let percent = transfered as f64 / total as f64 * 100.0;
        println(&format!("  {}% [{} of {}]", percent as i32, transfered, total));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn java_file_name_like_get_name() {
        assert_eq!(java_file_name(&file_util::normalize_str("dir//up.txt")), "up.txt");
        assert_eq!(java_file_name(&file_util::normalize_str("x/..")), "..");
        assert_eq!(java_file_name(&file_util::normalize_str("a/b/")), "b");
        assert_eq!(java_file_name(&file_util::normalize_str("up.txt")), "up.txt");
        assert_eq!(java_file_name(&file_util::normalize_str("/")), "");
        assert_eq!(file_util::normalize_str("dir//up.txt"), "dir/up.txt");
    }
}
