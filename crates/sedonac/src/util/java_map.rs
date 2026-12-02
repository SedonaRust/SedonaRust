//! A map that iterates in the order `java.util.HashMap` does, for keys whose `hashCode` /
//! `equals` the caller supplies (`Integer` keys of `GenNativeTable`, `ConstPool.IrArray`
//! keys).  `sedona::util::java_hash_map::JavaHashMap` covers `String` keys; this is the
//! same algorithm with an explicit hash.
//!
//! Order of a `java.util.HashMap`: buckets in index order, and inside a bucket the order
//! in which the keys were inserted (a resize splits a bucket into two keeping the relative
//! order).  The bucket of a key is `(h ^ (h >>> 16)) & (capacity - 1)` with `h =
//! hashCode()`; the capacity starts at the power of two at or above the initial capacity
//! (16 by default), doubles when the size exceeds 0.75 of it, doubles when a ninth key
//! lands in one bucket while the table is smaller than 64, and never shrinks.
//!
//! Not reproduced: a bucket that reaches nine keys while the table has 64 or more buckets
//! becomes a red-black tree in the JDK, which orders colliding keys by class name and
//! `System.identityHashCode` -- non-deterministic in Java too.  [`JavaMap::put`] panics
//! if that ever happens, so a divergence cannot pass silently.

/// `Integer.hashCode()` / `Long.hashCode()` helpers.
pub fn int_hash(v: i32) -> i32 {
    v
}

/// `Long.hashCode()`: `(int)(v ^ (v >>> 32))`.
pub fn long_hash(v: i64) -> i32 {
    (v ^ ((v as u64) >> 32) as i64) as i32
}

#[derive(Debug, Clone)]
struct Entry<K, V> {
    key: K,
    /// The spread hash: `h ^ (h >>> 16)`.
    hash: u32,
    value: V,
}

/// See the module documentation.  Lookups take the key's Java `hashCode()` and an
/// `equals` predicate, because some keys (`IrArray`) need the namespace to compare.
#[derive(Debug, Clone)]
pub struct JavaMap<K, V> {
    /// In insertion order.
    entries: Vec<Entry<K, V>>,
    /// Table length; 0 until the first `put` allocates the table.
    capacity: usize,
    /// Table length the first `put` allocates.
    initial_capacity: usize,
}

impl<K, V> Default for JavaMap<K, V> {
    /// `new HashMap()`
    fn default() -> Self {
        JavaMap::with_capacity(16)
    }
}

impl<K, V> JavaMap<K, V> {
    /// `new HashMap(initialCapacity)`
    pub fn with_capacity(initial_capacity: usize) -> Self {
        JavaMap { entries: Vec::new(), capacity: 0, initial_capacity: initial_capacity.max(1).next_power_of_two() }
    }

    fn spread(hash: i32) -> u32 {
        let h = hash as u32;
        h ^ (h >> 16)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// `get(key)`: `hash` is `key.hashCode()`, `eq(k)` is `key.equals(k)`.
    pub fn get(&self, hash: i32, eq: impl Fn(&K) -> bool) -> Option<&V> {
        let h = Self::spread(hash);
        self.entries.iter().find(|e| e.hash == h && eq(&e.key)).map(|e| &e.value)
    }

    pub fn get_mut(&mut self, hash: i32, eq: impl Fn(&K) -> bool) -> Option<&mut V> {
        let h = Self::spread(hash);
        self.entries.iter_mut().find(|e| e.hash == h && eq(&e.key)).map(|e| &mut e.value)
    }

    /// `put(key, value)`: replaces the value of an equal key (keeping the old key and its
    /// place) or adds the key.  Returns the previous value.
    pub fn put(&mut self, hash: i32, key: K, eq: impl Fn(&K) -> bool, value: V) -> Option<V> {
        let h = Self::spread(hash);
        if let Some(e) = self.entries.iter_mut().find(|e| e.hash == h && eq(&e.key)) {
            return Some(std::mem::replace(&mut e.value, value));
        }
        if self.capacity == 0 {
            self.capacity = self.initial_capacity;
        }
        let mask = self.capacity as u32 - 1;
        let in_bucket = self.entries.iter().filter(|e| e.hash & mask == h & mask).count();
        self.entries.push(Entry { key, hash: h, value });
        if in_bucket >= 8 {
            if self.capacity < 64 {
                // treeifyBin: a small table is resized instead of treeified
                self.capacity *= 2;
            } else {
                panic!("JavaMap: a HashMap bucket would be treeified; Java's order is not reproducible");
            }
        }
        if self.entries.len() > self.capacity * 3 / 4 {
            self.capacity *= 2;
        }
        None
    }

    /// The entries in `HashMap` iteration order.
    pub fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        let mask = (self.capacity.max(1) - 1) as u32;
        let mut order: Vec<&Entry<K, V>> = self.entries.iter().collect();
        order.sort_by_key(|e| e.hash & mask); // stable: insertion order within a bucket
        order.into_iter().map(|e| (&e.key, &e.value))
    }

    /// `values()` in iteration order.
    pub fn values(&self) -> impl Iterator<Item = &V> {
        self.iter().map(|(_, v)| v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integer_keys_follow_buckets() {
        let mut m: JavaMap<i32, ()> = JavaMap::default();
        for k in [17, 3, 1, 33] {
            m.put(int_hash(k), k, |x| *x == k, ());
        }
        // 16 buckets: 17 -> 1, 3 -> 3, 1 -> 1, 33 -> 1
        let keys: Vec<i32> = m.iter().map(|(k, _)| *k).collect();
        assert_eq!(keys, [17, 1, 33, 3]);
        assert!(m.get(int_hash(33), |x| *x == 33).is_some());
        assert!(m.get(int_hash(2), |x| *x == 2).is_none());
    }

    #[test]
    fn long_hash_matches_java() {
        assert_eq!(long_hash(1), 1);
        assert_eq!(long_hash(-1), 0);
        assert_eq!(long_hash(1 << 32), 1);
    }
}
