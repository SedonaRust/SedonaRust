//
// Copyright (c) 2009 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   16 Jun 09  Brian Frank  Creation
//

//! Port of `sedonacert.Main`: the command line entry point for the Sedona certification
//! test harness.

use crate::runner::Runner;
use crate::throwable::Throwable;
use std::io::Write;
use std::panic::{catch_unwind, AssertUnwindSafe};

pub fn usage() {
    println("usage:");
    println("  sedonacert [options] <host[:port]> <user> <pass>");
    println("options:");
    println("  -ver         print version info and exit");
    println("  -? -help     print this usage synopsis");
}

pub fn println(msg: &str) {
    write_out(None, &format!("{}\n", msg));
}

/// `out.print(text)` on a `java.io.PrintStream`: `out` is a log's output (`None` is
/// `System.out`).  Like `PrintStream` (and `sedona::util::Log`), write errors are
/// swallowed: a closed pipe must not abort the harness (`println!` would panic).
pub fn write_out(out: Option<&std::sync::Mutex<Box<dyn Write + Send>>>, text: &str) {
    match out {
        None => {
            let stdout = std::io::stdout();
            let mut lock = stdout.lock();
            let _ = lock.write_all(text.as_bytes());
            let _ = lock.flush();
        }
        Some(out) => {
            if let Ok(mut w) = out.lock() {
                let _ = w.write_all(text.as_bytes());
                let _ = w.flush();
            }
        }
    }
}

/// `System.err.print(text)`: write errors are swallowed, as by `PrintStream`.
pub fn write_err(text: &str) {
    let stderr = std::io::stderr();
    let mut lock = stderr.lock();
    let _ = lock.write_all(text.as_bytes());
    let _ = lock.flush();
}

pub fn do_main(args: &[String]) -> i32 {
    // check vm version: Env.checkJavaVersion() has no counterpart

    // no args
    if args.is_empty() {
        usage();
        return 1;
    }

    // process args
    let mut runner = Runner::new();
    for arg in args {
        if arg == "-?" || arg == "-help" {
            usage();
            return 1;
        } else if arg == "-ver" {
            // Env.printVersion, through the error-swallowing writer
            write_out(None, &sedona::env::Env::global().version_text("Sedona Certification Test Harness"));
            return 1;
        } else if arg.starts_with('-') {
            println(&format!("WARNING: unknown option '{}'", arg));
        } else if runner.host.is_none() {
            runner.host = Some(arg.clone());
            runner.port = 1876;
            if let Some(colon) = arg.find(':') {
                match parse_host_port(arg, colon) {
                    Some((host, port)) => {
                        runner.host = Some(host);
                        runner.port = port;
                    }
                    None => {
                        println(&format!("ERROR: invalid host parameter: {}", arg));
                        usage();
                        return 1;
                    }
                }
            }
        } else if runner.username.is_none() {
            runner.username = Some(arg.clone());
        } else if runner.password.is_none() {
            runner.password = Some(arg.clone());
        }
    }

    // ensure we got enough args
    if runner.password.is_none() {
        println("WARNING: not enough arguments");
        usage();
        return 1;
    }

    // execute; catch (Exception e): a panic of the port is caught too
    let r = match catch_unwind(AssertUnwindSafe(|| runner.run())) {
        Ok(r) => r,
        Err(p) => Err(Throwable::from_panic(p)),
    };
    match r {
        Ok(r) => r,
        Err(e) => {
            println("ERROR: Cannot run test harness");
            e.print_stack_trace();
            1
        }
    }
}

/// `host:port` split at the first colon, the port parsed by `Integer.parseInt`; `None` is
/// the original's `catch (Exception e)` (a colon first or last, or a bad port).
fn parse_host_port(arg: &str, colon: usize) -> Option<(String, i32)> {
    if colon == 0 || colon == arg.len() - 1 {
        return None;
    }
    let port = sedona::util::java::parse_int(&arg[colon + 1..]).ok()?;
    Some((arg[..colon].to_string(), port))
}

pub fn main(args: &[String]) -> ! {
    let r = do_main(args);
    std::process::exit(r);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_port() {
        assert_eq!(parse_host_port("h:1", 1), Some(("h".to_string(), 1)));
        assert_eq!(parse_host_port("h:+80", 1), Some(("h".to_string(), 80)));
        assert_eq!(parse_host_port("h:-5", 1), Some(("h".to_string(), -5)));
        assert_eq!(parse_host_port(":1", 0), None);
        assert_eq!(parse_host_port("h:", 1), None);
        assert_eq!(parse_host_port("h:1:2", 1), None);
        assert_eq!(parse_host_port("h:2147483648", 1), None);
        assert_eq!(parse_host_port("h:x", 1), None);
    }
}
