//! Port of `sedona.sox.FileTransfer`.  Owner: track (c).
//!
//! One object per `getFile` / `putFile`, shared (`Arc`) between the caller's thread and the
//! `SoxReceiver` thread, which delivers chunks (`receive_chunk`) and the put close
//! (`receive_close`).  The Java `lock` object (with `wait(1000)` / `notifyAll`) and the
//! unsynchronized `chunkQueue` become one `Mutex<FileTransferState>` + `Condvar`.  The
//! mutex is not held across `comm.request` / `comm.send` (a full DASP send window blocks
//! the sender until acks arrive).
//!
//! The request headers are written in `Properties` iteration order (that order is on the
//! wire, see [`crate::java::JavaProperties`]).

use super::msg::{jchar, rd};
use super::{ISoxComm, Msg, SoxFile, TransferListener};
use crate::error::{Error, Result};
use crate::java::JavaProperties;
use sedona::util::java::parse_int;
use sedona::util::Exception;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

/// FileTransfer manages file get/puts
pub struct FileTransfer {
    pub(crate) comm: Arc<dyn ISoxComm>,
    /// progress callback
    pub(crate) listener: Option<Arc<dyn TransferListener>>,
    /// filename to read/write
    pub(crate) uri: String,
    /// starting time
    pub(crate) start_ticks: i64,
    pub(crate) state: Mutex<FileTransferState>,
    /// `lock.wait` / `lock.notifyAll`
    pub(crate) lock: Condvar,
    pub(crate) opened: AtomicBool,
}

/// The fields the Java object shares between the two threads.
pub(crate) struct FileTransferState {
    /// local representation of file to read/write
    pub(crate) file: Box<dyn SoxFile>,
    /// "g" for get and "p" for put
    pub(crate) method: String,
    /// number of bytes in file
    pub(crate) file_size: i32,
    /// byte offset into file for reading/writing (parsed but never used, as in the original)
    #[allow(dead_code)]
    pub(crate) offset: i32,
    /// number of bytes in chunk (last may be smaller)
    pub(crate) chunk_size: i32,
    /// number of chunks expected to be transfered
    pub(crate) num_chunks: i32,
    /// number of chunks transfers so far
    pub(crate) transfered_chunks: i32,
    /// client specified request headers
    pub(crate) req_headers: JavaProperties,
    /// server specified response headers
    pub(crate) res_headers: Option<JavaProperties>,
    /// last chunk received (get only)
    pub(crate) last_receive_ticks: i64,
    /// have we received closed command (put only)
    pub(crate) close_received: bool,
    pub(crate) chunk_queue: VecDeque<Msg>,
}

fn st_lock(m: &Mutex<FileTransferState>) -> MutexGuard<'_, FileTransferState> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// `comm.session()` or the original's NPE.
fn session_npe() -> Error {
    Error::null_pointer("Cannot invoke \"sedona.dasp.DaspSession.idealMax()\" because the return value of \"sedona.sox.ISoxComm.session()\" is null")
}

/// `a / b` and `a % b` on Java ints.
fn div(a: i32, b: i32) -> Result<i32> {
    if b == 0 {
        return Err(Error::Java(Exception::new("java.lang.ArithmeticException", "/ by zero")));
    }
    Ok(a.wrapping_div(b))
}

fn rem(a: i32, b: i32) -> Result<i32> {
    if b == 0 {
        return Err(Error::Java(Exception::new("java.lang.ArithmeticException", "/ by zero")));
    }
    Ok(a.wrapping_rem(b))
}

impl FileTransfer {
    /// The default chunk size is `comm.session().idealMax() - 18` (a closed session is the
    /// original's `NullPointerException`); `offset` / `chunkSize` headers must be ints
    /// (`NumberFormatException`).
    pub fn new(
        comm: Arc<dyn ISoxComm>,
        uri: &str,
        file: Box<dyn SoxFile>,
        req_headers: Option<JavaProperties>,
        listener: Option<Arc<dyn TransferListener>>,
    ) -> Result<FileTransfer> {
        let req_headers = req_headers.unwrap_or_default();

        // default chunk size leaves 17 bytes of header within the ideal packet size:
        //   5 bytes dasp header
        //   3 bytes ack header field
        //   3 bytes ackMore with 1 byte
        //   1 byte sox cmd
        //   1 byte replyNum
        //   2 bytes chunkNum
        //   2 bytes chunkSize
        // Also see SoxCommands.sedona (openFileReq)
        let default_chunk_size = comm.session().ok_or_else(session_npe)?.ideal_max() - 18;

        let offset = FileTransfer::geti(&req_headers, "offset", 0)?;
        let chunk_size = FileTransfer::geti(&req_headers, "chunkSize", default_chunk_size)?;
        Ok(FileTransfer {
            comm,
            listener,
            uri: uri.to_string(),
            start_ticks: sedona::env::ticks(),
            state: Mutex::new(FileTransferState {
                file,
                method: String::new(),
                file_size: 0,
                offset,
                chunk_size,
                num_chunks: 0,
                transfered_chunks: 0,
                req_headers,
                res_headers: None,
                last_receive_ticks: 0,
                close_received: false,
                chunk_queue: VecDeque::new(),
            }),
            lock: Condvar::new(),
            opened: AtomicBool::new(false),
        })
    }

    /// The response headers (the original returns the field, `null` if never set).
    fn res_headers(&self) -> Result<JavaProperties> {
        st_lock(&self.state)
            .res_headers
            .clone()
            .ok_or_else(|| Error::null_pointer("resHeaders"))
    }

    ////// get //////

    /// Run a get: open the file for writing, transfer, close it.
    pub fn get_file(&self) -> Result<JavaProperties> {
        st_lock(&self.state).file.open("w")?;
        let r = self.do_get_file().and_then(|_| self.res_headers());
        st_lock(&self.state).file.close();
        r
    }

    fn do_get_file(&self) -> Result<()> {
        // start a "get" transaction
        {
            let mut st = st_lock(&self.state);
            st.method = "g".to_string();
            st.file_size = FileTransfer::geti(&st.req_headers, "fileSize", 0)?;
        }
        self.start()?;

        // wait until we've received the entire file
        let mut st = st_lock(&self.state);
        st.last_receive_ticks = sedona::env::ticks();

        // force a flush of all queued chunks
        let flushed = self.opened.load(Ordering::SeqCst) && self.drain_chunks(&mut st);
        drop(st);
        if flushed {
            self.progress();
        }
        let mut st = st_lock(&self.state);
        while st.transfered_chunks < st.num_chunks {
            // sanity check
            let session = match self.comm.session() {
                None => return Err(Error::io("file transfer session disconnected")),
                Some(s) => s,
            };
            if sedona::env::ticks() - st.last_receive_ticks > session.receive_timeout() {
                return Err(Error::io("file transfer timed out"));
            }

            // wait to receive chunks
            st = self.lock.wait_timeout(st, Duration::from_millis(1000)).unwrap_or_else(|e| e.into_inner()).0;
        }
        drop(st);

        // send close message to free transfer
        let req = Msg::prepare_request('z' as i32);
        let mut res = self.comm.request(req)?;
        res.check_response('Z' as i32)?;

        // update progress and report done
        self.progress();
        self.done()
    }

    /// A `'k'` chunk (or `None` to drain the queue once the transfer is open).  Errors are
    /// printed, as in Java.
    pub fn receive_chunk(&self, msg: Option<Msg>) {
        let mut st = st_lock(&self.state);
        if let Some(msg) = msg {
            st.chunk_queue.push_back(msg);
        }
        if !self.opened.load(Ordering::SeqCst) {
            return;
        }
        let ok = self.drain_chunks(&mut st);
        drop(st);

        // notify application
        if ok {
            self.progress();
        }
    }

    /// The body of `receiveChunk` inside `synchronized (lock)`: write the queued chunks,
    /// then notify the caller's thread.  Returns false where the original returns early
    /// (or prints an exception), skipping the progress callback.
    fn drain_chunks(&self, st: &mut FileTransferState) -> bool {
        let r: Result<bool> = (|| {
            while let Some(mut msg) = st.chunk_queue.pop_front() {
                let cmd = rd(msg.read_u1())?;
                let _reply_num = rd(msg.read_u1())?;
                let chunk_num = rd(msg.read_u2())?;
                let this_chunk_size = rd(msg.read_u2())?;
                st.last_receive_ticks = sedona::env::ticks();

                // sanity check - should never receive this if not 'k'
                if cmd != 'k' as i32 {
                    jprintln!("WARNING: This code is hosed up {}", jchar(cmd));
                    return Ok(false);
                }

                // check that my chunkNum is within expected range
                if chunk_num >= st.num_chunks {
                    jprintln!("WARNING: Received received out of range chunk {} >= {}", chunk_num, st.num_chunks);
                    return Ok(false);
                }

                // increment our transfer chunk count
                st.transfered_chunks += 1;

                // write this chunk to the file
                let pos = chunk_num.wrapping_mul(st.chunk_size);
                st.file.write(pos, &mut msg, this_chunk_size)?;
            }

            // notify the calling thread
            self.lock.notify_all();
            Ok(true)
        })();
        match r {
            Ok(b) => b,
            Err(e) => {
                e.print_stack_trace();
                false
            }
        }
    }

    ////// put //////

    /// Run a put: open the file for reading, transfer, close it.
    pub fn put_file(&self) -> Result<JavaProperties> {
        st_lock(&self.state).file.open("r")?;
        let r = self.do_put_file().and_then(|_| self.res_headers());
        st_lock(&self.state).file.close();
        r
    }

    fn do_put_file(&self) -> Result<()> {
        // start a "put" transaction
        {
            let mut st = st_lock(&self.state);
            st.method = "p".to_string();
            let size = st.file.size();
            st.file_size = FileTransfer::geti(&st.req_headers, "fileSize", size)?;
        }
        self.start()?;

        // start sending chunks - the send window will block us automatically to provide
        // flow control
        let num_chunks = st_lock(&self.state).num_chunks;
        let mut i = 0;
        while i < num_chunks || (i == 0 && num_chunks == 0) {
            self.send_chunk(i)?;
            st_lock(&self.state).transfered_chunks += 1;
            self.progress();
            i += 1;
        }

        // wait for close command
        let wait_start = sedona::env::ticks();
        let mut st = st_lock(&self.state);
        while !st.close_received {
            // sanity check
            let session = match self.comm.session() {
                None => return Err(Error::io("file transfer session disconnected")),
                Some(s) => s,
            };
            if sedona::env::ticks() - wait_start > session.receive_timeout() {
                return Err(Error::io("file transfer timed out waiting for put close"));
            }

            // wait to receive close message (the original's receiveClose does not notify:
            // this wakes up on the timeout)
            st = self.lock.wait_timeout(st, Duration::from_millis(1000)).unwrap_or_else(|e| e.into_inner()).0;
        }
        drop(st);

        // update progress and report done
        self.progress();
        self.done()
    }

    fn send_chunk(&self, chunk_num: i32) -> Result<()> {
        let req = {
            let mut st = st_lock(&self.state);

            // compute this specific chunk's size (in case we are processing the last
            // odd-sized chunk)
            let mut this_chunk_size = st.chunk_size;
            if chunk_num == st.num_chunks - 1 {
                let r = rem(st.file_size, st.chunk_size)?;
                if r > 0 {
                    this_chunk_size = r;
                } else if st.file_size == 0 {
                    this_chunk_size = 0;
                }
            }

            let mut req = Msg::prepare_request_reply('k' as i32, 0);
            req.u2(chunk_num);
            req.u2(this_chunk_size);
            let pos = chunk_num.wrapping_mul(st.chunk_size);
            st.file.read(pos, &mut req, this_chunk_size)?;
            req
        };
        self.comm.send(&req)
    }

    /// The `'z'` close of a put.
    pub fn receive_close(&self, msg: Msg) {
        let _ = msg;
        st_lock(&self.state).close_received = true;
    }

    ////// common //////

    /// Start the file transaction via the 'f' request and response.  This is common code
    /// for both gets and puts.
    fn start(&self) -> Result<()> {
        // build request
        let req = {
            let mut st = st_lock(&self.state);
            self.opened.store(false, Ordering::SeqCst);
            st.chunk_queue.clear();

            let mut req = Msg::prepare_request('f' as i32);
            req.str(&st.method)?;
            req.str(&self.uri)?;
            req.i4(st.file_size);
            req.u2(st.chunk_size);
            for (key, val) in st.req_headers.entries() {
                if key == "fileSize" {
                    continue;
                }
                req.str(&key)?;
                req.str(&val)?;
            }
            req.u1(0); // end of headers
            req
        };

        // send request
        let mut res = self.comm.request(req)?;

        // parse response
        res.check_response('F' as i32)?;
        let file_size = rd(res.read_i4())?;
        let chunk_size = rd(res.read_u2())?;
        let mut res_headers = JavaProperties::new();
        loop {
            let key = rd(res.read_str())?;
            if key.is_empty() {
                break;
            }
            let val = rd(res.read_str())?;
            res_headers.put(&key, &val);
        }
        res_headers.put("fileSize", &file_size.to_string());
        res_headers.put("chunkSize", &chunk_size.to_string());

        let mut st = st_lock(&self.state);
        st.file_size = file_size;
        st.chunk_size = chunk_size;
        st.res_headers = Some(res_headers);

        // compute how many chunks we're going to transfer, take into account last
        // remainder chunk
        st.num_chunks = div(file_size, chunk_size)?;
        if rem(file_size, chunk_size)? > 0 {
            st.num_chunks += 1;
        }

        // if the file size is zero, then send at least one chunk of zero bytes to keep the
        // server side simple
        if st.num_chunks == 0 && st.method == "p" {
            st.num_chunks = 1;
        }

        // initialize our transfer chunk count
        st.transfered_chunks = 0;
        self.opened.store(true, Ordering::SeqCst);
        Ok(())
    }

    ////// utils //////

    /// Get a header property as an int.
    pub(crate) fn geti(headers: &JavaProperties, key: &str, def: i32) -> Result<i32> {
        match headers.get_property(key) {
            None => Ok(def),
            Some(v) => Ok(parse_int(v)?),
        }
    }

    /// Get a header property as a boolean (unused in the original too).
    #[allow(dead_code)]
    pub(crate) fn getb(headers: &JavaProperties, key: &str, def: bool) -> bool {
        match headers.get_property(key) {
            None => def,
            Some(v) => v == "true",
        }
    }

    /// If we have a listener, fire a progress callback.
    fn progress(&self) {
        let listener = match &self.listener {
            None => return,
            Some(l) => l.clone(),
        };
        let (done, total) = {
            let st = st_lock(&self.state);
            (st.transfered_chunks.wrapping_mul(st.chunk_size), st.file_size)
        };
        // try { listener.progress(..) } catch (Throwable e) { e.printStackTrace(); }
        super::catch_throwable(|| listener.progress(done, total));
    }

    /// Called when transfer is complete (prints stats when `traceXferStats`).
    fn done(&self) -> Result<()> {
        let dur = sedona::env::ticks() - self.start_ticks;
        let client = self.comm.client().ok_or_else(|| {
            Error::null_pointer("Cannot read field \"traceXferStats\" because the return value of \"sedona.sox.ISoxComm.client()\" is null")
        })?;
        if !client.trace_xfer_stats.load(Ordering::SeqCst) {
            return Ok(());
        }
        let st = st_lock(&self.state);
        jprintln!();
        jprintln!("Done [{}]", self.uri);
        jprintln!("  duration:    {}ms", dur);
        jprintln!("  fileSize:    {} bytes", st.file_size);
        jprintln!("  chunkSize:   {} bytes", st.chunk_size);
        jprintln!("  numChunks:   {}", st.num_chunks);
        jprintln!();
        Ok(())
    }
}
