//! `java.util.Arrays.sort(Object[], Comparator)` exactly: a port of `java.util.TimSort`
//! (the default since Java 7; `ComparableTimSort` for `Arrays.sort(Object[])` is the same
//! algorithm with natural ordering).
//!
//! Needed where a comparator is not a consistent total preorder and the result is
//! therefore algorithm-specific.  The case that reaches an output is
//! `OrderStaticInits.StaticInitComparator`: it returns 0 for two inits of the same kit
//! *and* for unrelated kits, `-1` for `compare(sys, sys)`, and the dependency order is not
//! transitive with those zeros.  The permutation it produces decides the order of the
//! `Call _sInit` ops `ImageGen.bootstrap` writes, so the scode bytes depend on it.  Rust's
//! `slice::sort_by` (driftsort / insertion sort) gives a different permutation.
//!
//! With a consistent comparator any stable sort gives the same result as TimSort, so
//! other sorts (`OrderTypes`, `FieldLayout`, `WriteMd`, ...) may keep using `sort_by`.
//!
//! Ported from the JDK 21 source: `Arrays.sort` -> `TimSort.sort` with `MIN_MERGE = 32`,
//! `countRunAndMakeAscending` (strictly descending runs are reversed), `binarySort` for
//! arrays shorter than `MIN_MERGE`, `minRunLength`, the run stack and `mergeCollapse` /
//! `mergeForceCollapse` invariants, `mergeLo` / `mergeHi` with galloping
//! (`MIN_GALLOP = 7`, adaptive `minGallop`), `gallopLeft` / `gallopRight`, and the
//! `IllegalArgumentException("Comparison method violates its general contract!")` that
//! `mergeLo` / `mergeHi` throw when they detect an inconsistent comparator (returned as
//! `Err`).

use sedona::util::Exception;
use std::cmp::Ordering;

/// This is the minimum sized sequence that will be merged.  Shorter sequences will be
/// lengthened by calling binarySort.
const MIN_MERGE: usize = 32;

/// This controls when we get *into* galloping mode.
const MIN_GALLOP: i32 = 7;

/// `Arrays.sort(a, c)`: sorts `a` in place exactly as `java.util.TimSort` does.  `cmp`
/// returns the Java comparator's sign.
pub fn sort_by<T: Clone>(a: &mut [T], cmp: impl FnMut(&T, &T) -> Ordering) -> Result<(), Exception> {
    let mut ts = TimSort { c: cmp, min_gallop: MIN_GALLOP, run_base: Vec::new(), run_len: Vec::new(), _t: std::marker::PhantomData };
    ts.sort(a)
}

fn contract_violation() -> Exception {
    Exception::new("java.lang.IllegalArgumentException", "Comparison method violates its general contract!")
}

/// `System.arraycopy` inside one array (overlap-safe like the original).
fn copy_within<T: Clone>(a: &mut [T], src: usize, dst: usize, len: usize) {
    if len == 0 || src == dst {
        return;
    }
    if src < dst {
        for i in (0..len).rev() {
            a[dst + i] = a[src + i].clone();
        }
    } else {
        for i in 0..len {
            a[dst + i] = a[src + i].clone();
        }
    }
}

struct TimSort<T, C> {
    c: C,
    min_gallop: i32,
    run_base: Vec<usize>,
    run_len: Vec<usize>,
    _t: std::marker::PhantomData<T>,
}

impl<T: Clone, C: FnMut(&T, &T) -> Ordering> TimSort<T, C> {
    fn compare(&mut self, x: &T, y: &T) -> i32 {
        match (self.c)(x, y) {
            Ordering::Less => -1,
            Ordering::Equal => 0,
            Ordering::Greater => 1,
        }
    }

    /// `TimSort.sort(a, 0, a.length, c, null, 0, 0)`
    fn sort(&mut self, a: &mut [T]) -> Result<(), Exception> {
        let hi = a.len();
        let mut lo = 0usize;
        let mut n_remaining = hi;
        if n_remaining < 2 {
            return Ok(()); // Arrays of size 0 and 1 are always sorted
        }

        // If array is small, do a "mini-TimSort" with no merges
        if n_remaining < MIN_MERGE {
            let init_run_len = self.count_run_and_make_ascending(a, lo, hi);
            self.binary_sort(a, lo, hi, lo + init_run_len);
            return Ok(());
        }

        // March over the array once, left to right, finding natural runs,
        // extending short natural runs to minRun elements, and merging runs
        // to maintain stack invariant.
        let min_run = min_run_length(n_remaining);
        loop {
            // Identify next run
            let mut run_len = self.count_run_and_make_ascending(a, lo, hi);

            // If run is short, extend to min(minRun, nRemaining)
            if run_len < min_run {
                let force = if n_remaining <= min_run { n_remaining } else { min_run };
                self.binary_sort(a, lo, lo + force, lo + run_len);
                run_len = force;
            }

            // Push run onto pending-run stack, and maybe merge
            self.run_base.push(lo);
            self.run_len.push(run_len);
            self.merge_collapse(a)?;

            // Advance to find next run
            lo += run_len;
            n_remaining -= run_len;
            if n_remaining == 0 {
                break;
            }
        }

        // Merge all remaining runs to complete sort
        self.merge_force_collapse(a)
    }

    /// Sorts the specified portion of the specified array using a binary insertion sort.
    fn binary_sort(&mut self, a: &mut [T], lo: usize, hi: usize, mut start: usize) {
        if start == lo {
            start += 1;
        }
        while start < hi {
            let pivot = a[start].clone();

            // Set left (and right) to the index where a[start] (pivot) belongs
            let mut left = lo;
            let mut right = start;
            while left < right {
                let mid = (left + right) >> 1;
                if self.compare(&pivot, &a[mid]) < 0 {
                    right = mid;
                } else {
                    left = mid + 1;
                }
            }

            // Slide elements over to make room for pivot.
            let n = start - left;
            copy_within(a, left, left + 1, n);
            a[left] = pivot;
            start += 1;
        }
    }

    /// Returns the length of the run beginning at the specified position in the specified
    /// array and reverses the run if it is descending.
    fn count_run_and_make_ascending(&mut self, a: &mut [T], lo: usize, hi: usize) -> usize {
        let mut run_hi = lo + 1;
        if run_hi == hi {
            return 1;
        }

        // Find end of run, and reverse range if descending
        run_hi += 1;
        if self.compare(&a[run_hi - 1], &a[lo]) < 0 {
            // Descending
            while run_hi < hi && self.compare(&a[run_hi], &a[run_hi - 1]) < 0 {
                run_hi += 1;
            }
            a[lo..run_hi].reverse();
        } else {
            // Ascending
            while run_hi < hi && self.compare(&a[run_hi], &a[run_hi - 1]) >= 0 {
                run_hi += 1;
            }
        }

        run_hi - lo
    }

    /// Examines the stack of runs waiting to be merged and merges adjacent runs until the
    /// stack invariants are reestablished.
    fn merge_collapse(&mut self, a: &mut [T]) -> Result<(), Exception> {
        while self.run_len.len() > 1 {
            let mut n = self.run_len.len() as isize - 2;
            let rl = |i: isize| self.run_len[i as usize];
            if (n > 0 && rl(n - 1) <= rl(n) + rl(n + 1)) || (n > 1 && rl(n - 2) <= rl(n) + rl(n - 1)) {
                if rl(n - 1) < rl(n + 1) {
                    n -= 1;
                }
            } else if n < 0 || rl(n) > rl(n + 1) {
                break; // Invariant is established
            }
            self.merge_at(a, n as usize)?;
        }
        Ok(())
    }

    /// Merges all runs on the stack until only one remains.
    fn merge_force_collapse(&mut self, a: &mut [T]) -> Result<(), Exception> {
        while self.run_len.len() > 1 {
            let mut n = self.run_len.len() - 2;
            if n > 0 && self.run_len[n - 1] < self.run_len[n + 1] {
                n -= 1;
            }
            self.merge_at(a, n)?;
        }
        Ok(())
    }

    /// Merges the two runs at stack indices i and i+1.
    fn merge_at(&mut self, a: &mut [T], i: usize) -> Result<(), Exception> {
        let mut base1 = self.run_base[i];
        let mut len1 = self.run_len[i];
        let base2 = self.run_base[i + 1];
        let mut len2 = self.run_len[i + 1];

        // Record the length of the combined runs; if i is the 3rd-last run now, also
        // slide over the last run (which isn't involved in this merge).
        self.run_len[i] = len1 + len2;
        self.run_base.remove(i + 1);
        self.run_len.remove(i + 1);

        // Find where the first element of run2 goes in run1. Prior elements in run1 can
        // be ignored (because they're already in place).
        let key = a[base2].clone();
        let k = self.gallop_right(&key, a, base1, len1, 0);
        base1 += k;
        len1 -= k;
        if len1 == 0 {
            return Ok(());
        }

        // Find where the last element of run1 goes in run2. Subsequent elements in run2
        // can be ignored (because they're already in place).
        let key = a[base1 + len1 - 1].clone();
        len2 = self.gallop_left(&key, a, base2, len2, len2 - 1);
        if len2 == 0 {
            return Ok(());
        }

        // Merge remaining runs, using tmp array with min(len1, len2) elements
        if len1 <= len2 {
            self.merge_lo(a, base1, len1, base2, len2)
        } else {
            self.merge_hi(a, base1, len1, base2, len2)
        }
    }

    /// Locates the position at which to insert the specified key into the specified sorted
    /// range; if the range contains an element equal to key, returns the index of the
    /// leftmost equal element.
    fn gallop_left(&mut self, key: &T, a: &[T], base: usize, len: usize, hint: usize) -> usize {
        let (len, hint) = (len as isize, hint as isize);
        let at = |i: isize| &a[(base as isize + i) as usize];
        let mut last_ofs: isize = 0;
        let mut ofs: isize = 1;
        if self.compare(key, at(hint)) > 0 {
            // Gallop right until a[base+hint+lastOfs] < key <= a[base+hint+ofs]
            let max_ofs = len - hint;
            while ofs < max_ofs && self.compare(key, at(hint + ofs)) > 0 {
                last_ofs = ofs;
                ofs = (ofs << 1) + 1;
                if ofs <= 0 {
                    // int overflow
                    ofs = max_ofs;
                }
            }
            if ofs > max_ofs {
                ofs = max_ofs;
            }

            // Make offsets relative to base
            last_ofs += hint;
            ofs += hint;
        } else {
            // key <= a[base + hint]
            // Gallop left until a[base+hint-ofs] < key <= a[base+hint-lastOfs]
            let max_ofs = hint + 1;
            while ofs < max_ofs && self.compare(key, at(hint - ofs)) <= 0 {
                last_ofs = ofs;
                ofs = (ofs << 1) + 1;
                if ofs <= 0 {
                    // int overflow
                    ofs = max_ofs;
                }
            }
            if ofs > max_ofs {
                ofs = max_ofs;
            }

            // Make offsets relative to base
            let tmp = last_ofs;
            last_ofs = hint - ofs;
            ofs = hint - tmp;
        }

        // Now a[base+lastOfs] < key <= a[base+ofs], so key belongs somewhere to the right
        // of lastOfs but no farther right than ofs.  Do a binary search, with invariant
        // a[base + lastOfs - 1] < key <= a[base + ofs].
        last_ofs += 1;
        while last_ofs < ofs {
            let m = last_ofs + ((ofs - last_ofs) >> 1);
            if self.compare(key, at(m)) > 0 {
                last_ofs = m + 1; // a[base + m] < key
            } else {
                ofs = m; // key <= a[base + m]
            }
        }
        ofs as usize // so a[base + ofs - 1] < key <= a[base + ofs]
    }

    /// Like gallopLeft, except that if the range contains an element equal to key,
    /// gallopRight returns the index after the rightmost equal element.
    fn gallop_right(&mut self, key: &T, a: &[T], base: usize, len: usize, hint: usize) -> usize {
        let (len, hint) = (len as isize, hint as isize);
        let at = |i: isize| &a[(base as isize + i) as usize];
        let mut ofs: isize = 1;
        let mut last_ofs: isize = 0;
        if self.compare(key, at(hint)) < 0 {
            // Gallop left until a[b+hint - ofs] <= key < a[b+hint - lastOfs]
            let max_ofs = hint + 1;
            while ofs < max_ofs && self.compare(key, at(hint - ofs)) < 0 {
                last_ofs = ofs;
                ofs = (ofs << 1) + 1;
                if ofs <= 0 {
                    // int overflow
                    ofs = max_ofs;
                }
            }
            if ofs > max_ofs {
                ofs = max_ofs;
            }

            // Make offsets relative to b
            let tmp = last_ofs;
            last_ofs = hint - ofs;
            ofs = hint - tmp;
        } else {
            // a[b + hint] <= key
            // Gallop right until a[b+hint + lastOfs] <= key < a[b+hint + ofs]
            let max_ofs = len - hint;
            while ofs < max_ofs && self.compare(key, at(hint + ofs)) >= 0 {
                last_ofs = ofs;
                ofs = (ofs << 1) + 1;
                if ofs <= 0 {
                    // int overflow
                    ofs = max_ofs;
                }
            }
            if ofs > max_ofs {
                ofs = max_ofs;
            }

            // Make offsets relative to b
            last_ofs += hint;
            ofs += hint;
        }

        // Now a[b + lastOfs] <= key < a[b + ofs], so key belongs somewhere to the right
        // of lastOfs but no farther right than ofs.  Do a binary search, with invariant
        // a[b + lastOfs - 1] <= key < a[b + ofs].
        last_ofs += 1;
        while last_ofs < ofs {
            let m = last_ofs + ((ofs - last_ofs) >> 1);
            if self.compare(key, at(m)) < 0 {
                ofs = m; // key < a[b + m]
            } else {
                last_ofs = m + 1; // a[b + m] <= key
            }
        }
        ofs as usize // so a[b + ofs - 1] <= key < a[b + ofs]
    }

    /// Merges two adjacent runs in place, in a stable fashion.  The first element of the
    /// first run must be greater than the first element of the second run, and the last
    /// element of the first run must be greater than all elements of the second run.
    /// Called only if len1 <= len2.
    fn merge_lo(&mut self, a: &mut [T], base1: usize, mut len1: usize, base2: usize, mut len2: usize) -> Result<(), Exception> {
        // Copy first run into temp array
        let tmp: Vec<T> = a[base1..base1 + len1].to_vec();
        let mut cursor1 = 0usize; // Indexes into tmp array
        let mut cursor2 = base2; // Indexes int a
        let mut dest = base1; // Indexes int a

        // Move first element of second run and deal with degenerate cases
        a[dest] = a[cursor2].clone();
        dest += 1;
        cursor2 += 1;
        len2 -= 1;
        if len2 == 0 {
            a[dest..dest + len1].clone_from_slice(&tmp[cursor1..cursor1 + len1]);
            return Ok(());
        }
        if len1 == 1 {
            copy_within(a, cursor2, dest, len2);
            a[dest + len2] = tmp[cursor1].clone(); // Last elt of run 1 to end of merge
            return Ok(());
        }

        let mut min_gallop = self.min_gallop; // Use local variable for performance
        'outer: loop {
            let mut count1: i32 = 0; // Number of times in a row that first run won
            let mut count2: i32 = 0; // Number of times in a row that second run won

            // Do the straightforward thing until (if ever) one run starts winning
            // consistently.
            loop {
                if self.compare(&a[cursor2], &tmp[cursor1]) < 0 {
                    a[dest] = a[cursor2].clone();
                    dest += 1;
                    cursor2 += 1;
                    count2 += 1;
                    count1 = 0;
                    len2 -= 1;
                    if len2 == 0 {
                        break 'outer;
                    }
                } else {
                    a[dest] = tmp[cursor1].clone();
                    dest += 1;
                    cursor1 += 1;
                    count1 += 1;
                    count2 = 0;
                    len1 -= 1;
                    if len1 == 1 {
                        break 'outer;
                    }
                }
                if (count1 | count2) >= min_gallop {
                    break;
                }
            }

            // One run is winning so consistently that galloping may be a huge win. So
            // try that, and continue galloping until (if ever) neither run appears to be
            // winning consistently anymore.
            loop {
                let key = a[cursor2].clone();
                count1 = self.gallop_right(&key, &tmp, cursor1, len1, 0) as i32;
                if count1 != 0 {
                    let n = count1 as usize;
                    a[dest..dest + n].clone_from_slice(&tmp[cursor1..cursor1 + n]);
                    dest += n;
                    cursor1 += n;
                    len1 -= n;
                    if len1 <= 1 {
                        // len1 == 1 || len1 == 0
                        break 'outer;
                    }
                }
                a[dest] = a[cursor2].clone();
                dest += 1;
                cursor2 += 1;
                len2 -= 1;
                if len2 == 0 {
                    break 'outer;
                }

                let key = tmp[cursor1].clone();
                count2 = self.gallop_left(&key, a, cursor2, len2, 0) as i32;
                if count2 != 0 {
                    let n = count2 as usize;
                    copy_within(a, cursor2, dest, n);
                    dest += n;
                    cursor2 += n;
                    len2 -= n;
                    if len2 == 0 {
                        break 'outer;
                    }
                }
                a[dest] = tmp[cursor1].clone();
                dest += 1;
                cursor1 += 1;
                len1 -= 1;
                if len1 == 1 {
                    break 'outer;
                }
                min_gallop -= 1;
                if !(count1 >= MIN_GALLOP || count2 >= MIN_GALLOP) {
                    break;
                }
            }
            if min_gallop < 0 {
                min_gallop = 0;
            }
            min_gallop += 2; // Penalize for leaving gallop mode
        } // End of "outer" loop
        self.min_gallop = if min_gallop < 1 { 1 } else { min_gallop }; // Write back to field

        if len1 == 1 {
            copy_within(a, cursor2, dest, len2);
            a[dest + len2] = tmp[cursor1].clone(); //  Last elt of run 1 to end of merge
            Ok(())
        } else if len1 == 0 {
            Err(contract_violation())
        } else {
            a[dest..dest + len1].clone_from_slice(&tmp[cursor1..cursor1 + len1]);
            Ok(())
        }
    }

    /// Like mergeLo, except that this method should be called only if len1 >= len2;
    /// mergeLo should be called if len1 <= len2.
    fn merge_hi(&mut self, a: &mut [T], base1: usize, mut len1: usize, base2: usize, mut len2: usize) -> Result<(), Exception> {
        // Copy second run into temp array
        let tmp: Vec<T> = a[base2..base2 + len2].to_vec();
        let tmp_base: isize = 0;

        let mut cursor1: isize = (base1 + len1) as isize - 1; // Indexes into a
        let mut cursor2: isize = tmp_base + len2 as isize - 1; // Indexes into tmp array
        let mut dest: isize = (base2 + len2) as isize - 1; // Indexes into a
        let u = |i: isize| i as usize;

        // Move last element of first run and deal with degenerate cases
        a[u(dest)] = a[u(cursor1)].clone();
        dest -= 1;
        cursor1 -= 1;
        len1 -= 1;
        if len1 == 0 {
            let d = u(dest - (len2 as isize - 1));
            a[d..d + len2].clone_from_slice(&tmp[u(tmp_base)..u(tmp_base) + len2]);
            return Ok(());
        }
        if len2 == 1 {
            dest -= len1 as isize;
            cursor1 -= len1 as isize;
            copy_within(a, u(cursor1 + 1), u(dest + 1), len1);
            a[u(dest)] = tmp[u(cursor2)].clone();
            return Ok(());
        }

        let mut min_gallop = self.min_gallop; // Use local variable for performance
        'outer: loop {
            let mut count1: i32 = 0; // Number of times in a row that first run won
            let mut count2: i32 = 0; // Number of times in a row that second run won

            // Do the straightforward thing until (if ever) one run appears to win
            // consistently.
            loop {
                if self.compare(&tmp[u(cursor2)], &a[u(cursor1)]) < 0 {
                    a[u(dest)] = a[u(cursor1)].clone();
                    dest -= 1;
                    cursor1 -= 1;
                    count1 += 1;
                    count2 = 0;
                    len1 -= 1;
                    if len1 == 0 {
                        break 'outer;
                    }
                } else {
                    a[u(dest)] = tmp[u(cursor2)].clone();
                    dest -= 1;
                    cursor2 -= 1;
                    count2 += 1;
                    count1 = 0;
                    len2 -= 1;
                    if len2 == 1 {
                        break 'outer;
                    }
                }
                if (count1 | count2) >= min_gallop {
                    break;
                }
            }

            // One run is winning so consistently that galloping may be a huge win. So
            // try that, and continue galloping until (if ever) neither run appears to be
            // winning consistently anymore.
            loop {
                let key = tmp[u(cursor2)].clone();
                count1 = (len1 - self.gallop_right(&key, a, base1, len1, len1 - 1)) as i32;
                if count1 != 0 {
                    let n = count1 as usize;
                    dest -= n as isize;
                    cursor1 -= n as isize;
                    len1 -= n;
                    copy_within(a, u(cursor1 + 1), u(dest + 1), n);
                    if len1 == 0 {
                        break 'outer;
                    }
                }
                a[u(dest)] = tmp[u(cursor2)].clone();
                dest -= 1;
                cursor2 -= 1;
                len2 -= 1;
                if len2 == 1 {
                    break 'outer;
                }

                let key = a[u(cursor1)].clone();
                count2 = (len2 - self.gallop_left(&key, &tmp, u(tmp_base), len2, len2 - 1)) as i32;
                if count2 != 0 {
                    let n = count2 as usize;
                    dest -= n as isize;
                    cursor2 -= n as isize;
                    len2 -= n;
                    let (d, s) = (u(dest + 1), u(cursor2 + 1));
                    a[d..d + n].clone_from_slice(&tmp[s..s + n]);
                    if len2 <= 1 {
                        // len2 == 1 || len2 == 0
                        break 'outer;
                    }
                }
                a[u(dest)] = a[u(cursor1)].clone();
                dest -= 1;
                cursor1 -= 1;
                len1 -= 1;
                if len1 == 0 {
                    break 'outer;
                }
                min_gallop -= 1;
                if !(count1 >= MIN_GALLOP || count2 >= MIN_GALLOP) {
                    break;
                }
            }
            if min_gallop < 0 {
                min_gallop = 0;
            }
            min_gallop += 2; // Penalize for leaving gallop mode
        } // End of "outer" loop
        self.min_gallop = if min_gallop < 1 { 1 } else { min_gallop }; // Write back to field

        if len2 == 1 {
            dest -= len1 as isize;
            cursor1 -= len1 as isize;
            copy_within(a, u(cursor1 + 1), u(dest + 1), len1);
            a[u(dest)] = tmp[u(cursor2)].clone(); // Move first elt of run2 to front of merge
            Ok(())
        } else if len2 == 0 {
            Err(contract_violation())
        } else {
            let d = u(dest - (len2 as isize - 1));
            a[d..d + len2].clone_from_slice(&tmp[u(tmp_base)..u(tmp_base) + len2]);
            Ok(())
        }
    }
}

/// Returns the minimum acceptable run length for an array of the specified length.
fn min_run_length(mut n: usize) -> usize {
    let mut r = 0; // Becomes 1 if any 1 bits are shifted off
    while n >= MIN_MERGE {
        r |= n & 1;
        n >>= 1;
    }
    n + r
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small deterministic PRNG (no dependency needed).
    fn lcg(seed: &mut u64) -> u64 {
        *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        *seed >> 33
    }

    #[test]
    fn sorts_like_a_stable_sort_with_a_consistent_comparator() {
        let mut seed = 42u64;
        for len in [0usize, 1, 2, 5, 31, 32, 33, 64, 100, 257, 1000, 5000] {
            let v: Vec<(u64, usize)> = (0..len).map(|i| (lcg(&mut seed) % 50, i)).collect();
            let mut a = v.clone();
            sort_by(&mut a, |x, y| x.0.cmp(&y.0)).unwrap();
            let mut b = v.clone();
            b.sort_by(|x, y| x.0.cmp(&y.0));
            assert_eq!(a, b, "len {}", len);
        }
    }

    #[test]
    fn sorts_partially_ordered_input() {
        // runs ascending and descending
        let mut a: Vec<i32> = (0..200).chain((0..200).rev()).chain(50..300).collect();
        let mut b = a.clone();
        sort_by(&mut a, |x, y| x.cmp(y)).unwrap();
        b.sort();
        assert_eq!(a, b);
    }

    #[test]
    fn min_run() {
        assert_eq!(min_run_length(31), 31);
        assert_eq!(min_run_length(32), 16);
        assert_eq!(min_run_length(33), 17);
        assert_eq!(min_run_length(64), 16);
        assert_eq!(min_run_length(65), 17);
    }
}
