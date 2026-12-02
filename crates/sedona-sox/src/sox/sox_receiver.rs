//! Port of `sedona.sox.SoxReceiver`.  Owner: track (c).
//!
//! A `std::thread` named "SoxReceiver" that pulls messages off the session
//! (`exchange.receive(1000)`) until the exchange is closed, and routes them: events
//! (`'e'`) to `client.apply_to_cache`, file chunks (`'k'`) and closes (`'z'`) to the active
//! `FileTransfer`, everything else to `exchange.receive_response`.  Errors are printed
//! unless the exchange is closing or closed.  Java stops it with `interrupt()`; here `kill`
//! sets a flag the loop checks after each (at most 1 s) receive.

use super::msg::{jchar, rd};
use super::sox_client::lock;
use super::{ISoxComm, Msg, SoxExchange};
use crate::error::{Error, Result};
use sedona::util::java::int_to_hex_string;
use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;

/// See the module documentation.
#[derive(Debug)]
pub(crate) struct SoxReceiver {
    pub(crate) killed: Arc<AtomicBool>,
    /// The thread (detached: `kill` does not join, see the module documentation).
    #[allow(dead_code)]
    pub(crate) handle: Option<JoinHandle<()>>,
}

impl SoxReceiver {
    /// Create and start the receiver thread for the exchange.
    pub(crate) fn start(exchange: Arc<SoxExchange>) -> SoxReceiver {
        let killed = Arc::new(AtomicBool::new(false));
        let k = killed.clone();
        let handle = std::thread::Builder::new()
            .name("SoxReceiver".to_string())
            .spawn(move || SoxReceiver::run(exchange, k))
            .ok();
        SoxReceiver { killed, handle }
    }

    /// `kill()` (the original's `interrupt()`): ask the thread to stop; does not join.
    pub(crate) fn kill(&self) {
        self.killed.store(true, Ordering::SeqCst);
    }

    /// The thread body.  `catch (Exception e)`: an exception is printed (unless closing)
    /// and the loop goes on; a `java.lang.Error` (see [`Error::is_jvm_error`]) is not
    /// caught by the original, so it ends the thread with the JVM's uncaught-exception line.
    /// A panic (a bug, or user code reached from here) is reported by the panic hook and the
    /// loop goes on, so later requests still get their responses.
    fn run(exchange: Arc<SoxExchange>, killed: Arc<AtomicBool>) {
        while !exchange.is_closed() && !killed.load(Ordering::SeqCst) {
            let r = panic::catch_unwind(AssertUnwindSafe(|| {
                // check for pending message
                exchange.receive(1000).and_then(|msg| match msg {
                    // dispatch received message
                    Some(msg) => SoxReceiver::dispatch(&exchange, msg),
                    None => Ok(()),
                })
            }));
            match r {
                Ok(Ok(())) | Err(_) => {}
                Ok(Err(e)) if e.is_jvm_error() => {
                    jeprintln!("Exception in thread \"SoxReceiver\" {}", e.to_java_string());
                    return;
                }
                Ok(Err(e)) => {
                    if !exchange.closing.load(Ordering::SeqCst) && !exchange.is_closed() {
                        e.print_stack_trace();
                    }
                }
            }
        }
    }

    pub(crate) fn dispatch(exchange: &SoxExchange, msg: Msg) -> Result<()> {
        let cmd = msg.command()?;
        if cmd == 'e' as i32 {
            SoxReceiver::dispatch_event(exchange, msg)?;
        } else if cmd == 'k' as i32 || cmd == 'z' as i32 {
            let ft = lock(&exchange.file_transfer).clone();
            let ft = ft.ok_or_else(|| {
                let m = if cmd == 'k' as i32 { "receiveChunk(sedona.sox.Msg)" } else { "receiveClose(sedona.sox.Msg)" };
                Error::null_pointer(format!(
                    "Cannot invoke \"sedona.sox.FileTransfer.{}\" because \"this.exchange.fileTransfer\" is null",
                    m
                ))
            })?;
            if cmd == 'k' as i32 {
                ft.receive_chunk(Some(msg));
            } else {
                ft.receive_close(msg);
            }
        } else {
            exchange.receive_response(msg);
        }
        Ok(())
    }

    /// Parse the event and apply it; exceptions print
    /// `ERROR: dispatching event cmd=e 0x65` and the exception.  A `java.lang.Error`
    /// (`catch (Exception e)` does not catch it) is returned to `run`.
    fn dispatch_event(exchange: &SoxExchange, msg: Msg) -> Result<()> {
        let mut msg = msg;
        let mut cmd = '?' as i32;
        let r: Result<()> = (|| {
            // parse event into Component
            cmd = rd(msg.read_u1())?;
            rd(msg.read_u1())?; // replyNum

            // apply the event
            let client = exchange.client_handle().ok_or_else(|| {
                Error::null_pointer("Cannot invoke \"sedona.sox.SoxClient.applyToCache(sedona.sox.Msg)\" because \"this.exchange.client\" is null")
            })?;
            client.apply_to_cache(&mut msg)
        })();
        match r {
            Err(e) if e.is_jvm_error() => return Err(e),
            Err(e) => {
                jprintln!("ERROR: dispatching event cmd={} 0x{}", jchar(cmd), int_to_hex_string(cmd));
                e.print_stack_trace();
            }
            Ok(()) => {}
        }
        Ok(())
    }
}
