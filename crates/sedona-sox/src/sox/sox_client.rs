//! Port of `sedona.sox.SoxClient`.  Owner: track (c).
//!
//! # Handle
//!
//! [`SoxClient`] is a cheap clonable handle (`Arc<SoxClientShared>`); clones are the same
//! client (`checkMine` compares with [`SoxClient::ptr_eq`]).  It derefs to
//! [`SoxClientShared`] for the Java public final fields (`client.username`, `client.port`).
//! Components refer back to it strongly (as in Java), the exchange weakly (the client holds
//! the exchange in `comm`); a cached component therefore keeps the client and its exchange
//! working after the last handle is dropped.
//!
//! # Locks (see `DESIGN.md` §4.2)
//!
//! * `lock` — the Java `synchronized` on the client, a [`ReentrantMonitor`] because the
//!   synchronized methods call each other and listeners may call back on the same thread.
//!   Every public method that is `synchronized` in Java enters it; `apply_to_cache`,
//!   `cache`, `close`, `session`, ... do not (the `SoxReceiver` thread applies events
//!   without it, exactly as in Java).
//! * `cache`, `util`, `comm`, `listeners` — data mutexes held only for the access itself.
//! * `subscribe_sync_lock` + `subscribe_sync_cond` — `subscribeSyncLock` with its
//!   `wait(250)` / `notifyAll`.
//!
//! Order: `lock` -> (`cache` | `util` | `comm` | `listeners` | a component's state); the
//! data mutexes never nest with each other.

use super::msg::{jchar, rd};
use super::sox_file::{self, SharedBuf};
use super::{ISoxComm, KitVersion, Msg, SoxComponent, SoxExchange, SoxFile, SoxUtil, TransferListener, VersionInfo};
use crate::dasp::{DaspOptions, DaspSession, DaspSocket};
use crate::error::{Error, Result};
use crate::java::{JavaProperties, ReentrantMonitor};
use sedona::component;
use sedona::constants::STR_ID;
use sedona::manifest::{manifest_zip_util, ManifestDb};
use sedona::util::Version;
use sedona::{Buf, Component, KitPart, Link, Schema, SchemaError, Slot, Type, Value};
use std::collections::HashSet;
use std::io::Write;
use std::net::IpAddr;
use std::ops::Deref;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, Weak};
use std::time::Duration;

/// `SoxClient.Listener`
pub trait SoxClientListener: Send + Sync {
    fn sox_client_closed(&self, client: &SoxClient);
}

/// SoxClient implements the client side functionality of Sox for a Java VM.
#[derive(Clone)]
pub struct SoxClient(pub(crate) Arc<SoxClientShared>);

/// How deep [`SoxClient::cache_remove`] walks before it reports the original's
/// `StackOverflowError`.  A real component tree is far shallower (the VM limits nesting
/// well below this); the bound only cuts a cycle reported by the device.  The JVM's own
/// limit depends on its stack size; this is in the same range as a default 512 KB stack.
pub(crate) const CACHE_REMOVE_MAX_DEPTH: usize = 10_000;

/// The state of a [`SoxClient`]; see the module documentation.
pub struct SoxClientShared {
    pub socket: Arc<DaspSocket>,
    pub addr: IpAddr,
    pub port: i32,
    pub username: String,
    pub(crate) password: String,
    /// dump sends/receives (`sox.traceMsg`)
    pub trace_msg: AtomicBool,
    /// dump stats when file transfer completes (`sox.xfer.traceStats`)
    pub trace_xfer_stats: AtomicBool,

    /// The Java `synchronized (this)` of the client.
    pub(crate) lock: ReentrantMonitor,
    pub(crate) listeners: Mutex<Vec<Arc<dyn SoxClientListener>>>,
    /// `synchronized (listeners)`: held by `add_listener`, `remove_listener` and across the
    /// callbacks of `closed` (reentrant, so a callback may add or remove listeners).
    pub(crate) listeners_monitor: ReentrantMonitor,
    pub(crate) all_tree_events: AtomicBool,
    /// `SoxComponent[] cache` (initially 1024 entries; grows to `max(len*2, id+32)`).
    pub(crate) cache: Mutex<Vec<Option<Arc<SoxComponent>>>>,
    pub(crate) comm: Mutex<Option<Arc<dyn ISoxComm>>>,
    /// `null` after the exchange closes (the original then NPEs in `readSchema`).
    pub(crate) util: Mutex<Option<SoxUtil>>,
    pub(crate) subscribe_sync_lock: Mutex<()>,
    pub(crate) subscribe_sync_cond: Condvar,
}

impl Deref for SoxClient {
    type Target = SoxClientShared;
    fn deref(&self) -> &SoxClientShared {
        &self.0
    }
}

/// Lock a data mutex (poisoning is ignored: a panicking listener must not wedge the client).
pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The original's `NullPointerException` from `util.x` once the exchange has closed.
fn util_npe() -> Error {
    Error::null_pointer("Cannot read field \"schema\" because \"this.util\" is null")
}

/// The Java class name of a value (`configValues[i].getClass().getName()`).
fn value_class_name(v: &Value) -> &'static str {
    match v {
        Value::Bool(_) => "sedona.Bool",
        Value::Byte(_) => "sedona.Byte",
        Value::Short(_) => "sedona.Short",
        Value::Int(_) => "sedona.Int",
        Value::Long(_) => "sedona.Long",
        Value::Float(_) => "sedona.Float",
        Value::Double(_) => "sedona.Double",
        Value::Buf(_) => "sedona.Buf",
        Value::Str(_) => "sedona.Str",
    }
}

/// `System.currentTimeMillis()`
fn current_time_millis() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

impl SoxClient {
    /// Constructor.
    pub fn new(socket: Arc<DaspSocket>, addr: IpAddr, port: i32, username: &str, password: &str) -> SoxClient {
        let shared = Arc::new_cyclic(|me: &Weak<SoxClientShared>| SoxClientShared {
            socket,
            addr,
            port,
            username: username.to_string(),
            password: password.to_string(),
            trace_msg: AtomicBool::new(false),
            trace_xfer_stats: AtomicBool::new(false),
            lock: ReentrantMonitor::new(),
            listeners: Mutex::new(Vec::new()),
            listeners_monitor: ReentrantMonitor::new(),
            all_tree_events: AtomicBool::new(false),
            cache: Mutex::new(vec![None; 1024]),
            comm: Mutex::new(None),
            util: Mutex::new(Some(SoxUtil::for_shared(me.clone()))),
            subscribe_sync_lock: Mutex::new(()),
            subscribe_sync_cond: Condvar::new(),
        });
        let c = SoxClient(shared);
        c.init_options();
        c
    }

    /// Same client (`==` on the Java objects).
    pub fn ptr_eq(&self, other: &SoxClient) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    /// Convenience access to my `SoxExchange`: a guaranteed non-null `ISoxComm`, created on
    /// first use.
    pub(crate) fn comm(&self) -> Arc<dyn ISoxComm> {
        let mut comm = lock(&self.comm);
        if comm.is_none() {
            let ex: Arc<dyn ISoxComm> = SoxExchange::new(self);
            *comm = Some(ex);
        }
        comm.as_ref().cloned().expect("comm set above")
    }

    pub fn set_comm(&self, c: Arc<dyn ISoxComm>) {
        *lock(&self.comm) = Some(c);
    }

    /// Convenience for `connect_with(None)`.
    pub fn connect(&self) -> Result<()> {
        let _g = self.lock.lock();
        self.comm().connect(None)
    }

    /// Connect to the remote sedona server using the parameters passed to the constructor.
    pub fn connect_with(&self, options: Option<&DaspOptions>) -> Result<()> {
        let _g = self.lock.lock();
        self.comm().connect(options)
    }

    /// Return the underlying DaspSession or `None` if closed.  The DaspSession should never
    /// be used directly for messaging.
    pub fn session(&self) -> Option<Arc<DaspSession>> {
        self.comm().session()
    }

    /// Return the local session id or -1 if closed.
    pub fn local_id(&self) -> i32 {
        self.comm().local_id()
    }

    /// Return the remote session id or -1 if closed.
    pub fn remote_id(&self) -> i32 {
        self.comm().remote_id()
    }

    /// Is this session currently closed.
    pub fn is_closed(&self) -> bool {
        self.comm().is_closed()
    }

    /// Close this session.
    pub fn close(&self) {
        self.comm().close()
    }

    ////// schema and version //////

    /// The current `util` (cloned out of its mutex) or the original's NPE.
    fn util(&self) -> Result<SoxUtil> {
        lock(&self.util).clone().ok_or_else(util_npe)
    }

    /// Read the schema version.  If we've already read it for this session then return the
    /// cached version.  Missing kit manifests are fetched from the device (`m:m.zip`, then
    /// `m:<part>.xml` each) and saved to the manifest db before loading again.
    pub fn read_schema(&self) -> Result<Schema> {
        let _g = self.lock.lock();

        // check cache
        if let Some(s) = self.util()?.schema {
            return Ok(s);
        }

        // build request
        let req = Msg::prepare_request('v' as i32);

        // send request
        let mut res = self.request(req)?;

        // parse response
        res.check_response('V' as i32)?;
        let num = rd(res.read_u1())?;
        let mut parts = Vec::with_capacity(num as usize);
        for _ in 0..num {
            let name = rd(res.read_str())?;
            let checksum = rd(res.read_i4())?;
            parts.push(KitPart::new(&name, checksum));
        }

        // load schema - right now if we can't resolve the schema against the local
        // manifest database, then you can't proceed
        let schema = self.load_schema(&mut parts)?;
        match lock(&self.util).as_mut() {
            Some(u) => u.schema = Some(schema.clone()),
            None => return Err(util_npe()),
        }
        Ok(schema)
    }

    fn load_schema(&self, parts: &mut [KitPart]) -> Result<Schema> {
        match Schema::load(parts) {
            Ok(s) => Ok(s),
            Err(SchemaError::MissingKitManifest(missing)) => {
                self.try_resolve_missing(&missing)?;
                Ok(Schema::load(parts)?)
            }
            Err(e) => Err(e.into()),
        }
    }

    fn try_resolve_missing(&self, missing: &[KitPart]) -> Result<()> {
        let mut resolved: Option<Vec<Option<sedona::manifest::KitManifest>>> = None;
        // first try single zip transfer
        let b: SharedBuf = Arc::new(Mutex::new(Buf::new()));
        if self.get_file("m:m.zip", sox_file::make_buf(b.clone()), None, None).is_ok() {
            let bytes = lock(&b).trim();
            resolved = Some(manifest_zip_util::extract(&bytes, missing));
        }

        let resolved = match resolved {
            Some(r) => r,
            None => {
                // now try one transfer per manifest
                let mut r = Vec::with_capacity(missing.len());
                for part in missing {
                    let b: SharedBuf = Arc::new(Mutex::new(Buf::new()));
                    let uri = format!("m:{}.xml", part);
                    match self.get_file(&uri, sox_file::make_buf(b.clone()), None, None) {
                        Ok(_) => {
                            let bytes = lock(&b).trim();
                            r.push(manifest_zip_util::extract_one(&bytes, part));
                        }
                        Err(_) => r.push(None),
                    }
                }
                r
            }
        };

        for km in resolved.iter().flatten() {
            ManifestDb::global().save(km);
        }
        Ok(())
    }

    /// Read the full set of version meta-data.  If we've already read it for this session
    /// then return the cached version.
    pub fn read_version(&self) -> Result<Arc<VersionInfo>> {
        let _g = self.lock.lock();

        // check cache
        if let Some(v) = self.util()?.version {
            return Ok(v);
        }

        // read schema
        let schema = self.read_schema()?;

        // build request
        let req = Msg::prepare_request('y' as i32);

        // send request
        let mut res = self.request(req)?;

        // parse response
        res.check_response('Y' as i32)?;
        let platform_id = rd(res.read_str())?;
        let scode_flags = rd(res.read_u1())?;
        let mut kits = Vec::with_capacity(schema.kit_count());
        for part in schema.kits() {
            let ver = Version::parse(&rd(res.read_str())?)?;
            kits.push(KitVersion::new(&part.name, part.checksum, ver));
        }
        // Java caches util.version before reading the props, so a response that ends
        // inside the props leaves the partial VersionInfo cached (later calls return it
        // without a request); a null util NPEs before the props are read.
        if lock(&self.util).is_none() {
            return Err(util_npe());
        }
        let mut info = VersionInfo::new(&platform_id, scode_flags, kits);
        let props: Result<()> = (|| {
            let prop_num = rd(res.read_u1())?;
            for _ in 0..prop_num {
                let k = rd(res.read_str())?;
                let v = rd(res.read_str())?;
                info.props.put(&k, &v);
            }
            Ok(())
        })();
        let info = Arc::new(info);
        match lock(&self.util).as_mut() {
            Some(u) => u.version = Some(info.clone()),
            None => return Err(util_npe()),
        }
        props?;
        Ok(info)
    }

    ////// properties //////

    /// Read a property.
    pub fn read_prop(&self, comp: &SoxComponent, slot: &Slot) -> Result<Value> {
        let _g = self.lock.lock();
        self.check_mine(comp)?;
        self.read_prop_id(comp.id(), slot)
    }

    /// Read a property using raw component id and slot.
    pub fn read_prop_id(&self, comp_id: i32, slot: &Slot) -> Result<Value> {
        let _g = self.lock.lock();

        // build request
        let mut req = Msg::prepare_request('r' as i32);
        req.u2(comp_id);
        req.u1(slot.id);

        // send request
        let mut res = self.request(req)?;

        // parse response
        res.check_response('R' as i32)?;
        rd(res.read_u2())?; // resCompId
        rd(res.read_u1())?; // resPropId
        let res_type_id = rd(res.read_u1())?;

        // return value
        let type_id = if slot.is_as_str() {
            STR_ID
        } else {
            Value::default_for_type(res_type_id)?;
            res_type_id
        };
        Ok(Value::decode_binary_as(type_id, &mut res)?)
    }

    ////// load //////

    /// Return the app root component.  Convenience for `load(0)`.
    pub fn load_app(&self) -> Result<Option<Arc<SoxComponent>>> {
        let _g = self.lock.lock();
        self.load(0)
    }

    /// Convenience for `load_many(&[id])` (`None` for a negative id).
    pub fn load(&self, id: i32) -> Result<Option<Arc<SoxComponent>>> {
        let _g = self.lock.lock();
        if id < 0 {
            return Ok(None);
        }
        if let Some(c) = self.cache(id) {
            return Ok(Some(c));
        }
        Ok(self.load_many(&[id])?.into_iter().next().flatten())
    }

    /// Convenience for `load_checked(ids, true)`.
    pub fn load_many(&self, ids: &[i32]) -> Result<Vec<Option<Arc<SoxComponent>>>> {
        let _g = self.lock.lock();
        self.load_checked(ids, true)
    }

    /// Load the component meta-data definitions of the specified ids.  If we've already
    /// loaded a given id return the cached SoxComponent, otherwise perform a network call
    /// to read it.  Note the SoxComponent only represents identity and tree structure, none
    /// of it's property values or links are fetched.  If checked is true and any ids fails
    /// then throw SoxException (`IllegalStateException(id)` for an id the device did not
    /// answer).  If checked is false then return `None` for that id.
    pub fn load_checked(&self, ids: &[i32], checked: bool) -> Result<Vec<Option<Arc<SoxComponent>>>> {
        let _g = self.lock.lock();
        self.read_schema()?;

        // check cache and if not found add to req accumulator
        let mut result: Vec<Option<Arc<SoxComponent>>> = Vec::with_capacity(ids.len());
        let mut reqs = Vec::new();
        for &id in ids {
            let c = self.cache(id);
            if c.is_none() {
                reqs.push(Msg::make_update_req(id, 't' as i32));
            }
            result.push(c);
        }

        // if reqs is empty then we found them all in the cache
        if reqs.is_empty() {
            return Ok(result);
        }

        // send requests
        let responses = self.requests(reqs)?;

        // parse responses and apply
        for mut res in responses {
            if !checked && res.is_error()? {
                continue;
            }
            res.check_response('C' as i32)?;
            self.apply_to_cache(&mut res)?;
        }

        // everything should be in app cache now
        for (i, &id) in ids.iter().enumerate() {
            result[i] = self.cache(id);
            if checked && result[i].is_none() {
                return Err(Error::illegal_state(id.to_string()));
            }
        }
        Ok(result)
    }

    ////// update //////

    /// Convenience for `update_many(&[comp], mask)`.  Return comp.
    pub fn update(&self, comp: &Arc<SoxComponent>, mask: i32) -> Result<Arc<SoxComponent>> {
        let _g = self.lock.lock();
        self.update_many(std::slice::from_ref(comp), mask)?;
        Ok(comp.clone())
    }

    /// Perform a series of requests to update the components with their current values.
    /// The mask specifies which information to synchronize (TREE, CONFIG, RUNTIME, LINKS).
    pub fn update_many(&self, comps: &[Arc<SoxComponent>], mask: i32) -> Result<()> {
        let _g = self.lock.lock();
        self.check_mine_all(comps)?;

        // build requests
        let mut reqs = Vec::new();
        for c in comps {
            let id = c.id;
            if (mask & SoxComponent::TREE) != 0 {
                reqs.push(Msg::make_update_req(id, 't' as i32));
            }
            if (mask & SoxComponent::CONFIG) != 0 {
                reqs.push(Msg::make_update_req(id, 'c' as i32));
            }
            if (mask & SoxComponent::RUNTIME) != 0 {
                reqs.push(Msg::make_update_req(id, 'r' as i32));
            }
            if (mask & SoxComponent::LINKS) != 0 {
                reqs.push(Msg::make_update_req(id, 'l' as i32));
            }
        }
        if reqs.is_empty() {
            return Ok(());
        }

        // send requests
        let responses = self.requests(reqs)?;

        // parse responses and apply
        for mut res in responses {
            res.check_response('C' as i32)?;
            self.apply_to_cache(&mut res)?;
        }
        Ok(())
    }

    ////// subscribe //////

    /// Subscribe to all tree events for entire remote Sedona VM.
    pub fn subscribe_to_all_tree_events(&self) -> Result<()> {
        let _g = self.lock.lock();

        // necessarily for pre batch-subscribe compatibility
        if self.get_sox_version().is_none() {
            self.request(Msg::make_subscribe_req(0, 'a' as i32))?;
        } else {
            let mut all_tree = Msg::prepare_request('s' as i32);
            all_tree.u1(0xff);
            all_tree.u1(0);
            self.request(all_tree)?;
        }
        self.all_tree_events.store(true, Ordering::SeqCst);
        for c in self.cached_components() {
            c.lock().subscription |= SoxComponent::TREE;
        }
        Ok(())
    }

    /// The non-null cache entries, in id order.
    fn cached_components(&self) -> Vec<Arc<SoxComponent>> {
        lock(&self.cache).iter().flatten().cloned().collect()
    }

    /// Convenience for `subscribe_many(&[comp], mask)`.
    pub fn subscribe(&self, comp: &Arc<SoxComponent>, mask: i32) -> Result<()> {
        let _g = self.lock.lock();
        self.subscribe_many(std::slice::from_ref(comp), mask)
    }

    /// Perform a synchronous request to subscribe the components with their current
    /// values.  If any component is already subscribed to a specific category then short
    /// circuit the network call.  Batch subscribe (soxVer known) waits up to 5000 ms for
    /// the initial events.
    pub fn subscribe_many(&self, comps: &[Arc<SoxComponent>], mask: i32) -> Result<()> {
        let _g = self.lock.lock();
        if self.get_sox_version().is_some() {
            self.batch_subscribe(comps, mask, 5000)
        } else {
            self.do_subscribe(comps, mask)
        }
    }

    /// Asynchronous subscribe (falls back to the synchronous one on servers without batch
    /// subscription).
    pub fn subscribe_async(&self, comps: &[Arc<SoxComponent>], mask: i32) -> Result<()> {
        let _g = self.lock.lock();
        if self.get_sox_version().is_some() {
            self.batch_subscribe(comps, mask, -1)
        } else {
            self.do_subscribe(comps, mask)
        }
    }

    /// The Version of the sox protocol running on the Sox server, or `None` if the remote
    /// server did not report one (any error reading it is swallowed).
    fn get_sox_version(&self) -> Option<sedona::util::Version> {
        let version = self.read_version().ok()?;
        Version::parse_opt(version.props.get_property("soxVer")).ok().flatten()
    }

    /// Note the original's bug, kept: after the first component syncs, `lastEvent` is set
    /// from `System.currentTimeMillis()` but compared with `Env.ticks()`, so the timeout
    /// effectively stops applying.
    fn batch_subscribe(&self, comps: &[Arc<SoxComponent>], mask: i32, timeout: i64) -> Result<()> {
        if comps.len() > 255 {
            return Err(Error::sox(format!("Cannot subscribe to more than 255 components: '{}'", comps.len())));
        }
        self.check_mine_all(comps)?;

        // filter components that are already subscribed
        let to_subscribe: Vec<&Arc<SoxComponent>> = comps.iter().filter(|c| (c.subscription() & mask) != mask).collect();
        if to_subscribe.is_empty() {
            return Ok(());
        }

        // build request
        let mut req = Msg::prepare_request('s' as i32);
        req.u1(mask);
        req.u1(to_subscribe.len() as i32);
        for c in &to_subscribe {
            req.u2(c.id);
        }
        let mut response = self.request(req)?;
        response.check_response('S' as i32)?;
        if timeout < 0 {
            return Ok(()); // async
        }

        let mut guard = lock(&self.subscribe_sync_lock);
        let mut sync_state = vec![false; to_subscribe.len()];
        let mut last_event = sedona::env::ticks();
        let mut remaining = rd(response.read_u1())?;
        while remaining > 0 && last_event + timeout > sedona::env::ticks() {
            guard = self
                .subscribe_sync_cond
                .wait_timeout(guard, Duration::from_millis(250))
                .unwrap_or_else(|e| e.into_inner())
                .0;
            for (i, c) in to_subscribe.iter().enumerate() {
                // skip components we have already determined to be subscribed
                if sync_state[i] {
                    continue;
                }
                let cache_comp = match self.cache(c.id) {
                    Some(cc) => cc,
                    None => continue,
                };
                sync_state[i] = (cache_comp.subscription() & mask) == mask;
                if sync_state[i] {
                    remaining -= 1;
                    last_event = current_time_millis();
                }
            }
        }
        drop(guard);
        Ok(())
    }

    fn do_subscribe(&self, comps: &[Arc<SoxComponent>], mask: i32) -> Result<()> {
        self.check_mine_all(comps)?;

        // build requests
        let mut reqs = Vec::new();
        for comp in comps {
            let id = comp.id;
            let cur = comp.subscription();
            let req = mask & !cur;
            if (req & SoxComponent::TREE) != 0 {
                reqs.push(Msg::make_subscribe_req(id, 't' as i32));
            }
            if (req & SoxComponent::CONFIG) != 0 {
                reqs.push(Msg::make_subscribe_req(id, 'c' as i32));
            }
            if (req & SoxComponent::RUNTIME) != 0 {
                reqs.push(Msg::make_subscribe_req(id, 'r' as i32));
            }
            if (req & SoxComponent::LINKS) != 0 {
                reqs.push(Msg::make_subscribe_req(id, 'l' as i32));
            }
        }
        if reqs.is_empty() {
            return Ok(());
        }

        // send requests
        let responses = self.requests(reqs)?;

        // parse responses and apply
        for mut res in responses {
            res.check_response('S' as i32)?;
            self.apply_to_cache(&mut res)?;
        }

        // update subscription mask on each component
        for c in comps {
            c.lock().subscription |= mask;
        }
        Ok(())
    }

    /// Unsubscribe from all tree events for entire remote Sedona VM.
    pub fn unsubscribe_to_all_tree_events(&self) -> Result<()> {
        let _g = self.lock.lock();

        // silently ignore unsubscribes if closed
        if self.is_closed() {
            return Ok(());
        }

        // necessary for pre batch-subscribe compatibility
        if self.get_sox_version().is_none() {
            self.request(Msg::make_unsubscribe_req(0, 0xff))?;
        } else {
            let mut all_tree = Msg::prepare_request('u' as i32);
            all_tree.u1(0xff);
            all_tree.u1(0);
            self.request(all_tree)?;
        }
        self.all_tree_events.store(false, Ordering::SeqCst);
        for c in self.cached_components() {
            c.lock().subscription &= !SoxComponent::TREE;
        }
        Ok(())
    }

    /// Convenience for `unsubscribe_many(&[comp], mask)`.
    pub fn unsubscribe(&self, comp: &Arc<SoxComponent>, mask: i32) -> Result<()> {
        let _g = self.lock.lock();
        self.unsubscribe_many(std::slice::from_ref(comp), mask)
    }

    /// Unsubscribe for changes to the specified components.  The mask indicates which
    /// categories to unsubscribe.
    pub fn unsubscribe_many(&self, comps: &[Arc<SoxComponent>], mask: i32) -> Result<()> {
        let _g = self.lock.lock();
        self.check_mine_all(comps)?;

        // silently ignore unsubscribes if closed
        if self.is_closed() {
            return Ok(());
        }

        // if we're always subscribed to tree events, then don't bother to include that bit
        let mut mask = mask;
        if self.all_tree_events.load(Ordering::SeqCst) {
            mask &= !SoxComponent::TREE;
        }

        let comm = self.comm();
        let mut arr = Vec::new();
        for c in comps {
            if comm.is_subscribed(c) {
                continue;
            }
            if (c.raw_subscription() & mask) != 0 {
                arr.push(c.clone());
            }
        }
        if !arr.is_empty() {
            if self.get_sox_version().is_some() {
                self.batch_unsubscribe(&arr, mask)?;
            } else {
                self.do_unsubscribe(&arr, mask)?;
            }
        }

        // update subscription mask on each component
        for c in comps {
            c.lock().subscription &= !mask;
        }
        Ok(())
    }

    fn batch_unsubscribe(&self, comps: &[Arc<SoxComponent>], mask: i32) -> Result<()> {
        let mut req = Msg::prepare_request('u' as i32);
        req.u1(mask);
        req.u1(comps.len() as i32);
        for c in comps {
            req.u2(c.id);
        }
        self.request(req)?;
        Ok(())
    }

    fn do_unsubscribe(&self, comps: &[Arc<SoxComponent>], mask: i32) -> Result<()> {
        let reqs = comps.iter().map(|c| Msg::make_unsubscribe_req(c.id, mask)).collect();
        self.requests(reqs)?;
        Ok(())
    }

    ////// actions, writes, tree edits //////

    /// Invoke an action (`arg` is `None` for a void action).
    pub fn invoke(&self, comp: &SoxComponent, slot: &Slot, arg: Option<&Value>) -> Result<()> {
        let _g = self.lock.lock();
        self.check_mine(comp)?;
        self.invoke_id(comp.id, slot, arg)
    }

    /// Invoke an action using raw component id.  Unless `Component.testMode`, the argument
    /// is checked with `slot.assertValue`.
    pub fn invoke_id(&self, comp_id: i32, slot: &Slot, arg: Option<&Value>) -> Result<()> {
        let _g = self.lock.lock();
        if !component::test_mode() {
            slot.assert_value(arg)?;
        }

        // build request
        let mut req = Msg::prepare_request('i' as i32);
        req.u2(comp_id);
        req.u1(slot.id);
        if let Some(arg) = arg {
            arg.encode_binary(&mut req);
        }

        // send request
        let mut res = self.request(req)?;

        // parse response
        res.check_response('I' as i32)
    }

    /// Write a property.
    pub fn write(&self, comp: &SoxComponent, slot: &Slot, val: &Value) -> Result<()> {
        let _g = self.lock.lock();
        self.check_mine(comp)?;
        self.write_id(comp.id, slot, val)
    }

    /// Write a property using raw component id.
    pub fn write_id(&self, comp_id: i32, slot: &Slot, val: &Value) -> Result<()> {
        let _g = self.lock.lock();
        if !component::test_mode() {
            slot.assert_value(Some(val))?;
        }

        // build request
        let mut req = Msg::prepare_request('w' as i32);
        req.u2(comp_id);
        req.u1(slot.id);
        val.encode_binary(&mut req);

        // send request
        let mut res = self.request(req)?;

        // parse response
        res.check_response('W' as i32)
    }

    /// Add a new component to an existing parent of the specified type with the initial
    /// config property vals (`IllegalArgumentException`s exactly as the original:
    /// "Invalid parent", "Too many children under component", "Add error: invalid type",
    /// "Schema does not support type: ..", "Type's KitPart does not match client's: ..",
    /// "Config props don't match type's definition: ..").  The last message names the
    /// value's Java class (`sedona.Int`, ...).
    pub fn add(&self, parent: &Arc<SoxComponent>, type_: &Type, name: &str, config_values: &[Value]) -> Result<Arc<SoxComponent>> {
        let _g = self.lock.lock();

        // check name
        component::assert_name(name)?;

        // check parent
        self.check_mine(parent)?;
        if parent.children_ids().len() as i32 >= component::MAX_CHILDREN {
            return Err(Error::illegal_argument("Too many children under component"));
        }

        // check type
        let util_schema = self.util()?.schema;
        let mut type_ = type_.clone();
        let same_schema = match &util_schema {
            Some(s) => type_.schema().same(s),
            None => false,
        };
        if !same_schema {
            let schema = util_schema.ok_or_else(|| {
                Error::null_pointer("Cannot invoke \"sedona.Schema.kit(String)\" because \"this.util.schema\" is null")
            })?;
            let type_part = type_.kit().manifest.part();
            let remote_kit = match schema.kit_named(&type_.kit().name) {
                Some(k) => k,
                None => return Err(Error::illegal_argument(format!("Schema does not support type: {}", type_))),
            };
            let remote_part = remote_kit.manifest.part();
            if type_part.to_string() != remote_part.to_string() {
                return Err(Error::illegal_argument(format!(
                    "Type's KitPart does not match client's: {} != {}",
                    type_part, remote_part
                )));
            }
            type_ = schema.type_named(&type_.qname)?.ok_or_else(|| {
                Error::null_pointer("Cannot invoke \"sedona.Type.configProps()\" because \"type\" is null")
            })?;
        }

        // check config props
        let props = type_.config_props();
        if props.len() != config_values.len() {
            return Err(Error::illegal_argument(format!(
                "Config props don't match type's definition: {} ({} != {})",
                type_,
                props.len(),
                config_values.len()
            )));
        }
        for (prop, val) in props.iter().zip(config_values) {
            let tid = val.type_id();
            let mismatch = if prop.is_as_str() { tid != STR_ID } else { prop.type_().id != tid };
            if mismatch {
                return Err(Error::illegal_argument(format!(
                    "Config props don't match type's definition: {} ({} {} != {})",
                    type_,
                    prop.name,
                    prop.type_(),
                    value_class_name(val)
                )));
            }
        }

        // build request
        let mut req = Msg::prepare_request('a' as i32);
        req.u2(parent.id);
        req.u1(type_.kit().id);
        req.u1(type_.id);
        req.str(name)?;
        for v in config_values {
            v.encode_binary(&mut req);
        }

        // send request
        let mut res = self.request(req)?;

        // parse response
        res.check_response('A' as i32)?;
        let comp_id = rd(res.read_u2())?;

        // update data structures
        let comp = SoxComponent::new(self, comp_id, type_);
        self.cache_add(comp.clone());
        {
            let mut st = comp.lock();
            st.name = Some(name.to_string());
            st.parent = parent.id;
        }
        comp.set_children(Vec::new())?;
        parent.add_child(comp_id);

        // default component's configs props
        {
            let mut st = comp.lock();
            for (prop, val) in props.iter().zip(config_values) {
                st.set(prop, Some(val.clone()))?;
            }
        }

        // return our new baby component
        Ok(comp)
    }

    /// Rename component.
    pub fn rename(&self, comp: &SoxComponent, new_name: &str) -> Result<()> {
        let _g = self.lock.lock();

        // check name
        component::assert_name(new_name)?;
        self.check_mine(comp)?;

        // build request
        let mut req = Msg::prepare_request('n' as i32);
        req.u2(comp.id);
        req.str(new_name)?;

        // send request
        let mut res = self.request(req)?;

        // parse response
        res.check_response('N' as i32)?;

        // update data structures
        comp.lock().name = Some(new_name.to_string());
        Ok(())
    }

    /// Reorder component children (`IllegalArgumentException("childrenIds.length wrong")`,
    /// `("childrenIds don't match current")`).
    pub fn reorder(&self, comp: &SoxComponent, children_ids: &[i32]) -> Result<()> {
        let _g = self.lock.lock();

        // get safe copy
        let ids = children_ids.to_vec();
        let current = comp.children_ids();

        // sanity check length
        if current.len() != ids.len() {
            return Err(Error::illegal_argument("childrenIds.length wrong"));
        }

        // make sure same ids are used
        let mut matched: HashSet<i32> = current.iter().copied().collect();
        for id in &ids {
            if !matched.remove(id) {
                return Err(Error::illegal_argument("childrenIds don't match current"));
            }
        }
        if !matched.is_empty() {
            return Err(Error::illegal_argument("childrenIds don't match current"));
        }

        // build request
        let mut req = Msg::prepare_request('o' as i32);
        req.u2(comp.id);
        req.u1(ids.len() as i32);
        for &id in &ids {
            req.u2(id);
        }

        // send request
        let mut res = self.request(req)?;

        // parse response
        res.check_response('O' as i32)?;

        // update data structures
        comp.lock().children = ids;
        Ok(())
    }

    /// Delete component and all its children.
    pub fn delete(&self, comp: &SoxComponent) -> Result<()> {
        let _g = self.lock.lock();
        self.check_mine(comp)?;

        // build request
        let mut req = Msg::prepare_request('d' as i32);
        req.u2(comp.id);

        // send request
        let mut res = self.request(req)?;

        // parse response
        res.check_response('D' as i32)?;

        // remove from parent children ids
        if let Some(parent) = self.cache(comp.parent_id()) {
            parent.remove_child(comp.id);
        }

        // recursively remove from cache
        self.cache_remove(comp)?;
        Ok(())
    }

    /// Add a link to the application.
    pub fn link(&self, link: &Link) -> Result<()> {
        let _g = self.lock.lock();
        self.link_cmd(link, 'a' as i32)
    }

    /// Delete a link from the application.
    pub fn unlink(&self, link: &Link) -> Result<()> {
        let _g = self.lock.lock();
        self.link_cmd(link, 'd' as i32)
    }

    fn link_cmd(&self, link: &Link, cmd: i32) -> Result<()> {
        let _g = self.lock.lock();

        // build request
        let mut req = Msg::prepare_request('l' as i32);
        req.u1(cmd);
        req.u2(link.from_comp_id);
        req.u1(link.from_slot_id);
        req.u2(link.to_comp_id);
        req.u1(link.to_slot_id);

        // send request
        let mut res = self.request(req)?;

        // parse response
        res.check_response('L' as i32)
    }

    /// Convenience for `links_id(comp.id())`.
    pub fn links(&self, comp: &SoxComponent) -> Result<Vec<Link>> {
        let _g = self.lock.lock();
        self.check_mine(comp)?;
        self.links_id(comp.id)
    }

    /// Get all the links going in to and out of the given component: a snapshot, no
    /// subscription.
    pub fn links_id(&self, comp_id: i32) -> Result<Vec<Link>> {
        let _g = self.lock.lock();
        let mut req = Msg::prepare_request('c' as i32);
        req.u2(comp_id);
        req.u1('l' as i32);
        let mut res = self.request(req)?;
        res.check_response('C' as i32)?;

        let res_comp_id = rd(res.read_u2())?;
        if res_comp_id != comp_id {
            return Err(Error::sox(format!(
                "Response compId '{}' does not match request '{}'",
                res_comp_id, comp_id
            )));
        }
        let l = rd(res.read_u1())?;
        if l != 'l' as i32 {
            return Err(Error::sox(format!("Response 'what' is not for links: '{}'", jchar(l))));
        }

        let mut links = Vec::new();
        loop {
            let from_comp_id = rd(res.read_u2())?;
            if from_comp_id == 0xffff {
                break;
            }
            let from_slot_id = rd(res.read_u1())?;
            let to_comp_id = rd(res.read_u2())?;
            let to_slot_id = rd(res.read_u1())?;
            links.push(Link::new(from_comp_id, from_slot_id, to_comp_id, to_slot_id));
        }
        Ok(links)
    }

    /// Query for the installed service type.  Return the list of component ids which
    /// implement the service or an empty list if service is not installed.
    pub fn query_service(&self, service_type: &Type) -> Result<Vec<i32>> {
        let _g = self.lock.lock();

        // build request
        let mut req = Msg::prepare_request('q' as i32);
        req.u1('s' as i32);
        req.u1(service_type.kit().id);
        req.u1(service_type.id);

        // send request
        let mut res = self.request(req)?;

        // parse response
        res.check_response('Q' as i32)?;
        let mut result = Vec::new();
        loop {
            let id = rd(res.read_u2())?;
            if id == 0xffff {
                break;
            }
            if result.len() >= 256 {
                return Err(Error::Java(sedona::util::Exception::new(
                    "java.lang.ArrayIndexOutOfBoundsException",
                    "Index 256 out of bounds for length 256",
                )));
            }
            result.push(id);
        }
        Ok(result)
    }

    ////// files //////

    /// Read the specified URI into the given file with the specified headers.  Return the
    /// response headers.
    pub fn get_file(
        &self,
        uri: &str,
        file: Box<dyn SoxFile>,
        headers: Option<JavaProperties>,
        listener: Option<Arc<dyn TransferListener>>,
    ) -> Result<JavaProperties> {
        let _g = self.lock.lock();
        self.comm().get_file(uri, file, headers, listener)
    }

    /// Write the file specified URI using the contents of the given SoxFile with the
    /// specified headers.  Return the response headers.
    pub fn put_file(
        &self,
        uri: &str,
        file: Box<dyn SoxFile>,
        headers: Option<JavaProperties>,
        listener: Option<Arc<dyn TransferListener>>,
    ) -> Result<JavaProperties> {
        let _g = self.lock.lock();
        self.comm().put_file(uri, file, headers, listener)
    }

    /// Rename a file on the remote device.
    pub fn rename_file(&self, from: &str, to: &str) -> Result<()> {
        let _g = self.lock.lock();

        // build request
        let mut req = Msg::prepare_request('b' as i32);
        req.str(from)?;
        req.str(to)?;

        // send request
        let mut res = self.request(req)?;

        // parse response
        res.check_response('B' as i32)
    }

    /// Read a PstoreFile into a memory buffer (not `synchronized` in the original).
    pub fn read_pstore_file(&self, pstore_file: &Arc<SoxComponent>) -> Result<Buf> {
        // read filename from parent service
        let pstore_service = self.load(pstore_file.parent_id())?.ok_or_else(|| {
            Error::null_pointer("Cannot invoke \"sedona.sox.SoxComponent.slot(String)\" because \"pstoreService\" is null")
        })?;
        let filename_slot = pstore_service.lock().slot("filename");
        let filename = match filename_slot {
            Some(slot) => self.read_prop(&pstore_service, &slot).map(|v| v.to_string()),
            None => Err(Error::null_pointer("slot")),
        };
        let filename = filename.map_err(|_| {
            Error::exception(format!("PstoreFile parent not PstoreService: {}", pstore_service.type_()))
        })?;

        // check status
        let (status, offset, size) = {
            let st = pstore_file.lock();
            (st.get_int_named("status")?, st.get_int_named("resvOffset")?, st.get_int_named("resvSize")?)
        };
        if status != 0 {
            return Err(Error::exception("PstoreFile.status not ok"));
        }

        // read file slice
        if size < 0 {
            return Err(Error::Java(sedona::util::Exception::new(
                "java.lang.NegativeArraySizeException",
                size.to_string(),
            )));
        }
        let buf: SharedBuf = Arc::new(Mutex::new(Buf::with_capacity(size as usize)));
        let mut headers = JavaProperties::new();
        headers.put("fileSize", &size.to_string());
        headers.put("offset", &offset.to_string());
        self.get_file(&filename, sox_file::make_buf(buf.clone()), Some(headers), None)?;
        let buf = lock(&buf).clone();
        if buf.size as i32 != size {
            return Err(Error::io(format!("Didn't read all of pstore: {} != {}", size, buf.size)));
        }
        Ok(buf)
    }

    ////// cache //////

    /// `applyToCache(msg)`: `apply_to_cache_mask(msg, true)`.
    pub fn apply_to_cache(&self, msg: &mut Msg) -> Result<()> {
        self.apply_to_cache_mask(msg, true)
    }

    /// Apply a component read or event (`'e'`) message to the cache; for events, mark the
    /// category subscribed and wake `batch_subscribe` when `apply_mask`.
    pub fn apply_to_cache_mask(&self, msg: &mut Msg, apply_mask: bool) -> Result<()> {
        let is_event = msg.command()? == 'e' as i32;
        let comp_id = rd(msg.read_u2())?;
        let what = rd(msg.read_u1())?;
        let cached = self.cache(comp_id);
        let util = self.util()?;
        let sc = util.apply(msg, comp_id, what, cached.clone())?;
        if cached.is_none() {
            match &sc {
                Some(sc) => self.cache_add(sc.clone()),
                None => {
                    return Err(Error::null_pointer("Cannot read field \"id\" because \"c\" is null"));
                }
            }
        }
        if is_event && apply_mask {
            self.apply_event(sc.as_ref(), what)?;
        }
        Ok(())
    }

    /// `IllegalStateException("Unknown event: " + what)` for an unknown category.
    fn apply_event(&self, sc: Option<&Arc<SoxComponent>>, what: i32) -> Result<()> {
        let sc = match sc {
            Some(sc) => sc,
            None => return Ok(()),
        };
        let mask = match u8::try_from(what).map(|b| b as char).unwrap_or('\0') {
            't' => SoxComponent::TREE,
            'c' | 'C' => SoxComponent::CONFIG,
            'r' | 'R' => SoxComponent::RUNTIME,
            'l' => SoxComponent::LINKS,
            _ => return Err(Error::illegal_state(format!("Unknown event: {}", jchar(what)))),
        };
        if (sc.raw_subscription() & mask) == 0 {
            let _g = lock(&self.subscribe_sync_lock);
            sc.lock().subscription |= mask;
            self.subscribe_sync_cond.notify_all();
        }
        Ok(())
    }

    /// Try to lookup a component in the cache by its id.  This will return `None` if the
    /// component is not in the cache, and will NOT attempt to retrieve it from the device.
    pub fn cache(&self, id: i32) -> Option<Arc<SoxComponent>> {
        let cache = lock(&self.cache);
        if 0 <= id && (id as usize) < cache.len() {
            cache[id as usize].clone()
        } else {
            None
        }
    }

    /// Add to the cache table.
    pub(crate) fn cache_add(&self, c: Arc<SoxComponent>) {
        let mut cache = lock(&self.cache);
        let id = c.id.max(0) as usize;
        if id >= cache.len() {
            let new_len = (cache.len() * 2).max(id + 32);
            cache.resize(new_len, None);
        }
        cache[id] = Some(c);
    }

    /// Recursively remove this component and all its descendants from the cache.
    ///
    /// The original recurses without bound, so a component tree with a cycle from the
    /// device (a component listing itself, or A listing B listing A) throws
    /// `StackOverflowError`.  A Rust stack overflow aborts the process instead, so this walks
    /// the tree with an explicit stack in the same order (children first, then
    /// `cache[c.id] = null`) and fails with `java.lang.StackOverflowError` once the walk is
    /// [`CACHE_REMOVE_MAX_DEPTH`] deep.  As in the original, the components on the path that
    /// overflowed stay cached; subtrees finished before it are removed.
    pub(crate) fn cache_remove(&self, c: &SoxComponent) -> Result<()> {
        // (component id, its children, index of the next child to visit)
        let mut stack: Vec<(i32, Vec<i32>, usize)> = vec![(c.id, c.children_ids(), 0)];
        while let Some(top) = stack.last_mut() {
            if let Some(&child) = top.1.get(top.2) {
                top.2 += 1;
                if let Some(kid) = self.cache(child) {
                    if stack.len() >= CACHE_REMOVE_MAX_DEPTH {
                        return Err(Error::stack_overflow());
                    }
                    stack.push((kid.id, kid.children_ids(), 0));
                }
                continue;
            }
            let id = top.0;
            stack.pop();
            let mut cache = lock(&self.cache);
            if let Some(slot) = cache.get_mut(id.max(0) as usize) {
                *slot = None;
            }
        }
        Ok(())
    }

    /// Check that the SoxComponent's client is me
    /// (`IllegalArgumentException("SoxComponent.client != this client")`).
    pub(crate) fn check_mine(&self, c: &SoxComponent) -> Result<()> {
        if !c.client.as_ref().is_some_and(|cc| Arc::ptr_eq(cc, &self.0)) {
            return Err(Error::illegal_argument("SoxComponent.client != this client"));
        }
        Ok(())
    }

    /// Check that all the SoxComponents' clients are me.
    pub(crate) fn check_mine_all(&self, c: &[Arc<SoxComponent>]) -> Result<()> {
        for x in c {
            self.check_mine(x)?;
        }
        Ok(())
    }

    /// Send a single request and wait for the response.
    pub(crate) fn request(&self, req: Msg) -> Result<Msg> {
        let mut res = self.comm().requests(vec![req])?;
        if res.is_empty() {
            return Err(Error::null_pointer("response"));
        }
        Ok(res.swap_remove(0))
    }

    /// Send a batch of requests and wait for the responses.
    pub(crate) fn requests(&self, reqs: Vec<Msg>) -> Result<Vec<Msg>> {
        self.comm().requests(reqs)
    }

    ////// listeners //////

    pub fn add_listener(&self, listener: Arc<dyn SoxClientListener>) {
        let _g = self.listeners_monitor.lock();
        lock(&self.listeners).push(listener);
    }

    /// Removes by identity (`Arc::ptr_eq`).
    pub fn remove_listener(&self, listener: &Arc<dyn SoxClientListener>) {
        let _g = self.listeners_monitor.lock();
        let mut ls = lock(&self.listeners);
        if let Some(i) = ls.iter().position(|l| Arc::ptr_eq(l, listener)) {
            ls.remove(i);
        }
    }

    /// Notify the listeners that the client closed.  As in Java the live list is walked
    /// by index while holding the listeners monitor, so a listener that removes itself
    /// makes the next one be skipped.
    pub fn closed(&self) {
        let _g = self.listeners_monitor.lock();
        let mut i = 0;
        loop {
            let l = match lock(&self.listeners).get(i) {
                Some(l) => l.clone(),
                None => break,
            };
            l.sox_client_closed(self);
            i += 1;
        }
    }

    ////// options //////

    /// Read `sox.traceMsg` and `sox.xfer.traceStats` from `Env`.
    pub fn init_options(&self) {
        let trace_msg = sedona::env::get_property_bool("sox.traceMsg", self.trace_msg.load(Ordering::SeqCst));
        self.trace_msg.store(trace_msg, Ordering::SeqCst);
        let stats = sedona::env::get_property_bool("sox.xfer.traceStats", self.trace_xfer_stats.load(Ordering::SeqCst));
        self.trace_xfer_stats.store(stats, Ordering::SeqCst);
    }

    pub fn print_options(&self) {
        let mut out = Vec::new();
        let _ = self.print_options_to(&mut out);
        let stdout = std::io::stdout();
        let mut lock = stdout.lock();
        let _ = lock.write_all(&out);
        let _ = lock.flush();
    }

    pub fn print_options_to(&self, out: &mut dyn Write) -> std::io::Result<()> {
        writeln!(out, "  traceMsg        = {}", self.trace_msg.load(Ordering::SeqCst))?;
        writeln!(out, "  xfer.traceStats = {}", self.trace_xfer_stats.load(Ordering::SeqCst))?;
        out.flush()
    }
}
