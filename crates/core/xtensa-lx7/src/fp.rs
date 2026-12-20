//! Single-precision arithmetic with the NaN results of the ESP32 and ESP32-S3 FPU.
//!
//! Finite and infinite results are IEEE 754 round-to-nearest-even, which is what Rust's `f32`
//! arithmetic gives. NaNs follow the rules QEMU applies to these cores (both configurations set
//! `XCHAL_HAVE_DFPU_SINGLE_ONLY`, so `target/xtensa/overlay_tool.h` enables the DFP coprocessor
//! option: signalling NaNs exist and `use_first_nan` is off), at espressif/qemu
//! `esp-develop-9.2.2-20261109`:
//! - an invalid operation without a NaN operand gives the default NaN 0x7fc00000, positive (x86
//!   gives 0xffc00000; `fpu/softfloat-specialize.c.inc` `parts64_default_nan`);
//! - with NaN operands, two-operand operations take the second operand if it is a NaN, else the
//!   first, signalling or not (`float_2nan_prop_ba`, `target/xtensa/fpu_helper.c`
//!   `xtensa_use_first_nan`; checked against QEMU with signalling and quiet NaNs on either side);
//!   fused multiply-add takes the addend, then the second factor, then the first
//!   (`pickNaNMulAdd` for `TARGET_XTENSA`); the NaN chosen is returned quieted, sign and payload
//!   kept, and a negated product does not negate it.
//! Guess: that the silicon agrees with QEMU here; no measurement exists.
//! Not modelled: rounding modes other than nearest-even (FCR.RM) and the FSR flags.

pub const DEFAULT_NAN: u32 = 0x7fc0_0000;

#[inline]
fn is_nan(x: u32) -> bool { x & 0x7fff_ffff > 0x7f80_0000 }
#[inline]
fn quiet(x: u32) -> u32 { x | 0x0040_0000 }

#[inline]
fn pick2(a: u32, b: u32) -> u32 {
    quiet(if is_nan(b) { b } else { a })
}

#[inline]
fn binop(a: u32, b: u32, f: impl Fn(f32, f32) -> f32) -> u32 {
    if is_nan(a) || is_nan(b) { return pick2(a, b); }
    let r = f(f32::from_bits(a), f32::from_bits(b)).to_bits();
    if is_nan(r) { DEFAULT_NAN } else { r }
}

pub fn add(a: u32, b: u32) -> u32 { binop(a, b, |x, y| x + y) }
pub fn sub(a: u32, b: u32) -> u32 { binop(a, b, |x, y| x - y) }
pub fn mul(a: u32, b: u32) -> u32 { binop(a, b, |x, y| x * y) }
pub fn div(a: u32, b: u32) -> u32 { binop(a, b, |x, y| x / y) }

pub fn sqrt(a: u32) -> u32 {
    if is_nan(a) { return quiet(a); }
    let r = f32::from_bits(a).sqrt().to_bits();
    if is_nan(r) { DEFAULT_NAN } else { r }
}

/// `c + a * b`, or `c - a * b` with `neg`, rounded once (MADD.S/MSUB.S: `c` is the
/// accumulator `fr`, `a` and `b` are `fs` and `ft`).
pub fn muladd(a: u32, b: u32, c: u32, neg: bool) -> u32 {
    if is_nan(a) || is_nan(b) || is_nan(c) {
        return quiet(if is_nan(c) { c } else if is_nan(b) { b } else { a });
    }
    let x = f32::from_bits(a);
    let r = (if neg { -x } else { x }).mul_add(f32::from_bits(b), f32::from_bits(c)).to_bits();
    if is_nan(r) { DEFAULT_NAN } else { r }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_operations_give_the_positive_default_nan() {
        let inf = f32::INFINITY.to_bits();
        assert_eq!(sub(inf, inf), DEFAULT_NAN);
        assert_eq!(mul(0, inf), DEFAULT_NAN);
        assert_eq!(sqrt((-1.0f32).to_bits()), DEFAULT_NAN);
        assert_eq!(div(0, 0), DEFAULT_NAN);
    }

    #[test]
    fn nan_operands_propagate_quieted_second_first() {
        let (qa, qb, sb) = (0xffc0_1234, 0x7fc0_5678, 0x7f80_0001);
        assert_eq!(add(qa, qb), qb);
        assert_eq!(add(qa, 0), qa);
        assert_eq!(add(sb, qa), qa, "the second operand wins, signalling or not");
        assert_eq!(add(qa, sb), quiet(sb), "quieted");
        assert_eq!(muladd(qa, 0, qb, true), qb, "the addend first, not negated");
        assert_eq!(muladd(qa, 0x3f80_0000, 0, true), qa);
    }
}
