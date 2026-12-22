//! Single-precision arithmetic with every IEEE rounding mode and the exception flags, on the
//! host's IEEE 754 arithmetic: what the RISC-V cores' F extension does, and what the Xtensa
//! cores' FPU builds on (its NaN results differ: `xtensa_lx7::fp`).
//!
//! Results are what the RISC-V F extension specifies (Unprivileged ISA 20191213 ch. 11): NaN
//! results are the canonical NaN (0x7fc00000), min/max return the non-NaN operand and order -0
//! below +0, conversions to integers saturate (NaN converts to the largest value), and `fclass`
//! reports the ten classes. Every rounding mode (`rm`: 0 RNE, 1 RTZ, 2 RDN, 3 RUP, 4 RMM): the
//! host rounds to nearest-even, and the exact result's position against that (from an error-free
//! transformation in double precision) moves it one step where another mode rounds elsewhere.
//! The flags are IEEE's: NV, DZ, OF, UF (tiny after rounding, and inexact) and NX.

pub const CANONICAL_NAN: u32 = 0x7fc0_0000;
pub const NV: u32 = 0x10;
pub const DZ: u32 = 0x08;
pub const OF: u32 = 0x04;
pub const UF: u32 = 0x02;
pub const NX: u32 = 0x01;

fn is_snan(b: u32) -> bool { b & 0x7f80_0000 == 0x7f80_0000 && b & 0x007f_ffff != 0 && b & 0x0040_0000 == 0 }
fn is_nan(b: u32) -> bool { f32::from_bits(b).is_nan() }

/// The next float up (`up`) or down from `r` (finite or infinite, not NaN).
fn step(r: f32, up: bool) -> f32 {
    if r.is_infinite() { return if (r > 0.0) == up { r } else if up { f32::MIN } else { f32::MAX }; }
    if r == 0.0 { return if up { f32::from_bits(1) } else { -f32::from_bits(1) }; }
    let b = r.to_bits();
    f32::from_bits(if (r > 0.0) == up { b + 1 } else { b - 1 })
}

/// Round `exact`, of which `r` is the round-to-nearest-even result and `err` the sign and size
/// of `exact - r` (0 when exact), in mode `rm`; with the flags of the operation.
fn finish(r: f32, err: f64, exact: f64, rm: u32, inputs: &[u32]) -> (u32, u32) { finish_resid(r, err, 0.0, exact, rm, inputs) }

/// `finish` for an `exact` that is itself rounded to double: the exact value is `exact + resid`,
/// so that a half-way `err` with a residual is no tie, nor is `exact` on a tininess boundary.
fn finish_resid(r: f32, err: f64, resid: f64, exact: f64, rm: u32, inputs: &[u32]) -> (u32, u32) {
    let sticky = resid != 0.0;
    let mut flags = 0;
    if inputs.iter().any(|&b| is_snan(b)) { flags |= NV; }
    if r.is_nan() {
        if !inputs.iter().any(|&b| is_nan(b)) { flags |= NV; }     // an invalid operation made the NaN
        return (CANONICAL_NAN, flags);
    }
    // an infinite result of finite operands overflowed; the error is then that of the
    // infinity against the exact value
    let overflow = r.is_infinite() && exact.is_finite();
    let err = if overflow { if r > 0.0 { -1.0 } else { 1.0 } } else { err };
    let r = match rm {
        // toward zero: only a result above the exact one in magnitude moves (a zero stays)
        1 if err != 0.0 && r != 0.0 && (err > 0.0) != (r > 0.0) => step(r, err > 0.0),
        2 if err < 0.0 => step(r, false),
        3 if err > 0.0 => step(r, true),
        // ties away from zero: only an exact half-way case differs from ties to even
        4 if err != 0.0 && !sticky && r.is_finite() && {
            let ulp = (step(r, r >= 0.0) as f64 - r as f64).abs();
            err.abs() * 2.0 == ulp && (err > 0.0) == (exact > 0.0)
        } => step(r, err > 0.0),
        _ => r,
    };
    if err != 0.0 || overflow { flags |= NX; }
    if overflows(exact, resid, rm) { flags |= OF | NX; }
    if flags & NX != 0 && tiny_after_rounding(exact, resid, rm) { flags |= UF; }
    (r.to_bits(), flags)
}

/// Whether `exact + resid`, rounded to 24 bits in mode `rm` as if the exponent had no upper bound,
/// is above the largest finite value: IEEE 754-2008 § 7.4 (a value just above it that rounds
/// back to it does not overflow; found against QEMU).
fn overflows(exact: f64, resid: f64, rm: u32) -> bool {
    let a = exact.abs();
    let max = f32::MAX as f64;
    if !(a.is_finite() && a >= max) { return false; }
    let dir = if resid == 0.0 { 0 } else if (resid < 0.0) == (exact < 0.0) { 1 } else { -1 };
    // at the least magnitude that overflows, or just below it
    let reaches = |least: f64| a > least || a == least && dir >= 0;
    let neg = exact < 0.0;
    if rm == 1 || rm == 2 && !neg || rm == 3 && neg { reaches(2.0 * (1u128 << 127) as f64) }
    else if rm == 2 || rm == 3 { a > max || dir > 0 }
    else { reaches(max + (1u128 << 103) as f64) }
}

/// Whether `exact + resid` (`resid` far below `exact`'s last bit), rounded to 24 bits in mode
/// `rm` as if the exponent had no lower bound, is below the smallest normal: RISC-V detects
/// tininess after rounding (Unprivileged ISA 20191213 § 11.2; QEMU's softfloat default,
/// `tininess_before_rounding` false).
fn tiny_after_rounding(exact: f64, resid: f64, rm: u32) -> bool {
    let a = exact.abs();
    let min = f32::MIN_POSITIVE as f64;
    // which way the residual moves the magnitude
    let dir = if resid == 0.0 { 0 } else if (resid < 0.0) == (exact < 0.0) { 1 } else { -1 };
    if exact == 0.0 || a > min || a == min && dir >= 0 { return false; }
    if a < min / 2.0 { return true; }
    // a in [2^-127, 2^-126]: 24 bits there are steps of 2^-150
    let t = a / min * (1u32 << 24) as f64;
    let (fl, ce) = (if t == t.floor() && dir < 0 { t - 1.0 } else { t.floor() }, if t == t.ceil() && dir > 0 { t + 1.0 } else { t.ceil() });
    let half = t - t.floor() == 0.5;
    let near = |even: bool| if half && dir != 0 { if dir > 0 { ce } else { fl } } else if half { if even { if t.floor() % 2.0 == 0.0 { fl } else { ce } } else { ce } } else { t.round() };
    let neg = exact < 0.0;
    // toward zero, down, up (in magnitude: down is away from zero for a negative value)
    let up = match rm { 1 => fl, 2 => if neg { ce } else { fl }, 3 => if neg { fl } else { ce }, 4 => near(false), _ => near(true) };
    up < (1u32 << 24) as f64
}

/// The rounding error of a two-operand sum: `exact - r`, from a TwoSum in double precision,
/// the exact sum rounded to double, and what that rounding lost.
fn sum_err(x: f64, y: f64, r: f32) -> (f64, f64, f64) {
    let s = x + y;
    let bb = s - x;
    let e = (x - (s - bb)) + (y - bb);     // s + e is the exact sum
    ((s - r as f64) + e, s, e)
}

pub fn add(a: u32, b: u32, rm: u32) -> (u32, u32) {
    let (x, y) = (f32::from_bits(a), f32::from_bits(b));
    let r = x + y;
    // a sum with an infinity is exact (the TwoSum of one has NaNs)
    let (err, exact, resid) = if x.is_infinite() || y.is_infinite() { (0.0, r as f64, 0.0) } else { sum_err(x as f64, y as f64, r) };
    let r = zero_sum(r, err, x as f64, y as f64, rm);
    finish_resid(r, err, resid, exact, rm, &[a, b])
}
/// An exact zero sum of two terms that are not zeros of the same sign is -0 rounding down and +0
/// otherwise (IEEE 754-2008 § 6.3).
fn zero_sum(r: f32, err: f64, x: f64, y: f64, rm: u32) -> f32 {
    if r == 0.0 && err == 0.0 && !(x == 0.0 && y == 0.0 && x.is_sign_negative() == y.is_sign_negative()) { if rm == 2 { -0.0 } else { 0.0 } } else { r }
}
pub fn sub(a: u32, b: u32, rm: u32) -> (u32, u32) { add(a, b ^ if is_nan(b) { 0 } else { 0x8000_0000 }, rm) }
pub fn mul(a: u32, b: u32, rm: u32) -> (u32, u32) {
    let (x, y) = (f32::from_bits(a), f32::from_bits(b));
    let exact = x as f64 * y as f64;     // exact: 24 + 24 bits
    let r = x * y;
    finish(r, if r.is_finite() { exact - r as f64 } else { 0.0 }, exact, rm, &[a, b])
}
pub fn div(a: u32, b: u32, rm: u32) -> (u32, u32) {
    let (x, y) = (f32::from_bits(a), f32::from_bits(b));
    let r = x / y;
    // the remainder x - r·y is exact in double precision; the error has its sign times y's
    let err = if r.is_finite() && r != 0.0 || r == 0.0 && x != 0.0 && y.is_finite() {
        let rem = (-(r as f64)).mul_add(y as f64, x as f64);
        let e = rem / y as f64;
        // the sign matters most: keep it should the quotient underflow
        if e == 0.0 && rem != 0.0 { (rem.signum() * (y as f64).signum()) * f64::MIN_POSITIVE } else { e }
    } else { 0.0 };
    let (out, mut flags) = finish(r, err, x as f64 / y as f64, rm, &[a, b]);
    if y == 0.0 && x.is_finite() && x != 0.0 { flags = (flags | DZ) & !(NX | OF); }
    (out, flags)
}
pub fn sqrt(a: u32, rm: u32) -> (u32, u32) {
    let x = f32::from_bits(a);
    let r = x.sqrt();
    let err = if r.is_finite() && r > 0.0 { (-(r as f64)).mul_add(r as f64, x as f64) } else { 0.0 };
    // (`err` is the remainder, whose sign counts; a square root is never half-way between two floats)
    finish_resid(r, err, err, (x as f64).sqrt(), rm, &[a])
}
/// `rs1 × rs2 + rs3` with one rounding, negated as the four fused forms say.
pub fn fma(a: u32, b: u32, c: u32, negate_product: bool, negate_addend: bool, rm: u32) -> (u32, u32) {
    let (mut x, y, mut z) = (f32::from_bits(a), f32::from_bits(b), f32::from_bits(c));
    if negate_product { x = -x; }
    if negate_addend { z = -z; }
    let r = x.mul_add(y, z);
    // the product is exact in double precision, and a TwoSum makes its sum with the addend
    // exact as s + e; s - r is exact too (r is s rounded), and the last addition keeps the sign
    let p = x as f64 * y as f64;
    let (s, e) = { let s = p + z as f64; let bb = s - p; (s, (p - (s - bb)) + (z as f64 - bb)) };
    let err = if r.is_finite() { (s - r as f64) + e } else { 0.0 };
    let r = if r.is_finite() { zero_sum(r, err, p, z as f64, rm) } else { r };
    let mut out = finish_resid(r, err, e, s, rm, &[a, b, c]);
    // 0 × ∞ is invalid even when the addend is a quiet NaN
    if (x == 0.0 && y.is_infinite()) || (x.is_infinite() && y == 0.0) { out.1 |= NV; }
    out
}

pub fn min(a: u32, b: u32, max: bool) -> (u32, u32) {
    let flags = if is_snan(a) || is_snan(b) { NV } else { 0 };
    let (x, y) = (f32::from_bits(a), f32::from_bits(b));
    let r = match (x.is_nan(), y.is_nan()) {
        (true, true) => CANONICAL_NAN,
        (true, false) => b,
        (false, true) => a,
        _ if x == y => if (a >> 31 == 1) != max { a } else { b },      // -0 is below +0
        _ => if (x < y) != max { a } else { b },
    };
    (r, flags)
}

/// feq (quiet: only signalling NaNs are invalid), flt and fle (any NaN is invalid).
pub fn compare(a: u32, b: u32, op: Compare) -> (u32, u32) {
    let (x, y) = (f32::from_bits(a), f32::from_bits(b));
    let nan = x.is_nan() || y.is_nan();
    let flags = match op { Compare::Eq => if is_snan(a) || is_snan(b) { NV } else { 0 }, _ => if nan { NV } else { 0 } };
    let r = match op { Compare::Eq => x == y, Compare::Lt => x < y, Compare::Le => x <= y };
    (r as u32, flags)
}
#[derive(Clone, Copy)]
pub enum Compare { Eq, Lt, Le }

/// Round a finite value to an integer-valued float in rounding mode `rm` (0 RNE, 1 RTZ, 2 RDN,
/// 3 RUP, 4 RMM).
fn round(x: f64, rm: u32) -> f64 {
    match rm {
        1 => x.trunc(), 2 => x.floor(), 3 => x.ceil(),
        4 => x.round(),
        _ => x.round_ties_even(),
    }
}

/// fcvt.w.s / fcvt.wu.s: saturating, NaN to the largest value, NV when out of range, NX when
/// the value was not an integer.
pub fn to_int(a: u32, rm: u32, signed: bool) -> (u32, u32) { wide_to_int(f32::from_bits(a) as f64, rm, signed) }

/// `to_int` of a value in double precision.
pub fn wide_to_int(x: f64, rm: u32, signed: bool) -> (u32, u32) {
    let (lo, hi) = if signed { (i32::MIN as f64, i32::MAX as f64) } else { (0.0, u32::MAX as f64) };
    if x.is_nan() { return (if signed { i32::MAX as u32 } else { u32::MAX }, NV); }
    let r = round(x, rm);
    if r < lo { return (if signed { i32::MIN as u32 } else { 0 }, NV); }
    if r > hi { return (if signed { i32::MAX as u32 } else { u32::MAX }, NV); }
    let flags = if r != x { NX } else { 0 };
    (if signed { r as i32 as u32 } else { r as u32 }, flags)
}

/// fcvt.s.w / fcvt.s.wu (values above 2^24 may be inexact), rounded in mode `rm`.
pub fn from_int(v: u32, signed: bool, rm: u32) -> (u32, u32) {
    let exact = if signed { v as i32 as f64 } else { v as f64 };
    let r = exact as f32;
    finish(r, exact - r as f64, exact, rm, &[])
}

/// fclass.s: one bit of ten.
pub fn class(a: u32) -> u32 {
    let x = f32::from_bits(a);
    let neg = a >> 31 == 1;
    if x.is_nan() { return if is_snan(a) { 1 << 8 } else { 1 << 9 }; }
    if x.is_infinite() { return if neg { 1 } else { 1 << 7 }; }
    if x == 0.0 { return if neg { 1 << 3 } else { 1 << 4 }; }
    if x.is_subnormal() { return if neg { 1 << 2 } else { 1 << 5 }; }
    if neg { 1 << 1 } else { 1 << 6 }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn f(x: f32) -> u32 { x.to_bits() }

    #[test]
    fn nan_results_are_canonical_and_invalid_operations_flag_nv() {
        assert_eq!(sub(f(f32::INFINITY), f(f32::INFINITY), 0), (CANONICAL_NAN, NV));
        assert_eq!(add(0x7fc0_1234, f(1.0), 0).0, CANONICAL_NAN);
        assert_eq!(sqrt(f(-1.0), 0), (CANONICAL_NAN, NV));
        assert_eq!(div(f(1.0), f(0.0), 0), (f(f32::INFINITY), DZ));
    }

    #[test]
    fn min_max_prefer_numbers_and_order_signed_zeros() {
        assert_eq!(min(CANONICAL_NAN, f(2.0), false).0, f(2.0));
        assert_eq!(min(f(-0.0), f(0.0), false).0, f(-0.0));
        assert_eq!(min(f(-0.0), f(0.0), true).0, f(0.0));
        assert_eq!(min(f(1.0), f(3.0), true).0, f(3.0));
    }

    #[test]
    fn conversions_saturate_and_round_as_asked() {
        assert_eq!(to_int(f(2.5), 0, true), (2, NX));                 // ties to even
        assert_eq!(to_int(f(3.5), 0, true), (4, NX));
        assert_eq!(to_int(f(-2.7), 1, true), (-2i32 as u32, NX));     // toward zero
        assert_eq!(to_int(f(1e20), 1, true), (i32::MAX as u32, NV));
        assert_eq!(to_int(f(-1.0), 1, false), (0, NV));
        assert_eq!(to_int(CANONICAL_NAN, 1, true), (i32::MAX as u32, NV));
        assert_eq!(from_int(-3i32 as u32, true, 0).0, f(-3.0));
    }

    /// Found against QEMU (`xtensa-lx7/tests/qemu_cases.rs`): the infinity stays one and is exact.
    /// Found against QEMU (`riscv-rv32/tests/qemu_fp.rs`), rounding ties away from zero.
    #[test]
    fn ties_away_from_zero() {
        assert_eq!(div(0x2b80_8000, 0x7680_8000, 4), (1, UF | NX), "2^-150, half the least subnormal");
        assert_eq!(div(0xab80_8000, 0x7680_8000, 4), (0x8000_0001, UF | NX));
        assert_eq!(div(0x2b80_8000, 0x7680_8000, 0), (0, UF | NX), "to even it is zero");
        assert_eq!(sqrt(0x3e80_0001, 4), (0x3f00_0000, NX), "a remainder that looks like half a unit");
    }

    #[test]
    fn sums_with_infinity_are_exact() {
        for rm in 0..5 {
            assert_eq!(add(f(f32::INFINITY), f(1.0), rm), (f(f32::INFINITY), 0));
            assert_eq!(sub(2, f(f32::NEG_INFINITY), rm), (f(f32::INFINITY), 0));
            assert_eq!(fma(f(f32::INFINITY), f(-2.0), f(1.0), false, false, rm), (f(f32::NEG_INFINITY), 0));
        }
    }

    #[test]
    fn directed_rounding_and_flags() {
        let third = |rm| f32::from_bits(div(f(1.0), f(3.0), rm).0);
        assert!(third(3) > third(2) && third(1) == third(2), "1/3 rounded up, down and toward zero");
        assert_eq!(add(f(1.0), f(1e-30), 3).0, f(1.0 + f32::EPSILON), "a tiny addend still rounds up");
        assert_eq!(add(f(1.0), f(-1.0), 2).0, f(-0.0), "an exact zero sum is -0 rounding down");
        assert_eq!(fma(f(1.0), f(1.0), f(-1.0), false, false, 2).0, f(-0.0), "so is a fused one");
        assert_eq!(fma(f(-0.0), f(-0.0), f(-0.0), false, false, 2).0, f(-0.0), "+0 + -0 is -0 rounding down");
        assert_eq!(fma(f(-0.0), f(-0.0), f(-0.0), false, false, 0).0, f(0.0), "and +0 otherwise");
        // 2^-252 - 2^-126 rounded up is the largest negative subnormal: tiny after rounding,
        // although the sum in double precision is exactly -2^-126 (found against QEMU)
        let min = f32::MIN_POSITIVE.to_bits();
        assert_eq!(fma(min, min, min, false, true, 3), (0x807f_ffff, UF | NX));
        assert_eq!(fma(min, min, min, false, true, 0), (0x8080_0000, NX), "to nearest it is -2^-126, normal");
        assert_eq!(div(0x176d_82de, 0x6fd5_2fcc, 1).0, 0, "a quotient below the smallest subnormal is +0 toward zero");
        assert_eq!(div(0x176d_82de, 0x6fd5_2fcc, 3).0, 1, "and the smallest subnormal rounding up");
        assert_eq!(mul(f(f32::MAX), f(2.0), 1), (f(f32::MAX), OF | NX), "overflow toward zero stays finite");
        assert_eq!(mul(f(f32::MAX), f(2.0), 0), (f(f32::INFINITY), OF | NX));
        // -(MAX + 4.8e25) rounded up is -MAX and no overflow; rounded down it is (QEMU's flags)
        assert_eq!(fma(0xcb0b_05d8, 0x5e92_63a3, 0x7f7f_ffff, false, true, 3), (0xff7f_ffff, NX));
        assert_eq!(fma(0xcb0b_05d8, 0x5e92_63a3, 0x7f7f_ffff, false, true, 2), (0xff80_0000, OF | NX));
        assert_eq!(fma(0xcb0b_05d8, 0x5e92_63a3, 0x7f7f_ffff, false, true, 0), (0xff7f_ffff, NX));
        assert_eq!(from_int(0x0100_0001, true, 3).0, f(16777218.0));
        assert_eq!(mul(f(f32::MIN_POSITIVE), f(0.3), 0).1, UF | NX, "tiny and inexact");
        assert_eq!(mul(f(f32::MIN_POSITIVE), f(0.75), 0).1, 0, "tiny but exact: no underflow");
    }

    #[test]
    fn compare_and_class() {
        assert_eq!(compare(f(1.0), f(2.0), Compare::Lt), (1, 0));
        assert_eq!(compare(CANONICAL_NAN, f(2.0), Compare::Le), (0, NV));
        assert_eq!(compare(CANONICAL_NAN, f(2.0), Compare::Eq), (0, 0));
        assert_eq!(class(f(-0.0)), 1 << 3);
        assert_eq!(class(f(f32::INFINITY)), 1 << 7);
        assert_eq!(class(CANONICAL_NAN), 1 << 9);
    }

    #[test]
    fn fused_multiply_add_rounds_once() {
        // (1 + 2^-23) × (1 - 2^-23) = 1 - 2^-46: one rounding gives 1 - 2^-46 + (-1) exactly
        let a = f(1.0 + f32::EPSILON); let b = f(1.0 - f32::EPSILON);
        assert_eq!(f32::from_bits(fma(a, b, f(-1.0), false, false, 0).0), -(2f32.powi(-46)));
        assert_eq!(f32::from_bits(fma(f(2.0), f(3.0), f(1.0), true, true, 0).0), -7.0);
    }
}
