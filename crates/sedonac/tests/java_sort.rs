//! `sedonac::util::java_sort::sort_by` against `java.util.Arrays.sort(Object[],
//! Comparator)` (TimSort), including comparators that violate the contract: the
//! permutation, or the `IllegalArgumentException`, must be the JDK's.
//!
//! Expected data: `tests/data/sort/timsort.txt`, recorded by
//!
//! ```sh
//! T=$(mktemp -d) && javac -d $T crates/sedonac/tests/java/GenSort.java \
//!   && java -cp $T GenSort > crates/sedonac/tests/data/sort/timsort.txt
//! ```
//!
//! The inputs and comparators below mirror `GenSort.java` exactly.

use sedonac::util::java_sort;
use std::cmp::Ordering;

fn sign(v: i32) -> Ordering {
    v.cmp(&0)
}

fn compare(mode: i32, p: i32, q: i32) -> Ordering {
    match mode {
        0 => p.cmp(&q),
        1 => {
            if p / 10 == q / 10 {
                Ordering::Equal
            } else if p < q {
                Ordering::Less
            } else {
                Ordering::Greater
            }
        }
        2 => sign((p * 31 + q * 17) % 5 - 2),
        _ => {
            if p == 0 {
                return Ordering::Less;
            }
            if q == 0 {
                return Ordering::Greater;
            }
            if p == q {
                return Ordering::Equal;
            }
            if (p + q) % 3 == 0 {
                return Ordering::Equal;
            }
            if p < q {
                Ordering::Greater
            } else {
                Ordering::Less
            }
        }
    }
}

#[test]
fn timsort_matches_the_jdk() {
    let expected = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/sort/timsort.txt")).unwrap();
    let mut lines = expected.lines();
    let sizes = [0usize, 1, 2, 3, 7, 31, 32, 33, 47, 64, 65, 100, 257, 1000, 3000];
    for mode in 0..4i32 {
        for &n in &sizes {
            let mut seed: i64 = 1234 + mode as i64 * 1000 + n as i64;
            let mut next = |bound: i64| -> i32 {
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                (((seed as u64) >> 33) as i64 % bound) as i32
            };
            let bound = if mode == 3 { 8 } else { 1000 };
            let mut a: Vec<i32> = (0..n).map(|_| next(bound)).collect();
            let mut actual = format!("{} {}:", mode, n);
            match java_sort::sort_by(&mut a, |x, y| compare(mode, *x, *y)) {
                Ok(()) => {
                    for v in &a {
                        actual.push_str(&format!(" {}", v));
                    }
                }
                Err(e) => actual.push_str(&format!(" ERR {}", e.message())),
            }
            assert_eq!(actual, lines.next().unwrap(), "mode {} size {}", mode, n);
        }
    }
}
