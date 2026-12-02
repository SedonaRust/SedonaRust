//! Port of `sedona.sox.SoxExchange`.  Owner: track (c).
//!
//! Handled as `Arc<SoxExchange>` (`SoxClient.comm`, the `SoxReceiver` thread and an active
//! `FileTransfer` share it); made with `Arc::new_cyclic` so `get_file` / `put_file` can hand
//! a `FileTransfer` an `Arc<dyn ISoxComm>` of itself.
//!
//! # Locks (see `DESIGN.md` §4.3)
//!
//! * The Java object monitor is `monitor`, a [`ReentrantMonitor`] with `wait`/`notify`.  It
//!   is entered by the `synchronized` `connect`, `getFile`, `putFile`, `renameFile`, by the
//!   request batch in `request` (which waits on it with `wait(500)`, releasing every hold)
//!   and by `receive(Msg)` (which `notify`s).  As in Java a get keeps the monitor while it
//!   waits for chunks (on `FileTransfer`'s own lock), so a response-type datagram arriving
//!   then blocks the receiver thread until the transfer ends; and a waiting `request`
//!   releases it, so a second concurrent `request` can overwrite the batch (`SoxClient`'s
//!   monitor normally prevents it).
//! * `batch` is the data (`requests` / `responses`), a mutex held only for the access.
//! * `volatile closing` — an atomic.

use super::{FileTransfer, ISoxComm, Msg, SoxClient, SoxComponent, SoxFile, TransferListener};
use super::sox_client::SoxClientShared;
use super::sox_receiver::SoxReceiver;
use crate::dasp::{DaspOptions, DaspSession, DaspSessionListener, DaspSocket};
use super::msg::jchar;
use super::sox_client::lock;
use crate::error::{Error, Result};
use crate::java::{JavaProperties, ReentrantMonitor};
use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

/// SoxExchange manages the connection requests and responses.
pub struct SoxExchange {
    pub(crate) self_ref: Weak<SoxExchange>,
    /// parent client
    pub(crate) client: Weak<SoxClientShared>,
    pub socket: Arc<DaspSocket>,
    pub addr: IpAddr,
    pub port: i32,
    pub username: String,
    pub(crate) password: String,

    pub(crate) batch: Mutex<Batch>,
    /// The Java monitor of the exchange (see the module documentation).
    pub(crate) monitor: ReentrantMonitor,
    pub(crate) session: Mutex<Option<Arc<DaspSession>>>,
    /// `"never opened"` until the first connect.
    pub(crate) close_cause: Mutex<String>,
    pub(crate) receiver: Mutex<Option<SoxReceiver>>,
    pub(crate) file_transfer: Mutex<Option<Arc<FileTransfer>>>,
    pub(crate) closing: AtomicBool,
}

/// The current batch of requests and responses.
#[derive(Debug, Default)]
pub(crate) struct Batch {
    /// The command byte of each request (`requests[i].bytes[0]`); `None` when idle.
    pub(crate) requests: Option<Vec<i32>>,
    pub(crate) responses: Option<Vec<Option<Msg>>>,
}

/// The `DaspSession.Listener` installed by `connect`: records the close cause and closes
/// the exchange unless it is already closing.
pub(crate) struct ExchangeSessionListener {
    pub(crate) exchange: Weak<SoxExchange>,
}

impl DaspSessionListener for ExchangeSessionListener {
    fn dasp_session_closed(&self, s: &DaspSession) {
        if let Some(ex) = self.exchange.upgrade() {
            *lock(&ex.close_cause) = s.close_cause();
            if !ex.closing.load(Ordering::SeqCst) {
                ex.close();
            }
        }
    }
}

impl SoxExchange {
    /// Create dispatcher for use by specified client.
    pub(crate) fn new(client: &SoxClient) -> Arc<SoxExchange> {
        Arc::new_cyclic(|me| SoxExchange {
            self_ref: me.clone(),
            client: Arc::downgrade(&client.0),
            socket: client.socket.clone(),
            addr: client.addr,
            port: client.port,
            username: client.username.clone(),
            password: client.password.clone(),
            batch: Mutex::new(Batch::default()),
            monitor: ReentrantMonitor::new(),
            session: Mutex::new(None),
            close_cause: Mutex::new("never opened".to_string()),
            receiver: Mutex::new(None),
            file_transfer: Mutex::new(None),
            closing: AtomicBool::new(false),
        })
    }

    /// Convenience for `connect(None)`.
    pub fn connect0(&self) -> Result<()> {
        let _g = self.monitor.lock();
        self.connect(None)
    }

    /// Rename a file on the remote device.
    pub fn rename_file(&self, from: &str, to: &str) -> Result<()> {
        let _g = self.monitor.lock();

        // build request
        let mut req = Msg::prepare_request('b' as i32);
        req.str(from)?;
        req.str(to)?;

        // send request
        let mut res = self.request(req)?;

        // parse response
        res.check_response('B' as i32)
    }

    /// Break a big request into 255 request chunks since we only have a one byte reply
    /// number.
    fn chunk_requests(&self, req: Vec<Msg>) -> Result<Vec<Msg>> {
        let total = req.len();
        let mut res = Vec::with_capacity(total);
        let mut req = req.into_iter();
        while res.len() < total {
            let chunk: Vec<Msg> = req.by_ref().take(0xff.min(total - res.len())).collect();
            res.extend(self.requests(chunk)?);
        }
        Ok(res)
    }

    /// `receive(Msg)`: a response arrived (on the `SoxReceiver` thread).  A response whose
    /// command does not match its request is `SoxException("Invalid response code ..")`,
    /// printed, and closes the exchange.
    pub(crate) fn receive_response(&self, msg: Msg) {
        let r: Result<()> = (|| {
            let g = self.monitor.lock();
            let mut b = lock(&self.batch);

            // parse command and reply number
            let cmd = msg.command()?;
            let index = (msg.reply_num()? & 0xff) as usize;

            // check if replyNum is inside my current window
            let req_cmd = match (&b.requests, &b.responses) {
                (Some(reqs), Some(_)) if index < reqs.len() => reqs[index],
                _ => return Ok(()),
            };

            // verify response command code (capital of req command)
            if cmd != '!' as i32 && cmd != (req_cmd & !0x20) {
                return Err(Error::sox(format!("Invalid response code {} for {}", cmd, req_cmd)));
            }

            // store response and notify requestor thread
            if let Some(res) = b.responses.as_mut() {
                res[index] = Some(msg);
            }
            drop(b);
            self.monitor.notify(&g);
            Ok(())
        })();
        if let Err(e) = r {
            e.print_stack_trace();
            self.close();
        }
    }

    /// `receive(long timeout)`: the next datagram from the session as a `Msg` (traces
    /// `<-- [recv] ..` when `client.traceMsg`).
    pub(crate) fn receive(&self, timeout: i64) -> Result<Option<Msg>> {
        let session = lock(&self.session).clone().ok_or_else(|| {
            Error::null_pointer("Cannot invoke \"sedona.dasp.DaspSession.receive(long)\" because \"this.session\" is null")
        })?;
        let rec = match session.receive(timeout)? {
            None => return Ok(None),
            Some(rec) => rec,
        };
        let msg = Msg::from_bytes(rec.payload().to_vec());
        if self.trace_msg()? {
            let (cmd, reply_num) = (msg.command()?, msg.reply_num()?);
            jprintln!("<-- [recv] {} replyNum={}", jchar(cmd), reply_num);
        }
        Ok(Some(msg))
    }

    /// `client.traceMsg` (the client gone is the original's NPE).
    fn trace_msg(&self) -> Result<bool> {
        match self.client.upgrade() {
            Some(c) => Ok(c.trace_msg.load(Ordering::SeqCst)),
            None => Err(Error::null_pointer("Cannot read field \"traceMsg\" because \"this.client\" is null")),
        }
    }

    /// `SoxException("SoxClient closed: " + closeCause)` when closed.
    pub(crate) fn check_open(&self) -> Result<()> {
        if self.is_closed() {
            return Err(Error::sox(format!("SoxClient closed: {}", lock(&self.close_cause))));
        }
        Ok(())
    }

    /// `client()` as the strong handle, if the client still exists.
    pub(crate) fn client_handle(&self) -> Option<SoxClient> {
        self.client.upgrade().map(SoxClient)
    }

    fn self_arc(&self) -> Result<Arc<SoxExchange>> {
        self.self_ref.upgrade().ok_or_else(|| Error::null_pointer("exchange"))
    }
}

impl ISoxComm for SoxExchange {
    fn send(&self, buf: &Msg) -> Result<()> {
        self.check_open()?;
        if self.trace_msg()? {
            let (cmd, reply_num) = (buf.command()?, buf.reply_num()?);
            jprintln!("--> [send] {} replyNum={}", jchar(cmd), reply_num);
        }
        let session = lock(&self.session).clone().ok_or_else(|| {
            Error::null_pointer("Cannot invoke \"sedona.dasp.DaspSession.send(byte[], int, int)\" because \"this.session\" is null")
        })?;
        session.send_range(&buf.0.bytes, 0, buf.size)
    }

    fn request(&self, req: Msg) -> Result<Msg> {
        let mut res = self.requests(vec![req])?;
        Ok(res.swap_remove(0))
    }

    /// Send the specified batch of requests and wait until we receive a response for each
    /// one.  The reply numbers of all the requests will be automatically set.  The requests
    /// may be processed out of order on the other side.  More than 255 requests are sent
    /// in chunks.
    fn requests(&self, req: Vec<Msg>) -> Result<Vec<Msg>> {
        self.check_open()?;

        // if we have more than 255, break it up into chunks of 255
        if req.len() > 0xff {
            return self.chunk_requests(req);
        }

        let mut req = req;
        let g = self.monitor.lock();

        // assign reply numbers, all req/res messages look like:
        //   [0] u1 command
        //   [1] u1 replyNum
        for (i, r) in req.iter_mut().enumerate() {
            r.set_reply_num(i as i32)?;
        }

        // set req/res fields
        {
            let mut b = lock(&self.batch);
            b.requests = Some(req.iter().map(|r| r.command()).collect::<Result<Vec<i32>>>()?);
            b.responses = Some(vec![None; req.len()]);
        }

        // send them on their way; this call will block if we fill up our send window, but
        // that is ok because the SoxReceiver should still be pulling off the responses and
        // sticking them into our responses array
        for r in &req {
            self.send(r)?;
        }

        // wait until we receive all the responses or timeout
        loop {
            {
                let mut b = lock(&self.batch);

                // check if we've gotten all our responses
                let got_all = match &b.responses {
                    Some(res) => res.iter().all(|r| r.is_some()),
                    None => {
                        return Err(Error::null_pointer(
                            "Cannot read the array length because \"this.responses\" is null",
                        ))
                    }
                };

                // if we've gotten them all then we're done!
                if got_all {
                    let res = b.responses.take().unwrap_or_default();
                    b.requests = None;
                    return Ok(res.into_iter().flatten().collect());
                }
            }

            // wait a bit - dispatcher thread should wake us up
            self.monitor.wait_timeout(&g, Duration::from_millis(500));
            self.check_open()?;
        }
    }

    /// `SoxException("Already open!")` if open.  Starts the `SoxReceiver`.
    fn connect(&self, options: Option<&DaspOptions>) -> Result<()> {
        let _g = self.monitor.lock();

        // if already opened, raise exception
        if !self.is_closed() {
            return Err(Error::sox("Already open!"));
        }

        // open the dasp session
        let session = self.socket.connect_with(self.addr, self.port, &self.username, &self.password, options)?;
        *lock(&self.session) = Some(session.clone());
        *lock(&session.listener) = Some(Arc::new(ExchangeSessionListener { exchange: self.self_ref.clone() }));
        *lock(&self.close_cause) = "???".to_string();

        // launch receiver thread
        let receiver = SoxReceiver::start(self.self_arc()?);
        *lock(&self.receiver) = Some(receiver);
        Ok(())
    }

    fn client(&self) -> Option<SoxClient> {
        self.client_handle()
    }

    fn session(&self) -> Option<Arc<DaspSession>> {
        lock(&self.session).clone()
    }

    fn local_id(&self) -> i32 {
        lock(&self.session).as_ref().map(|s| s.id).unwrap_or(-1)
    }

    fn remote_id(&self) -> i32 {
        lock(&self.session).as_ref().map(|s| s.remote_id()).unwrap_or(-1)
    }

    /// Also records the session's close cause.
    fn is_closed(&self) -> bool {
        let s = match lock(&self.session).clone() {
            None => return true,
            Some(s) => s,
        };
        if s.is_closed() {
            *lock(&self.close_cause) = s.close_cause();
            return true;
        }
        false
    }

    /// Stop the receiver, close the session, reset the client's cache, `allTreeEvents` and
    /// util, close the client (re-entry is cut by `closing`) and notify its listeners.
    fn close(&self) {
        if self.closing.swap(true, Ordering::SeqCst) {
            return;
        }

        // shut down receiver
        if let Some(r) = lock(&self.receiver).take() {
            r.kill();
        }

        // close the dasp session
        let s = lock(&self.session).clone();
        if let Some(s) = s {
            s.close();
        }

        // null out cached state
        *lock(&self.session) = None;
        *lock(&self.receiver) = None;
        if let Some(client) = self.client_handle() {
            *lock(&client.cache) = vec![None; 1024];
            client.all_tree_events.store(false, Ordering::SeqCst);
            *lock(&client.util) = None;
            client.close();

            // notify listener if registered (try .. catch (Throwable e) printStackTrace)
            super::catch_throwable(|| client.closed());
        }

        // done closing
        self.closing.store(false, Ordering::SeqCst);
    }

    fn get_file(
        &self,
        uri: &str,
        file: Box<dyn SoxFile>,
        headers: Option<JavaProperties>,
        listener: Option<Arc<dyn TransferListener>>,
    ) -> Result<JavaProperties> {
        let _g = self.monitor.lock();
        let comm: Arc<dyn ISoxComm> = self.self_arc()?;
        let ft = Arc::new(FileTransfer::new(comm, uri, file, headers, listener)?);
        *lock(&self.file_transfer) = Some(ft.clone());
        let r = ft.get_file();
        *lock(&self.file_transfer) = None;
        r
    }

    fn put_file(
        &self,
        uri: &str,
        file: Box<dyn SoxFile>,
        headers: Option<JavaProperties>,
        listener: Option<Arc<dyn TransferListener>>,
    ) -> Result<JavaProperties> {
        let _g = self.monitor.lock();
        let comm: Arc<dyn ISoxComm> = self.self_arc()?;
        let ft = Arc::new(FileTransfer::new(comm, uri, file, headers, listener)?);
        *lock(&self.file_transfer) = Some(ft.clone());
        let r = ft.put_file();
        *lock(&self.file_transfer) = None;
        r
    }

    /// SoxExchange always returns false; this is only used for socket-queued connections.
    fn is_subscribed(&self, c: &SoxComponent) -> bool {
        let _ = c;
        false
    }
}
