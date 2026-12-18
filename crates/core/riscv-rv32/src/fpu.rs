//! RV32F arithmetic on the host's IEEE 754 single precision.
//!
//! Results are what the RISC-V F extension specifies: NaN results are the canonical NaN
//! (0x7fc00000), min/max return the non-NaN operand and order -0 below +0, conversions to
//! integers saturate (NaN converts to the largest value), and `fclass` reports the ten classes.
//! The host rounds to nearest-even; the other rounding modes are applied where a result is an
//! integer (`fcvt.w.s`, `fcvt.wu.s`), and for arithmetic they are approximated by rounding to
//! nearest (a known discrepancy: no firmware seen selects a static mode other than RNE or RTZ,
//! and RTZ occurs only on conversions). The exception flags NV and DZ are exact; NX is set from
//! a comparison with a double-precision result, which is exact for add, subtract and multiply.

pub const CANONICAL_NAN: u32 = 0x7fc0_0000;
pub const NV: u32 = 0x10;
pub const DZ: u32 = 0x08;
pub const NX: u32 = 0x01;

fn is_snan(b: u32) -> bool { b & 0x7f80_0000 == 0x7f80_0000 && b & 0x007f_ffff != 0 && b & 0x0040_0000 == 0 }
fn is_nan(b: u32) -> bool { f32::from_bits(b).is_nan() }

/// A result and the flags it raises; NaN results become the canonical NaN.
fn finish(r: f32, exact: f64, inputs: &[u32]) -> (u32, u32) {
    let mut flags = 0;
    if inputs.iter().any(|&b| is_snan(b)) { flags |= NV; }
    if r.is_nan() {
        if !inputs.iter().any(|&b| is_nan(b)) { flags |= NV; }     // an invalid operation made the NaN
        return (CANONICAL_NAN, flags);
    }
    if r.is_finite() && (r as f64) != exact && !exact.is_nan() { flags |= NX; }
    if r.is_infinite() && exact.is_finite() { flags |= NX; }        // overflow is inexact too
    (r.to_bits(), flags)
}

pub fn add(a: u32, b: u32) -> (u32, u32) { let (x, y) = (f32::from_bits(a), f32::from_bits(b)); finish(x + y, x as f64 + y as f64, &[a, b]) }
pub fn sub(a: u32, b: u32) -> (u32, u32) { let (x, y) = (f32::from_bits(a), f32::from_bits(b)); finish(x - y, x as f64 - y as f64, &[a, b]) }
pub fn mul(a: u32, b: u32) -> (u32, u32) { let (x, y) = (f32::from_bits(a), f32::from_bits(b)); finish(x * y, x as f64 * y as f64, &[a, b]) }
pub fn div(a: u32, b: u32) -> (u32, u32) {
    let (x, y) = (f32::from_bits(a), f32::from_bits(b));
    let (r, mut flags) = finish(x / y, x as f64 / y as f64, &[a, b]);
    if y == 0.0 && x.is_finite() && x != 0.0 { flags = (flags | DZ) & !NX; }
    (r, flags)
}
pub fn sqrt(a: u32) -> (u32, u32) { let x = f32::from_bits(a); finish(x.sqrt(), (x as f64).sqrt(), &[a]) }
/// `rs1 × rs2 + rs3` with one rounding, negated as the four fused forms say.
pub fn fma(a: u32, b: u32, c: u32, negate_product: bool, negate_addend: bool) -> (u32, u32) {
    let (mut x, y, mut z) = (f32::from_bits(a), f32::from_bits(b), f32::from_bits(c));
    if negate_product { x = -x; }
    if negate_addend { z = -z; }
    let r = x.mul_add(y, z);
    let mut out = finish(r, x as f64 * y as f64 + z as f64, &[a, b, c]);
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
#[derive(Clone, Copy, emu_snap::Snap)]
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
pub fn to_int(a: u32, rm: u32, signed: bool) -> (u32, u32) {
    let x = f32::from_bits(a) as f64;
    let (lo, hi) = if signed { (i32::MIN as f64, i32::MAX as f64) } else { (0.0, u32::MAX as f64) };
    if x.is_nan() { return (if signed { i32::MAX as u32 } else { u32::MAX }, NV); }
    let r = round(x, rm);
    if r < lo { return (if signed { i32::MIN as u32 } else { 0 }, NV); }
    if r > hi { return (if signed { i32::MAX as u32 } else { u32::MAX }, NV); }
    let flags = if r != x { NX } else { 0 };
    (if signed { r as i32 as u32 } else { r as u32 }, flags)
}

/// fcvt.s.w / fcvt.s.wu (round to nearest; values above 2^24 may be inexact).
pub fn from_int(v: u32, signed: bool) -> (u32, u32) {
    let exact = if signed { v as i32 as f64 } else { v as f64 };
    let r = exact as f32;
    (r.to_bits(), if r as f64 != exact { NX } else { 0 })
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
        assert_eq!(sub(f(f32::INFINITY), f(f32::INFINITY)), (CANONICAL_NAN, NV));
        assert_eq!(add(0x7fc0_1234, f(1.0)).0, CANONICAL_NAN);
        assert_eq!(sqrt(f(-1.0)), (CANONICAL_NAN, NV));
        assert_eq!(div(f(1.0), f(0.0)), (f(f32::INFINITY), DZ));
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
        assert_eq!(from_int(-3i32 as u32, true).0, f(-3.0));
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
        assert_eq!(f32::from_bits(fma(a, b, f(-1.0), false, false).0), -(2f32.powi(-46)));
        assert_eq!(f32::from_bits(fma(f(2.0), f(3.0), f(1.0), true, true).0), -7.0);
    }
}
