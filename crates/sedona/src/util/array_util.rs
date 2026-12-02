//! Port of `sedona.util.ArrayUtil`.

/// Return the concatentation of the two arrays.
pub fn concat<T: Clone>(a: &[T], b: &[T]) -> Vec<T> {
    let mut temp = Vec::with_capacity(a.len() + b.len());
    temp.extend_from_slice(a);
    temp.extend_from_slice(b);
    temp
}

/// Increase the size of the array by one element and append the specified element.
pub fn add_one(array: &[i32], elem: i32) -> Vec<i32> {
    let mut temp = Vec::with_capacity(array.len() + 1);
    temp.extend_from_slice(array);
    temp.push(elem);
    temp
}

/// Remove the specified element and return an array that is one element shorter.  If the
/// elem isn't found in the array then return array unchanged.
pub fn remove_one(array: &[i32], elem: i32) -> Vec<i32> {
    match array.iter().position(|&x| x == elem) {
        Some(i) => {
            let mut temp = Vec::with_capacity(array.len() - 1);
            temp.extend_from_slice(&array[..i]);
            temp.extend_from_slice(&array[i + 1..]);
            temp
        }
        None => array.to_vec(),
    }
}

/// Swap the integers at indices a and b.  Return array.
pub fn swap(array: &mut [i32], a: usize, b: usize) -> &mut [i32] {
    array.swap(a, b);
    array
}

/// Return string format: the elements separated by commas.
pub fn to_string(array: &[i32]) -> String {
    let mut s = String::new();
    for (i, v) in array.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s.push_str(&v.to_string());
    }
    s
}

/// Return hex string of `len` bytes starting at `off`.
pub fn to_hex(buf: &[u8], off: usize, len: usize) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(len * 2);
    for &c in &buf[off..off + len] {
        s.push(HEX[(c >> 4) as usize] as char);
        s.push(HEX[(c & 0xf) as usize] as char);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all() {
        assert_eq!(concat(&[1, 2], &[3]), vec![1, 2, 3]);
        assert_eq!(concat::<i32>(&[], &[]), Vec::<i32>::new());
        assert_eq!(add_one(&[1], 2), vec![1, 2]);
        assert_eq!(remove_one(&[1, 2, 3, 2], 2), vec![1, 3, 2]);
        assert_eq!(remove_one(&[1, 2], 9), vec![1, 2]);
        assert_eq!(remove_one(&[], 9), Vec::<i32>::new());
        let mut a = [1, 2, 3];
        swap(&mut a, 0, 2);
        assert_eq!(a, [3, 2, 1]);
        assert_eq!(to_string(&[1, -2, 3]), "1,-2,3");
        assert_eq!(to_string(&[]), "");
        assert_eq!(to_hex(&[0x00, 0xab, 0xff, 0x10], 1, 2), "abff");
    }
}
