//! The few `printf` conversions the VM and its natives rely on, with the
//! output of the C library (glibc) the original is built against.

/// `%f` (also `%lf`): fixed notation with six decimals.
///
/// Rust's `{:.6}` produces the same digits as glibc: both convert the exact
/// binary value and round to nearest, ties to even.  The non-finite values
/// are spelled differently: glibc prints `inf`, `-inf`, `nan` and, for a NaN
/// with the sign bit set, `-nan`.
pub fn fmt_f(d: f64) -> String {
    if d.is_nan() {
        if d.is_sign_negative() { "-nan".to_string() } else { "nan".to_string() }
    } else if d.is_infinite() {
        if d < 0.0 { "-inf".to_string() } else { "inf".to_string() }
    } else {
        format!("{:.6}", d)
    }
}

/// `%d`
pub fn fmt_d(i: i32) -> String {
    i.to_string()
}

/// `%x`: the int is printed as unsigned
pub fn fmt_x(i: i32) -> String {
    format!("{:x}", i as u32)
}

/// `%lld`
pub fn fmt_lld(i: i64) -> String {
    i.to_string()
}

/// `%llx`: the long is printed as unsigned
pub fn fmt_llx(i: i64) -> String {
    format!("{:x}", i as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    // the expected values are what the C library's printf prints

    #[test]
    fn f_basic() {
        assert_eq!(fmt_f(0.0), "0.000000");
        assert_eq!(fmt_f(-0.0), "-0.000000");
        assert_eq!(fmt_f(1.0), "1.000000");
        assert_eq!(fmt_f(-1.5), "-1.500000");
        assert_eq!(fmt_f(50.0), "50.000000");
        assert_eq!(fmt_f(8.5), "8.500000");
        assert_eq!(fmt_f(123456789.0), "123456789.000000");
        assert_eq!(fmt_f(3.141592653589793), "3.141593");
        assert_eq!(fmt_f(-1e-9), "-0.000000");
        assert_eq!(fmt_f(1e-7), "0.000000");
        assert_eq!(fmt_f(0.000001), "0.000001");
        assert_eq!(fmt_f(0.9999995), "1.000000");
        assert_eq!(fmt_f(0.9999994999999999), "0.999999");
        assert_eq!(fmt_f(1.0000005), "1.000001");
        assert_eq!(fmt_f(123.4564995), "123.456500");
        assert_eq!(fmt_f(0.5e-6), "0.000000");
        assert_eq!(fmt_f(1.5e-6), "0.000002");
        assert_eq!(fmt_f(2.5e-6), "0.000003");
    }

    #[test]
    fn f_floats_are_promoted() {
        // sprintf("%f", f) with float f: the float's exact value is printed
        assert_eq!(fmt_f(7.142857f32 as f64), "7.142857");
        assert_eq!(fmt_f(428.571411f32 as f64), "428.571411");
        assert_eq!(fmt_f(0.1f32 as f64), "0.100000");
        assert_eq!(fmt_f(16777217.0f32 as f64), "16777216.000000");
        assert_eq!(fmt_f(f32::MAX as f64), "340282346638528859811704183484516925440.000000");
        assert_eq!(fmt_f(f32::MIN_POSITIVE as f64), "0.000000");
    }

    #[test]
    fn f_ties_round_to_even() {
        // exactly representable, so the 7th decimal is a true tie
        assert_eq!(fmt_f(0.0078125), "0.007812");
        assert_eq!(fmt_f(0.0234375), "0.023438");
        assert_eq!(fmt_f(-0.0078125), "-0.007812");
        assert_eq!(fmt_f(0.5f64.powi(7) * 3.0 + 1.0), "1.023438");
    }

    #[test]
    fn f_non_finite() {
        assert_eq!(fmt_f(f64::INFINITY), "inf");
        assert_eq!(fmt_f(f64::NEG_INFINITY), "-inf");
        assert_eq!(fmt_f(f64::NAN), "nan");
        assert_eq!(fmt_f(f64::from_bits(0xfff8000000000000)), "-nan");
        // Sedona's null float / double
        assert_eq!(fmt_f(f32::from_bits(0x7fc00000) as f64), "nan");
        assert_eq!(fmt_f(f64::from_bits(0x7ff8000000000000)), "nan");
    }

    #[test]
    fn f_large_doubles() {
        assert_eq!(fmt_f(1e15), "1000000000000000.000000");
        assert_eq!(fmt_f(1e22), "10000000000000000000000.000000");
        assert_eq!(fmt_f(1e23), "99999999999999991611392.000000");
        assert_eq!(fmt_f(f64::MAX).len(), 309 + 7);
        assert!(fmt_f(f64::MAX).starts_with("17976931348623157081452742373170435679807056752584"));
    }

    #[test]
    fn ints() {
        assert_eq!(fmt_d(0), "0");
        assert_eq!(fmt_d(-1), "-1");
        assert_eq!(fmt_d(i32::MIN), "-2147483648");
        assert_eq!(fmt_x(0), "0");
        assert_eq!(fmt_x(255), "ff");
        assert_eq!(fmt_x(-1), "ffffffff");
        assert_eq!(fmt_x(0xabcdef), "abcdef");
        assert_eq!(fmt_x(i32::MIN), "80000000");
        assert_eq!(fmt_lld(i64::MIN), "-9223372036854775808");
        assert_eq!(fmt_lld(1234567890123), "1234567890123");
        assert_eq!(fmt_llx(-1), "ffffffffffffffff");
        assert_eq!(fmt_llx(0x123456789abc), "123456789abc");
    }
}
