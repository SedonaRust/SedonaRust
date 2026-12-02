//! `java.util.Properties` with the JDK's iteration order and `toString()`.  Owner: track (c).
//!
//! The order reaches output: `FileTransfer.start` writes the request headers onto the wire
//! in `keySet()` order, `VersionInfo.dump` prints `props` in that order, and `SoxTest`
//! prints a `Properties` with `toString()` (`{k=v, k2=v2}`).
//!
//! Since JDK 9 `Properties` keeps its entries in a `ConcurrentHashMap` created with
//! `new ConcurrentHashMap<>(8)` (a 16-bucket table) and delegates `keySet()`, `entrySet()`
//! and `toString()` to it, so the order is the `ConcurrentHashMap` one, not `Hashtable`'s:
//! buckets in ascending index `(h ^ (h >>> 16)) & 0x7fffffff & (n - 1)` with
//! `h = String.hashCode()`, insertion order inside a bucket, the table doubling once the
//! size reaches `0.75 n` (at 12 entries for 16 buckets; `HashMap` waits for 13), and a
//! resize may reorder nodes inside a bucket (`transfer`'s `lastRun` split).  For the handful
//! of keys the client uses this equals `sedona::util::java_hash_map::JavaHashMap`'s order
//! (checked with JDK 21 for 16 header-like keys); reproduce the `ConcurrentHashMap` rules
//! above and check the edge cases against the reference JDK.

use sedona::util::java::string_hash_code;

/// See the module documentation.
#[derive(Debug, Clone)]
pub struct JavaProperties {
    /// The `ConcurrentHashMap` table: one list of `(key, value)` per bucket, in node order.
    table: Vec<Vec<(String, String)>>,
    size: usize,
}

/// `ConcurrentHashMap.spread`
fn spread(key: &str) -> u32 {
    let h = string_hash_code(key) as u32;
    (h ^ (h >> 16)) & 0x7fff_ffff
}

impl Default for JavaProperties {
    /// `new Properties()`
    fn default() -> Self {
        JavaProperties::new()
    }
}

impl JavaProperties {
    /// `new Properties()`: `new ConcurrentHashMap<>(8)`, a 16-bucket table.
    pub fn new() -> JavaProperties {
        JavaProperties { table: vec![Vec::new(); 16], size: 0 }
    }

    fn bucket(&self, key: &str) -> usize {
        spread(key) as usize & (self.table.len() - 1)
    }

    /// `getProperty(key)`
    pub fn get_property(&self, key: &str) -> Option<&str> {
        self.table[self.bucket(key)].iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }

    /// `getProperty(key, def)`
    pub fn get_property_or<'a>(&'a self, key: &str, def: &'a str) -> &'a str {
        self.get_property(key).unwrap_or(def)
    }

    /// `put(key, value)` / `setProperty(key, value)`: the previous value.
    pub fn put(&mut self, key: &str, value: &str) -> Option<String> {
        let b = self.bucket(key);
        if let Some(e) = self.table[b].iter_mut().find(|(k, _)| k == key) {
            return Some(std::mem::replace(&mut e.1, value.to_string()));
        }
        self.table[b].push((key.to_string(), value.to_string()));
        self.size += 1;
        // addCount: resize once the size reaches sizeCtl (0.75 n)
        let n = self.table.len();
        if self.size >= n - (n >> 2) {
            self.resize();
        }
        None
    }

    /// `ConcurrentHashMap.transfer` to a table twice as large (bins of a single thread's
    /// transfer, high index first; the order inside each bin is what matters).
    fn resize(&mut self) {
        let n = self.table.len();
        let mut next: Vec<Vec<(String, String)>> = vec![Vec::new(); n * 2];
        for i in (0..n).rev() {
            let bin = std::mem::take(&mut self.table[i]);
            if bin.is_empty() {
                continue;
            }
            let bit = |e: &(String, String)| (spread(&e.0) as usize & n) != 0;
            // lastRun: the start of the longest tail whose nodes all have the same bit
            let mut last_run = 0;
            let mut run_bit = bit(&bin[0]);
            for (j, e) in bin.iter().enumerate().skip(1) {
                let b = bit(e);
                if b != run_bit {
                    run_bit = b;
                    last_run = j;
                }
            }
            let (mut ln, mut hn): (Vec<(String, String)>, Vec<(String, String)>) = (Vec::new(), Vec::new());
            let tail: Vec<(String, String)> = bin[last_run..].to_vec();
            if run_bit {
                hn = tail;
            } else {
                ln = tail;
            }
            // the nodes before lastRun are prepended, one by one
            for e in bin[..last_run].iter() {
                if bit(e) {
                    hn.insert(0, e.clone());
                } else {
                    ln.insert(0, e.clone());
                }
            }
            next[i] = ln;
            next[i + n] = hn;
        }
        self.table = next;
    }

    /// `remove(key)`
    pub fn remove(&mut self, key: &str) -> Option<String> {
        let b = self.bucket(key);
        let pos = self.table[b].iter().position(|(k, _)| k == key)?;
        self.size -= 1;
        Some(self.table[b].remove(pos).1)
    }

    /// `size()`
    pub fn size(&self) -> usize {
        self.size
    }

    /// `keySet()` in iteration order.
    pub fn keys(&self) -> Vec<String> {
        self.table.iter().flatten().map(|(k, _)| k.clone()).collect()
    }

    /// `entrySet()` in iteration order.
    pub fn entries(&self) -> Vec<(String, String)> {
        self.table.iter().flatten().cloned().collect()
    }
}

impl std::fmt::Display for JavaProperties {
    /// `toString()`: `{k1=v1, k2=v2}` in iteration order.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("{")?;
        for (i, (k, v)) in self.table.iter().flatten().enumerate() {
            if i > 0 {
                f.write_str(", ")?;
            }
            write!(f, "{}={}", k, v)?;
        }
        f.write_str("}")
    }
}

#[cfg(test)]
mod tests {
    use super::JavaProperties;

    /// Expected lines printed by JDK 21 (`System.out.println(p)` after the puts, then after
    /// removing the middle key and re-putting the first).
    #[test]
    fn concurrent_hash_map_order() {
        let sets: &[&[&str]] = &[
            &["fileSize", "offset"],
            &["chunkSize", "staged", "fileSize", "offset"],
            &["soxVer", "hostname", "platformId", "buildDate", "buildTime", "version"],
            &["k0", "k1", "k2", "k3", "k4", "k5", "k6", "k7", "k8", "k9", "k10", "k11", "k12", "k13", "k14", "k15", "k16", "k17", "k18", "k19", "k20", "k21", "k22", "k23", "k24", "k25", "k26", "k27", "k28", "k29"],
            &["a", "Aa", "BB", "q", "r", "s", "t", "u", "v", "w", "x", "y", "z", "AaAa", "BBBB", "AaBB", "BBAa", "zz", "yy", "xx"],
            &["Q", "A", "1", "!", "~", "abc", "abd", "abe", "xyz", "hello", "world", "one", "two", "three", "four", "five", "six", "seven"],
        ];
        let expected: &[&str] = &[
            "{offset=voffset, fileSize=vfileSize}",
            "{fileSize=again}",
            "{chunkSize=vchunkSize, offset=voffset, fileSize=vfileSize, staged=vstaged}",
            "{chunkSize=again, offset=voffset, staged=vstaged}",
            "{hostname=vhostname, buildTime=vbuildTime, soxVer=vsoxVer, platformId=vplatformId, buildDate=vbuildDate, version=vversion}",
            "{hostname=vhostname, buildTime=vbuildTime, soxVer=again, platformId=vplatformId, version=vversion}",
            "{k11=vk11, k10=vk10, k13=vk13, k12=vk12, k15=vk15, k14=vk14, k17=vk17, k16=vk16, k19=vk19, k18=vk18, k0=vk0, k1=vk1, k2=vk2, k3=vk3, k20=vk20, k4=vk4, k5=vk5, k22=vk22, k6=vk6, k21=vk21, k7=vk7, k24=vk24, k8=vk8, k23=vk23, k9=vk9, k26=vk26, k25=vk25, k28=vk28, k27=vk27, k29=vk29}",
            "{k11=vk11, k10=vk10, k13=vk13, k12=vk12, k14=vk14, k17=vk17, k16=vk16, k19=vk19, k18=vk18, k0=again, k1=vk1, k2=vk2, k3=vk3, k20=vk20, k4=vk4, k5=vk5, k22=vk22, k6=vk6, k21=vk21, k7=vk7, k24=vk24, k8=vk8, k23=vk23, k9=vk9, k26=vk26, k25=vk25, k28=vk28, k27=vk27, k29=vk29}",
            "{Aa=vAa, BB=vBB, zz=vzz, yy=vyy, xx=vxx, a=va, q=vq, r=vr, s=vs, t=vt, u=vu, v=vv, w=vw, x=vx, y=vy, z=vz, AaAa=vAaAa, BBBB=vBBBB, AaBB=vAaBB, BBAa=vBBAa}",
            "{Aa=vAa, BB=vBB, zz=vzz, yy=vyy, xx=vxx, a=again, q=vq, r=vr, s=vs, t=vt, u=vu, v=vv, w=vw, y=vy, z=vz, AaAa=vAaAa, BBBB=vBBBB, AaBB=vAaBB, BBAa=vBBAa}",
            "{A=vA, !=v!, abd=vabd, abc=vabc, six=vsix, abe=vabe, one=vone, seven=vseven, two=vtwo, three=vthree, 1=v1, Q=vQ, world=vworld, four=vfour, xyz=vxyz, hello=vhello, five=vfive, ~=v~}",
            "{A=vA, !=v!, abd=vabd, abc=vabc, six=vsix, abe=vabe, one=vone, seven=vseven, two=vtwo, three=vthree, 1=v1, Q=again, world=vworld, four=vfour, xyz=vxyz, five=vfive, ~=v~}",
        ];
        let mut lines = Vec::new();
        for set in sets {
            let mut p = JavaProperties::new();
            for k in set.iter() {
                p.put(k, &format!("v{}", k));
            }
            lines.push(p.to_string());
            p.remove(set[set.len() / 2]);
            p.put(set[0], "again");
            lines.push(p.to_string());
        }
        assert_eq!(lines, expected);
    }
}
