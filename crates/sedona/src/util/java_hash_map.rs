//! A string-keyed map that iterates in the order `java.util.HashMap<String, V>` does.
//!
//! `sedona.Facets` keeps its pairs in a `HashMap` and writes them out (manifest XML,
//! `toString`) in the map's iteration order, so that order is part of the file format.
//! The order of a `java.util.HashMap` is: buckets in index order, and inside a bucket the
//! order in which the keys were inserted.  The bucket of a key is
//! `(h ^ (h >>> 16)) & (capacity - 1)` with `h = String.hashCode()`, and the capacity
//! depends on the history of the map (it starts at the power of two at or above the
//! requested initial capacity, doubles whenever the size exceeds 0.75 of it, doubles when
//! a ninth key lands in one bucket while the table is smaller than 64, and never shrinks).
//!
//! This type keeps the entries in insertion order together with that capacity, and sorts
//! by bucket index when iterating.
//!
//! Not reproduced: a bucket that reaches nine keys while the table already has 64 or more
//! buckets is turned into a red-black tree by the JDK, which can move one of its keys to
//! the front of the bucket.  That takes dozens of entries and a hash collision pile-up.

use super::java::string_hash_code;

#[derive(Debug, Clone)]
struct Entry<V> {
    key: String,
    /// The spread hash: `h ^ (h >>> 16)`.
    hash: u32,
    value: V,
}

/// See the module documentation.
#[derive(Debug, Clone)]
pub struct JavaHashMap<V> {
    /// In insertion order.
    entries: Vec<Entry<V>>,
    /// Table length; 0 until the first `put` allocates the table.
    capacity: usize,
    /// Table length the first `put` allocates.
    initial_capacity: usize,
}

impl<V> Default for JavaHashMap<V> {
    /// `new HashMap()`
    fn default() -> Self {
        JavaHashMap::with_capacity(16)
    }
}

impl<V> JavaHashMap<V> {
    /// `new HashMap(initialCapacity)`
    pub fn with_capacity(initial_capacity: usize) -> Self {
        JavaHashMap { entries: Vec::new(), capacity: 0, initial_capacity: initial_capacity.max(1).next_power_of_two() }
    }

    fn spread(key: &str) -> u32 {
        let h = string_hash_code(key) as u32;
        h ^ (h >> 16)
    }

    fn threshold(&self) -> usize {
        // (int)(capacity * 0.75f)
        self.capacity * 3 / 4
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn get(&self, key: &str) -> Option<&V> {
        self.entries.iter().find(|e| e.key == key).map(|e| &e.value)
    }

    pub fn contains_key(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    /// `put`: replaces the value of an existing key (keeping its place in the iteration
    /// order) or adds a new key.  Returns the previous value.
    pub fn put(&mut self, key: &str, value: V) -> Option<V> {
        if let Some(e) = self.entries.iter_mut().find(|e| e.key == key) {
            return Some(std::mem::replace(&mut e.value, value));
        }
        if self.capacity == 0 {
            self.capacity = self.initial_capacity;
        }
        let hash = Self::spread(key);
        let mask = self.capacity as u32 - 1;
        let in_bucket = self.entries.iter().filter(|e| e.hash & mask == hash & mask).count();
        self.entries.push(Entry { key: key.to_string(), hash, value });
        // treeifyBin: a small table is resized instead of treeified
        if in_bucket >= 8 && self.capacity < 64 {
            self.capacity *= 2;
        }
        if self.entries.len() > self.threshold() {
            self.capacity *= 2;
        }
        None
    }

    pub fn remove(&mut self, key: &str) -> Option<V> {
        let i = self.entries.iter().position(|e| e.key == key)?;
        Some(self.entries.remove(i).value)
    }

    /// The entries in `HashMap` iteration order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &V)> {
        let mask = (self.capacity.max(1) - 1) as u32;
        let mut order: Vec<&Entry<V>> = self.entries.iter().collect();
        order.sort_by_key(|e| e.hash & mask); // stable: insertion order within a bucket
        order.into_iter().map(|e| (e.key.as_str(), &e.value))
    }

    /// `keySet()` in iteration order.
    pub fn keys(&self) -> Vec<String> {
        self.iter().map(|(k, _)| k.to_string()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn order_follows_buckets() {
        // HashMap(7): 8 buckets.  "a".."h" hash to 97..104, i.e. buckets 1,2,..,7,0
        let mut m = JavaHashMap::with_capacity(7);
        for k in ["h", "c", "a", "b"] {
            m.put(k, 0);
        }
        assert_eq!(m.keys(), ["h", "a", "b", "c"]);
        // replacing keeps the place, removing keeps the others
        m.put("a", 1);
        m.remove("b");
        assert_eq!(m.keys(), ["h", "a", "c"]);
        assert_eq!(m.get("a"), Some(&1));
        // the 7th key doubles the table: "h" (104) moves to bucket 8
        for k in ["d", "e", "f", "g"] {
            m.put(k, 0);
        }
        assert_eq!(m.keys(), ["a", "c", "d", "e", "f", "g", "h"]);
    }
}
