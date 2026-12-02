//
// Copyright (c) 2009 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   16 Jun 09  Brian Frank  Creation
//

//! Port of `sedonacert.Runner`: the context for a run of certification tests.

use crate::bundle::AnyBundle;
use crate::test::{FAIL, NOTRUN, PASS};
use crate::throwable::{non_null, Result, Throwable};
use sedona::platform::{PlatformDb, PlatformManifest};
use sedona::util::{file_util, Abstime, Log};
use sedona::Schema;
use sedona_sox::dasp::dasp_socket::DaspSocket;
use sedona_sox::java::inet;
use sedona_sox::sox::{SoxClient, VersionInfo};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// Runner is used to provide context for a run of certification tests.
pub struct Runner {
    //////////////////////////////////////////////////////////////////////////
    // Test Configuration
    //////////////////////////////////////////////////////////////////////////
    /// Logging.
    pub log: Log,

    /// IP hostname to test against.
    pub host: Option<String>,

    /// Sox port to connect to.
    pub port: i32,

    /// Admin user name to use for sox authentication.
    pub username: Option<String>,

    /// Admin password to use for sox authentication.
    pub password: Option<String>,

    /// All the bundles to test.
    pub bundles: Vec<Box<dyn AnyBundle>>,

    /// Sox connection maintained during test run.
    pub sox: Option<SoxClient>,

    /// Schema of kits installed on device.
    pub schema: Option<Schema>,

    /// Version of kits installed on device.
    pub version: Option<Arc<VersionInfo>>,

    /// Platform manifest for svm running on the device.
    pub platform: Option<PlatformManifest>,

    /// Test scratch directory.
    pub test_dir: PathBuf,
}

impl Default for Runner {
    fn default() -> Self {
        Runner::new()
    }
}

impl Runner {
    pub fn new() -> Runner {
        Runner {
            log: Log::new("cert"),
            host: None,
            port: 1876,
            username: None,
            password: None,
            bundles: Vec::new(),
            sox: None,
            schema: None,
            version: None,
            platform: None,
            test_dir: PathBuf::new(),
        }
    }

    /// `runner.sox`, which must not be `null`.
    pub fn sox(&self) -> Result<SoxClient> {
        non_null(self.sox.clone())
    }

    /// `<receiver>.<method>(...)` on `runner.sox`: the `NullPointerException` of a `null`
    /// `sox` is the JDK 21 helpful one (`Cannot invoke "<method>" because "<receiver>" is
    /// null`).  `sox` is `null` after a failed `restart()` whose `connect()` could not even
    /// create a client (`DaspSocket.open` or `InetAddress.getByName` failed), and after
    /// `disconnect()`.
    pub fn sox_for(&self, method: &str, receiver: &str) -> Result<SoxClient> {
        self.sox.clone().ok_or_else(|| Throwable::npe_invoke(method, receiver))
    }

    //////////////////////////////////////////////////////////////////////////
    // Execution
    //////////////////////////////////////////////////////////////////////////

    /// Dump test report.
    pub fn run(&mut self) -> Result<i32> {
        if !self.init()? {
            return Ok(1);
        }
        if !self.connect()? {
            return Ok(1);
        }
        // the bundles are taken out while they run: their tests get the runner
        let mut bundles = std::mem::take(&mut self.bundles);
        for b in bundles.iter_mut() {
            self.log.info(&format!("---{}---", b.name()));
            for j in 0..b.tests().len() {
                let qname = b.tests()[j].qname.clone();
                self.log.info(&format!("{} ...", qname));
                // catch (Throwable e): a panic is caught too
                let r = match catch_unwind(AssertUnwindSafe(|| b.run_test(j, self))) {
                    Ok(r) => r,
                    Err(p) => Err(Throwable::from_panic(p)),
                };
                let t = &mut b.tests_mut()[j];
                match r {
                    Ok(()) => {
                        self.log.info(&format!("{}: pass [{} verifies]", t.qname, t.verifies));
                        t.status = PASS;
                    }
                    Err(e) => {
                        self.log.error_ex(&format!("{}: fail", t.qname), &e);
                        t.status = FAIL;
                        t.failure = Some(e);
                    }
                }
            }
        }
        self.bundles = bundles;
        self.disconnect()?;
        self.report()?;
        Ok(0)
    }

    /// Initialize the test environment and all test bundles.
    pub fn init(&mut self) -> Result<bool> {
        self.test_dir = PathBuf::from("sedona-cert");
        file_util::delete(&self.test_dir, Some(&self.log))?;
        file_util::mkdir(&self.test_dir, Some(&self.log))?;

        // set the test bundles to run
        self.bundles = vec![Box::new(crate::sox::sox::new()), Box::new(crate::prov::prov::new(self))];

        Ok(true)
    }

    /// Connect with sox and gather test meta-data.
    pub fn connect(&mut self) -> Result<bool> {
        let host = self.host.clone().unwrap_or_else(|| "null".to_string());
        let username = self.username.clone().unwrap_or_else(|| "null".to_string());
        let password = self.password.clone().unwrap_or_else(|| "null".to_string());
        self.log.info(&format!("Connecting to {}:{} as {}:{}...", host, self.port, username, password));
        // catch (Exception e): a panic of the port is caught too
        let r = catch_result(|| -> Result<()> {
            let sock = DaspSocket::open(-1, None, DaspSocket::SESSION_QUEUING)?;
            let addr = inet::get_by_name(self.host.as_deref().unwrap_or(""))?;
            let sox = SoxClient::new(sock, addr, self.port, &username, &password);
            self.sox = Some(sox.clone());
            sox.connect()?;
            self.schema = Some(sox.read_schema()?);
            self.version = Some(sox.read_version()?);
            self.log.info("Connected.");
            Ok(())
        });
        if let Err(e) = r {
            self.log.error_ex("Cannot connect via sox", &e);
            return Ok(false);
        }

        let platform_id = non_null(self.version.as_ref())?.platform_id.clone();
        self.platform = PlatformDb::db().load_exact(&platform_id)?;
        if self.platform.is_none() {
            self.log.error(&format!("{} is not in the platform database.", platform_id));
            return Ok(false);
        }

        Ok(true)
    }

    /// Connect from sox.
    pub fn disconnect(&mut self) -> Result<()> {
        self.sox_for("sedona.sox.SoxClient.close()", "this.sox")?.close();
        self.sox = None;
        self.log.info("Disconnected.");
        Ok(())
    }

    /// Restart the device.
    pub fn restart(&mut self) -> bool {
        // catch (Exception e): a panic of the port is caught too
        let r = catch_result(|| -> Result<bool> {
            let sox = self.sox_for("sedona.sox.SoxClient.loadApp()", "this.sox")?;
            let app = sox.load_app()?;
            let invoked = (|| -> Result<()> {
                self.log.info("restart");
                let app = non_null(app)?;
                let slot = non_null(app.type_().slot_named("restart"))?;
                match sox.invoke(&app, &slot, None) {
                    Ok(()) | Err(sedona_sox::Error::Sox(_)) => Ok(()), // catch (SoxException e) { }
                    Err(e) => Err(e.into()),
                }
            })();
            if let Err(e) = invoked {
                e.print_stack_trace(); // catch (Exception e) { e.printStackTrace(); }
            }
            self.disconnect()?;
            let mut attempts = 10;
            let sleep = 1000;
            while !self.connect()? {
                attempts -= 1;
                if attempts == 0 {
                    return Ok(false);
                }
                self.log.info(&format!("Try to connect again in {} ms...", sleep));
                std::thread::sleep(Duration::from_millis(sleep));
            }
            Ok(true)
        });
        match r {
            Ok(ok) => ok,
            Err(e) => {
                e.print_stack_trace();
                false
            }
        }
    }

    /// Dump test report.
    pub fn report(&self) -> Result<()> {
        let version = non_null(self.version.as_ref())?;

        let println = |line: &str| crate::cli::write_out(self.log.out.as_ref(), &format!("{}\n", line));

        // dump setup
        println("");
        println("===Setup===");
        println(&format!("date:           {}", Abstime::now()));
        println(&format!("platformId:     {}", version.platform_id));
        println(&format!("scodeFlags:     0x{:x}", version.scode_flags as u32));
        println(&format!("sedona.version: {}", sedona::env::version()));
        // no "java.version:" line: see the crate documentation

        // dump kits installed
        println("");
        println("===Kits Installed===");
        for k in &version.kits {
            println(&format!("{}", k));
        }

        // dump results
        println("");
        println("===Results===");
        let (mut total_not_run, mut total_pass, mut total_fail) = (0, 0, 0);
        for b in &self.bundles {
            println(&format!("---{}---", b.name()));
            for t in b.tests() {
                let status = match t.status {
                    NOTRUN => {
                        total_not_run += 1;
                        "not-run".to_string()
                    }
                    PASS => {
                        total_pass += 1;
                        format!("pass [{} verifies]", t.verifies)
                    }
                    FAIL => {
                        total_fail += 1;
                        "fail".to_string()
                    }
                    _ => return Err(Throwable::new("java.lang.IllegalStateException", None)),
                };
                println(&format!("{}: {}", t.qname, status));
            }
        }

        // dump results
        println("");
        println("===Summary===");
        println(&format!("Total Not-Run: {}", total_not_run));
        println(&format!("Total Passes:  {}", total_pass));
        println(&format!("Total Fail:    {}", total_fail));
        println("");
        println("**");
        println(&format!("** Certification {}", if total_fail > 0 { "Failed!" } else { "Passed!" }));
        println("**");
        Ok(())
    }
}

/// `try { body } catch (...)`: `body`'s result, a panic of the port (a bug: the original has
/// no such path) becoming the exception of [`Throwable::from_panic`].
fn catch_result<T>(body: impl FnOnce() -> Result<T>) -> Result<T> {
    match catch_unwind(AssertUnwindSafe(body)) {
        Ok(r) => r,
        Err(p) => Err(Throwable::from_panic(p)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sedona_sox::sox::VersionInfo;
    use std::io::Write;
    use std::sync::Mutex;

    /// A writer whose bytes the test can read back.
    #[derive(Clone, Default)]
    struct Shared(Arc<Mutex<Vec<u8>>>);

    impl Write for Shared {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// A closed pipe.
    struct Broken;

    impl Write for Broken {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::ErrorKind::BrokenPipe.into())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Err(std::io::ErrorKind::BrokenPipe.into())
        }
    }

    fn runner(out: Box<dyn Write + Send>) -> Runner {
        let mut r = Runner::new();
        r.log = Log::with_out("cert", out);
        r.version = Some(Arc::new(VersionInfo::new("plat-x", 0x1f, Vec::new())));
        r
    }

    #[test]
    fn report_goes_to_the_log_output() {
        let buf = Shared::default();
        runner(Box::new(buf.clone())).report().unwrap();
        let text = String::from_utf8(buf.0.lock().unwrap().clone()).unwrap();
        assert!(text.starts_with("\n===Setup===\ndate:           "), "{}", text);
        assert!(text.contains("\nplatformId:     plat-x\nscodeFlags:     0x1f\n"), "{}", text);
        assert!(text.ends_with("Total Fail:    0\n\n**\n** Certification Passed!\n**\n"), "{}", text);
    }

    #[test]
    fn report_swallows_write_errors() {
        // PrintStream swallows a closed pipe: no panic, no error
        runner(Box::new(Broken)).report().unwrap();
    }

    #[test]
    fn null_sox_messages() {
        let mut r = Runner::new();
        r.log = Log::with_out("cert", Box::new(Shared::default()));
        assert_eq!(
            r.disconnect().unwrap_err().to_java_string(),
            "java.lang.NullPointerException: Cannot invoke \"sedona.sox.SoxClient.close()\" because \"this.sox\" is null"
        );
        // printStackTrace, then false
        assert!(!r.restart());
    }

    #[test]
    fn catch_result_catches_panics() {
        let r: Result<()> = catch_result(|| panic!("boom"));
        assert_eq!(r.unwrap_err().to_java_string(), "java.lang.Error: boom");
        assert_eq!(catch_result(|| Ok(3)).unwrap(), 3);
    }
}
