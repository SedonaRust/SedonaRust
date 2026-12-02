//! Float and double arithmetic as the original 32-bit build does it.
//!
//! The reference `svm` is an i686 program built with gcc -O2, so the float
//! and double opcodes of vm.c (`sp->fval = sp->fval * (sp+1)->fval`,
//! `*(double*)(sp-1) = a + b`, ...) compile to x87 instructions: the
//! operands are loaded into 80-bit registers (`flds` / `fldl`), the
//! operation runs at the default 64-bit extended precision and the result is
//! stored back with `fstps` / `fstpl`.  That differs from the IEEE single
//! rounding a 64-bit host does in four ways, which this module reproduces:
//!
//! - an invalid operation (0/0, inf-inf, 0*inf, inf/inf) gives the x87
//!   "real indefinite", a quiet NaN with the sign bit set (0xffc00000,
//!   0xfff8000000000000), where SSE/ARM give a positive one;
//! - with two NaN operands the result is the one with the larger significand
//!   (after the load has quieted both), the positive one on a tie, whatever
//!   the operand order (qemu `float_2nan_prop_x87`, which the reference runs
//!   under, and the hardware agree); ARM returns the first operand;
//! - loading a signalling NaN quiets it, so even `-x` (`fld; fchs; fst`)
//!   quiets it;
//! - double results are rounded twice, first to the 64-bit extended
//!   significand and then to the 53-bit double (subnormal results to the
//!   double's subnormal grid).  For float the double rounding is innocuous
//!   (64 >= 2*24+2), so float results equal the IEEE ones.

/// x87 real indefinite stored as a float.
pub const F32_INDEFINITE: u32 = 0xffc0_0000;
/// x87 real indefinite stored as a double.
pub const F64_INDEFINITE: u64 = 0xfff8_0000_0000_0000;

const F32_QUIET: u32 = 0x0040_0000;
const F64_QUIET: u64 = 0x0008_0000_0000_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Add,
    Sub,
    Mul,
    Div,
}

/// A float as it is after an x87 load and store (`flds; fstps`): a
/// signalling NaN comes back quiet, every other value unchanged.
#[inline]
pub fn f32_load(bits: u32) -> u32 {
    if f32::from_bits(bits).is_nan() {
        bits | F32_QUIET
    } else {
        bits
    }
}

/// A double after `fldl; fstpl`: see [`f32_load`].
#[inline]
pub fn f64_load(bits: u64) -> u64 {
    if f64::from_bits(bits).is_nan() {
        bits | F64_QUIET
    } else {
        bits
    }
}

/// The NaN the x87 propagates from two operands of which at least one is a
/// NaN; both are quieted first, as the load does.
fn pick_nan32(a: u32, b: u32) -> u32 {
    let (an, bn) = (f32::from_bits(a).is_nan(), f32::from_bits(b).is_nan());
    let (qa, qb) = (a | F32_QUIET, b | F32_QUIET);
    match (an, bn) {
        (true, false) => qa,
        (false, true) => qb,
        _ => pick_larger(qa as u64, qb as u64, 0x7fff_ffff) as u32,
    }
}

fn pick_nan64(a: u64, b: u64) -> u64 {
    let (an, bn) = (f64::from_bits(a).is_nan(), f64::from_bits(b).is_nan());
    let (qa, qb) = (a | F64_QUIET, b | F64_QUIET);
    match (an, bn) {
        (true, false) => qa,
        (false, true) => qb,
        _ => pick_larger(qa, qb, 0x7fff_ffff_ffff_ffff),
    }
}

/// Two quiet NaNs: the one with the larger significand, the one with the
/// positive sign if the significands are equal.
fn pick_larger(qa: u64, qb: u64, mag: u64) -> u64 {
    let (ma, mb) = (qa & mag, qb & mag);
    if ma > mb {
        qa
    } else if mb > ma {
        qb
    } else if qa & !mag == 0 {
        qa
    } else {
        qb
    }
}

/// `a OP b` on floats (FloatAdd / FloatSub / FloatMul / FloatDiv).
pub fn f32_arith(op: Op, a: f32, b: f32) -> f32 {
    let r = match op {
        Op::Add => a + b,
        Op::Sub => a - b,
        Op::Mul => a * b,
        Op::Div => a / b,
    };
    if !r.is_nan() {
        // innocuous double rounding: equal to the IEEE result
        return r;
    }
    if a.is_nan() || b.is_nan() {
        f32::from_bits(pick_nan32(a.to_bits(), b.to_bits()))
    } else {
        f32::from_bits(F32_INDEFINITE)
    }
}

/// `-a` (FloatNeg): `flds; fchs; fstps`.
pub fn f32_neg(a: f32) -> f32 {
    f32::from_bits(f32_load(a.to_bits()) ^ 0x8000_0000)
}

/// `-a` (DoubleNeg): `fldl; fchs; fstpl`.
pub fn f64_neg(a: f64) -> f64 {
    f64::from_bits(f64_load(a.to_bits()) ^ 0x8000_0000_0000_0000)
}

/// `a OP b` on doubles (DoubleAdd / DoubleSub / DoubleMul / DoubleDiv),
/// rounded to the 64-bit extended significand first, then to double.
pub fn f64_arith(op: Op, a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        return f64::from_bits(pick_nan64(a.to_bits(), b.to_bits()));
    }
    let r = match op {
        Op::Add => a + b,
        Op::Sub => a - b,
        Op::Mul => a * b,
        Op::Div => a / b,
    };
    if r.is_nan() {
        return f64::from_bits(F64_INDEFINITE);
    }
    // infinities and zeros as operands give exact results (inf, 0, the
    // other operand): only finite nonzero operands are rounded
    if !a.is_finite() || !b.is_finite() || a == 0.0 || b == 0.0 {
        return r;
    }
    let (sa, ma, ea) = decompose(a);
    let (mut sb, mb, eb) = decompose(b);
    let (neg, sig, exp) = match op {
        Op::Add | Op::Sub => {
            if op == Op::Sub {
                sb = !sb;
            }
            match exact_sum(sa, ma, ea, sb, mb, eb) {
                Some(t) => t,
                // exact cancellation: +0 in round to nearest
                None => return 0.0,
            }
        }
        Op::Mul => (sa ^ sb, ma as u128 * mb as u128, ea + eb),
        Op::Div => {
            // normalize both significands to 53 bits so the quotient has
            // at least 74 bits; the remainder is jammed into the lsb
            let (ma, ea) = normalize(ma, ea);
            let (mb, eb) = normalize(mb, eb);
            let n = (ma as u128) << 74;
            let q = n / mb as u128;
            let sticky = (n % mb as u128 != 0) as u128;
            (sa ^ sb, q | sticky, ea - eb - 74)
        }
    };
    let (sig64, exp64) = round_to_extended(sig, exp);
    to_double(neg, sig64, exp64)
}

/// sign, significand and exponent with |x| = m * 2^e
fn decompose(x: f64) -> (bool, u64, i32) {
    let bits = x.to_bits();
    let neg = bits >> 63 != 0;
    let e = ((bits >> 52) & 0x7ff) as i32;
    let f = bits & ((1u64 << 52) - 1);
    if e == 0 {
        (neg, f, -1074)
    } else {
        (neg, f | (1u64 << 52), e - 1075)
    }
}

fn normalize(m: u64, e: i32) -> (u64, i32) {
    let shift = m.leading_zeros() as i32 - 11;
    (m << shift, e - shift)
}

/// The exact sum (or, with jamming, one which rounds the same) of two
/// finite nonzero doubles, or None if it is exactly zero.
fn exact_sum(sa: bool, ma: u64, ea: i32, sb: bool, mb: u64, eb: i32) -> Option<(bool, u128, i32)> {
    // make a the operand with the larger exponent
    let ((sa, ma, ea), (sb, mb, eb)) = if ea >= eb { ((sa, ma, ea), (sb, mb, eb)) } else { ((sb, mb, eb), (sa, ma, ea)) };
    let d = (ea - eb) as u32;
    let (x, y, exp) = if d <= 64 {
        ((ma as u128) << d, mb as u128, eb)
    } else {
        // a is normal here (a subnormal a has the minimum exponent), so x
        // has at least 117 bits and the jammed bit is far below the
        // rounding position
        let s = d - 64;
        let y = if s >= 64 { 0 } else { (mb >> s) as u128 };
        let sticky = s >= 64 || mb & ((1u64 << s) - 1) != 0;
        ((ma as u128) << 64, y | sticky as u128, ea - 64)
    };
    if sa == sb {
        Some((sa, x + y, exp))
    } else if x > y {
        Some((sa, x - y, exp))
    } else if y > x {
        Some((sb, y - x, exp))
    } else {
        None
    }
}

/// Round `sig * 2^exp` (sig != 0) to nearest even with a 64-bit significand.
/// The extended exponent range covers every result of two doubles.
fn round_to_extended(sig: u128, exp: i32) -> (u64, i32) {
    let n = 128 - sig.leading_zeros() as i32;
    if n <= 64 {
        return (sig as u64, exp);
    }
    let shift = (n - 64) as u32;
    let (keep, up) = round_shift(sig, shift);
    let mut keep = keep + up as u128;
    let mut exp = exp + shift as i32;
    if keep >> 64 != 0 {
        keep >>= 1;
        exp += 1;
    }
    (keep as u64, exp)
}

/// `sig >> shift` and whether round to nearest even rounds it up.
fn round_shift(sig: u128, shift: u32) -> (u128, bool) {
    if shift == 0 {
        return (sig, false);
    }
    if shift > 128 {
        return (0, false);
    }
    let keep = if shift == 128 { 0 } else { sig >> shift };
    let rem = if shift == 128 { sig } else { sig & ((1u128 << shift) - 1) };
    let half = 1u128 << (shift - 1);
    (keep, rem > half || (rem == half && keep & 1 == 1))
}

/// `fstpl`: round `sig * 2^exp` (sig != 0) to a double.
fn to_double(neg: bool, sig: u64, exp: i32) -> f64 {
    let sign = (neg as u64) << 63;
    let n = 64 - sig.leading_zeros() as i32;
    let top = exp + n - 1; // exponent of the leading bit
    if top > 1023 {
        return f64::from_bits(sign | 0x7ff0_0000_0000_0000);
    }
    // exponent of the last significand bit the double keeps
    let ulp = (top - 52).max(-1074);
    let shift = ulp - exp;
    let mut m: u64 = if shift <= 0 {
        sig << (-shift)
    } else {
        let (keep, up) = round_shift(sig as u128, shift as u32);
        (keep + up as u128) as u64
    };
    let mut ulp = ulp;
    if m == 0 {
        return f64::from_bits(sign);
    }
    if m >> 53 != 0 {
        m >>= 1;
        ulp += 1;
    }
    if m >> 52 == 0 {
        // subnormal (ulp is -1074 here)
        return f64::from_bits(sign | m);
    }
    let biased = (ulp + 1075) as u64;
    if biased >= 0x7ff {
        return f64::from_bits(sign | 0x7ff0_0000_0000_0000);
    }
    f64::from_bits(sign | (biased << 52) | (m & ((1u64 << 52) - 1)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(bits: u64) -> f64 {
        f64::from_bits(bits)
    }

    #[test]
    fn invalid_operations_give_negative_indefinite() {
        assert_eq!(f32_arith(Op::Div, 0.0, 0.0).to_bits(), 0xffc0_0000);
        assert_eq!(f32_arith(Op::Sub, f32::INFINITY, f32::INFINITY).to_bits(), 0xffc0_0000);
        assert_eq!(f32_arith(Op::Mul, 0.0, f32::INFINITY).to_bits(), 0xffc0_0000);
        assert_eq!(f64_arith(Op::Div, 0.0, 0.0).to_bits(), 0xfff8_0000_0000_0000);
        assert_eq!(f64_arith(Op::Div, f64::INFINITY, -f64::INFINITY).to_bits(), 0xfff8_0000_0000_0000);
        assert_eq!(f64_arith(Op::Add, f64::INFINITY, -f64::INFINITY).to_bits(), 0xfff8_0000_0000_0000);
    }

    #[test]
    fn nan_operands_propagate_like_x87() {
        let (a, b) = (f32::from_bits(0x7fc0_0001), f32::from_bits(0x7fc0_0002));
        assert_eq!(f32_arith(Op::Add, a, b).to_bits(), 0x7fc0_0002);
        assert_eq!(f32_arith(Op::Add, b, a).to_bits(), 0x7fc0_0002);
        // signalling NaNs are quieted first
        let s = f32::from_bits(0x7f80_0003);
        assert_eq!(f32_arith(Op::Mul, s, a).to_bits(), 0x7fc0_0003);
        assert_eq!(f32_arith(Op::Mul, 1.0, s).to_bits(), 0x7fc0_0003);
        // equal significands: the positive one
        assert_eq!(f32_arith(Op::Sub, f32::from_bits(0xffc0_0000), f32::from_bits(0x7fc0_0000)).to_bits(), 0x7fc0_0000);
        assert_eq!(f64_arith(Op::Add, d(0x7ff8_0000_0000_0001), d(0xfff8_0000_0000_0002)).to_bits(), 0xfff8_0000_0000_0002);
        assert_eq!(f64_arith(Op::Div, 2.0, d(0x7ff0_0000_0000_0001)).to_bits(), 0x7ff8_0000_0000_0001);
    }

    #[test]
    fn neg_quiets_signalling_nan() {
        assert_eq!(f32_neg(f32::from_bits(0x7f80_0001)).to_bits(), 0xffc0_0001);
        assert_eq!(f64_neg(d(0x7ff0_0000_0000_0001)).to_bits(), 0xfff8_0000_0000_0001);
        assert_eq!(f32_neg(1.5).to_bits(), (-1.5f32).to_bits());
        assert_eq!(f64_neg(0.0).to_bits(), 0x8000_0000_0000_0000);
    }

    #[test]
    fn doubles_are_rounded_twice() {
        // the auditor's case, checked against the i686 build under qemu
        assert_eq!(f64_arith(Op::Add, 1.0, d(0x3CA0_0000_0000_0001)).to_bits(), 0x3ff0_0000_0000_0000);
        assert_eq!(1.0f64 + d(0x3CA0_0000_0000_0001), d(0x3ff0_0000_0000_0001));
        // subtraction of the same rounds the other way
        assert_eq!(f64_arith(Op::Sub, -1.0, d(0x3CA0_0000_0000_0001)).to_bits(), 0xbff0_0000_0000_0000);
    }

    #[test]
    fn agrees_with_ieee_where_double_rounding_is_harmless() {
        // a small LCG over interesting bit patterns: whenever the IEEE
        // result's rounding error is not within 2^-11 ulp of a tie, both
        // roundings agree, so compare just those
        let mut x: u64 = 0x1234_5678_9abc_def1;
        let mut next = || {
            x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            x
        };
        let mut checked = 0;
        for _ in 0..200_000 {
            let a = d(next() & 0x7fff_ffff_ffff_ffff | (next() & 0x8000_0000_0000_0000));
            let b = d(next());
            if !a.is_finite() || !b.is_finite() {
                continue;
            }
            for op in [Op::Add, Op::Sub, Op::Mul, Op::Div] {
                let ieee = match op {
                    Op::Add => a + b,
                    Op::Sub => a - b,
                    Op::Mul => a * b,
                    Op::Div => a / b,
                };
                let x87 = f64_arith(op, a, b);
                if ieee.is_nan() {
                    continue;
                }
                if ieee.to_bits() != x87.to_bits() {
                    // a difference must be one ulp, towards an even result
                    let diff = (ieee.to_bits() as i64 - x87.to_bits() as i64).abs();
                    assert_eq!(diff, 1, "{op:?} {a:e} {b:e}: {ieee:e} vs {x87:e}");
                    assert_eq!(x87.to_bits() & 1, 0, "{op:?} {a:e} {b:e}");
                } else {
                    checked += 1;
                }
            }
        }
        assert!(checked > 100_000);
        // exact cases
        assert_eq!(f64_arith(Op::Add, 0.1, 0.2), 0.1 + 0.2);
        assert_eq!(f64_arith(Op::Mul, 3.0, 7.0), 21.0);
        assert_eq!(f64_arith(Op::Div, 1.0, 3.0), 1.0 / 3.0);
        assert_eq!(f64_arith(Op::Sub, 5.0, 5.0).to_bits(), 0);
        assert_eq!(f64_arith(Op::Add, -0.0, -0.0).to_bits(), 0x8000_0000_0000_0000);
        assert_eq!(f64_arith(Op::Mul, f64::MAX, 2.0), f64::INFINITY);
        assert_eq!(f64_arith(Op::Mul, -f64::MAX, 2.0), f64::NEG_INFINITY);
        assert_eq!(f64_arith(Op::Mul, f64::MIN_POSITIVE, 0.5).to_bits(), 1u64 << 51);
        assert_eq!(f64_arith(Op::Div, d(1), 4.0).to_bits(), 0);
        assert_eq!(f64_arith(Op::Div, d(3), 4.0).to_bits(), 1);
        assert_eq!(f64_arith(Op::Add, d(1), d(2)).to_bits(), 3);
        assert_eq!(f64_arith(Op::Add, 1e300, 1e-300), 1e300);
        assert_eq!(f64_arith(Op::Sub, 1e300, 1e-300), 1e300);
        // just below a tie at the binade boundary: IEEE gives 1-2^-53, the
        // x87 rounds to the tie 1-2^-54 first and then to even, 1.0
        assert_eq!(1.0 - d(0x3c90_0000_0000_0001), d(0x3fef_ffff_ffff_ffff));
        assert_eq!(f64_arith(Op::Sub, 1.0, d(0x3c90_0000_0000_0001)).to_bits(), 0x3ff0_0000_0000_0000);
    }
}
