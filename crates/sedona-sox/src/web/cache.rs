//! Port of `sedona.web.Cache`.  Owner: track (b).
//!
//! The Java cache hands out the stored `CacheItem` object itself (callers may mutate it),
//! so items are shared as `Arc<Mutex<CacheItem>>`.  The map's order is never observed.

use super::CacheItem;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

/// A synchronized uri -> item map.
#[derive(Debug, Default)]
pub struct Cache {
    table: Mutex<HashMap<String, Arc<Mutex<CacheItem>>>>,
}

impl Cache {
    pub fn new() -> Cache {
        Cache::default()
    }

    fn table(&self) -> MutexGuard<'_, HashMap<String, Arc<Mutex<CacheItem>>>> {
        // a panic while holding the lock cannot leave the map inconsistent
        self.table.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn get(&self, uri: &str) -> Option<Arc<Mutex<CacheItem>>> {
        self.table().get(uri).cloned()
    }

    pub fn put(&self, uri: &str, item: Arc<Mutex<CacheItem>>) {
        self.table().insert(uri.to_string(), item);
    }

    pub fn remove(&self, uri: &str) {
        self.table().remove(uri);
    }
}
