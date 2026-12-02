//! The `Hashtable options` the original passes to `DaspSocket.connect`, `DaspSession`'s
//! constructor and `DaspAcceptor.options()`.  Owner: track (a).
//!
//! The Java table mixes `String` values (`dasp.idealMax`, `dasp.absMax`,
//! `dasp.receiveTimeout`, `dasp.connectTimeout`, `dasp.sendRetry`, `dasp.maxSend`,
//! `dasp.sessionQueueMax`, `dasp.socketQueueMax`, `dasp.traceSend`, `dasp.traceReceive`) with
//! one object (`dasp.test`, a `DaspTestHooks`).  Here the strings are a map and the hooks a
//! separate field.  Iteration order is never observed, so a std `HashMap` is fine.
//!
//! Lookups (`DaspSession.option`) read the table first and fall back to
//! `sedona.Env.getProperty(key, def)`; a malformed number is a `NumberFormatException`.

use super::DaspTestHooks;
use crate::error::Result;
use sedona::util::java::{parse_int, parse_long};
use std::collections::HashMap;
use std::sync::Arc;

/// See the module documentation.
#[derive(Clone, Default)]
pub struct DaspOptions {
    /// The string-valued entries.
    pub props: HashMap<String, String>,
    /// The `dasp.test` entry.
    pub test: Option<Arc<dyn DaspTestHooks>>,
}

impl std::fmt::Debug for DaspOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DaspOptions").field("props", &self.props).field("test", &self.test.is_some()).finish()
    }
}

impl DaspOptions {
    /// `new Hashtable()`
    pub fn new() -> DaspOptions {
        DaspOptions::default()
    }

    /// `Env.getProperties()` (the default of `DaspAcceptor.options()` and of the
    /// `DaspSocket` constructor): the entries of `lib/sedona.properties`.
    pub fn env() -> DaspOptions {
        let props = sedona::env::get_properties().iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        DaspOptions { props, test: None }
    }

    /// `System.getProperties()` (what `connect` uses for a null table).  The JVM's system
    /// properties hold no `dasp.*` keys unless set with `-D`; there is no counterpart, so
    /// this is empty and every lookup falls back to `Env`.
    pub fn system() -> DaspOptions {
        DaspOptions::default()
    }

    /// `options.put(key, value)` for a string value.
    pub fn put(&mut self, key: &str, value: &str) -> &mut DaspOptions {
        self.props.insert(key.to_string(), value.to_string());
        self
    }

    /// `options.put("dasp.test", hooks)`
    pub fn set_test(&mut self, hooks: Arc<dyn DaspTestHooks>) -> &mut DaspOptions {
        self.test = Some(hooks);
        self
    }

    /// `(String)options.get(key)`
    pub fn get(&self, key: &str) -> Option<&str> {
        self.props.get(key).map(|s| s.as_str())
    }

    /// `DaspSession.option(options, key, boolean def)`
    pub fn option_bool(&self, key: &str, def: bool) -> bool {
        match self.get(key) {
            Some(v) => v == "true",
            None => sedona::env::get_property_bool(key, def),
        }
    }

    /// `DaspSession.option(options, key, int def)`
    pub fn option_int(&self, key: &str, def: i32) -> Result<i32> {
        Ok(match self.get(key) {
            Some(v) => parse_int(v)?,
            None => sedona::env::get_property_int(key, def)?,
        })
    }

    /// `DaspSession.option(options, key, long def)`
    pub fn option_long(&self, key: &str, def: i64) -> Result<i64> {
        Ok(match self.get(key) {
            Some(v) => parse_long(v)?,
            None => sedona::env::get_property_long(key, def)?,
        })
    }
}
