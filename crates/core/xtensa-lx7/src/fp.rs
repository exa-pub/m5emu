//! The FPU of the ESP32 and ESP32-S3: `emu_core::softfp` with FCR's rounding mode, the sticky
//! flags of FSR and these cores' NaN results, as QEMU has them (`target/xtensa/fpu_helper.c`, at
//! espressif/qemu `esp-develop-9.2.2-20261109`).
//!
//! FCR.RM (bits 1:0): 0 to nearest even, 1 toward zero, 2 toward +∞, 3 toward -∞. FSR (bits
//! 11:7): invalid, division by zero, overflow, underflow, inexact (`wur_fpu_fcr`, `rur_fpu_fsr`).
//! NaNs follow the rules QEMU applies to these cores (both configurations set
//! `XCHAL_HAVE_DFPU_SINGLE_ONLY`, so `target/xtensa/overlay_tool.h` enables the DFP coprocessor
//! option: signalling NaNs exist and `use_first_nan` is off):
//! - an invalid operation without a NaN operand gives the default NaN 0x7fc00000, positive (x86
//!   gives 0xffc00000; `fpu/softfloat-specialize.c.inc` `parts64_default_nan`);
//! - with NaN operands, two-operand operations take the second operand if it is a NaN, else the
//!   first, signalling or not (`float_2nan_prop_ba`, `xtensa_use_first_nan`);
//!   fused multiply-add takes the addend, then the second factor, then the first
//!   (`pickNaNMulAdd` for `TARGET_XTENSA`); the NaN chosen is returned quieted, sign and payload
//!   kept, and a negated product does not negate it.
//! Guess: that the silicon agrees with QEMU here; no measurement exists.
use emu_core::softfp;

pub const DEFAULT_NAN: u32 = 0x7fc0_0000;
/// FSR.I, the inexact flag.
pub const INEXACT: u32 = 1 << 7;

/// Magnitudes (as bits) from 2^-125 up to, not including, infinity: `PLAIN_MIN + 0..PLAIN_SPAN`.
pub const PLAIN_MIN: u32 = 0x0100_0000;
pub const PLAIN_SPAN: u32 = 0x7f80_0000 - PLAIN_MIN;

/// The rounding mode and the sticky flags an operation works with.
pub struct Env<'a> { pub fcr: u32, pub fsr: &'a mut u32 }

#[inline]
fn is_nan(x: u32) -> bool { x & 0x7fff_ffff > 0x7f80_0000 }
#[inline]
fn quiet(x: u32) -> u32 { x | 0x0040_0000 }

/// The NaN a two-operand operation returns for its operands.
#[inline]
fn pick2(a: u32, b: u32) -> u32 { if is_nan(b) { quiet(b) } else if is_nan(a) { quiet(a) } else { DEFAULT_NAN } }

impl Env<'_> {
    /// FCR's mode as `softfp` numbers it.
    #[inline]
    fn rm(&self) -> u32 { match self.fcr & 3 { 2 => 3, 3 => 2, rm => rm } }

    /// Whether the host's own result is the core's, flags included: rounding to nearest, a
    /// finite result clear of the subnormals, and the inexact flag, the only one such an
    /// operation can raise, already set. (The JIT makes the same test.)
    #[inline]
    fn host_suffices(&self, r: f32) -> bool { self.fcr & 3 == 0 && *self.fsr & INEXACT != 0 && (r.to_bits() & 0x7fff_ffff).wrapping_sub(PLAIN_MIN) < PLAIN_SPAN }

    #[inline]
    fn finish(&mut self, (r, flags): (u32, u32), nan: u32) -> u32 {
        *self.fsr |= flags << 7;
        if is_nan(r) { nan } else { r }
    }

    pub fn add(&mut self, a: u32, b: u32) -> u32 {
        let r = f32::from_bits(a) + f32::from_bits(b);
        if self.host_suffices(r) { return r.to_bits(); }
        let rm = self.rm();
        self.finish(softfp::add(a, b, rm), pick2(a, b))
    }
    pub fn sub(&mut self, a: u32, b: u32) -> u32 {
        let r = f32::from_bits(a) - f32::from_bits(b);
        if self.host_suffices(r) { return r.to_bits(); }
        let rm = self.rm();
        self.finish(softfp::sub(a, b, rm), pick2(a, b))
    }
    pub fn mul(&mut self, a: u32, b: u32) -> u32 {
        let r = f32::from_bits(a) * f32::from_bits(b);
        if self.host_suffices(r) { return r.to_bits(); }
        let rm = self.rm();
        self.finish(softfp::mul(a, b, rm), pick2(a, b))
    }
    pub fn div(&mut self, a: u32, b: u32) -> u32 { let rm = self.rm(); self.finish(softfp::div(a, b, rm), pick2(a, b)) }
    pub fn sqrt(&mut self, a: u32) -> u32 { let rm = self.rm(); self.finish(softfp::sqrt(a, rm), pick2(a, a)) }

    /// `c + a * b`, or `c - a * b` with `neg`, rounded once (MADD.S/MSUB.S: `c` is the
    /// accumulator `fr`, `a` and `b` are `fs` and `ft`).
    pub fn muladd(&mut self, a: u32, b: u32, c: u32, neg: bool) -> u32 {
        let rm = self.rm();
        let nan = if is_nan(c) { quiet(c) } else { pick2(a, b) };
        self.finish(softfp::fma(a, b, c, neg, false, rm), nan)
    }

    /// MADDN.S, the step of the division, reciprocal and square-root sequences: `muladd` rounded to
    /// nearest whatever FCR says, raising no flag.
    pub fn muladd_nearest(a: u32, b: u32, c: u32) -> u32 { Env { fcr: 0, fsr: &mut 0 }.muladd(a, b, c, false) }

    /// RECIP0.S: 1/`a` to about 7 bits, the seed `__recipsf2` of libgcc refines with two Newton
    /// steps to within one unit in the last place.
    pub fn recip0(&mut self, a: u32) -> u32 {
        let x = f32::from_bits(a);
        if is_nan(a) { return self.finish((a, 0), quiet(a)); }
        if x == 0.0 { *self.fsr |= softfp::DZ << 7; }
        if x == 0.0 || x.is_infinite() { return (1.0 / x).to_bits(); }
        seed(x as f64, 1.0, |m| 1.0 / m).copysign(x).to_bits()
    }
    /// RSQRT0.S: 1/√`a` to about 7 bits, likewise (`__rsqrtsf2`).
    pub fn rsqrt0(&mut self, a: u32) -> u32 {
        let x = f32::from_bits(a);
        if is_nan(a) { return self.finish((a, 0), quiet(a)); }
        if x < 0.0 { *self.fsr |= softfp::NV << 7; return DEFAULT_NAN; }
        if x == 0.0 { *self.fsr |= softfp::DZ << 7; return f32::INFINITY.copysign(x).to_bits(); }
        if x.is_infinite() { return 0; }
        seed(x as f64, 2.0, |m| 1.0 / m.sqrt()).to_bits()
    }

    /// ROUND.S, TRUNC.S, FLOOR.S, CEIL.S (`rm` as `softfp` numbers it) of `a` × 2^`scale`:
    /// saturating, and a NaN converts to the largest positive integer.
    pub fn to_i32(&mut self, a: u32, scale: u32, rm: u32) -> u32 {
        let (r, flags) = softfp::wide_to_int(f32::from_bits(a) as f64 * (1u64 << scale) as f64, rm, true);
        *self.fsr |= flags << 7;
        r
    }
    /// UTRUNC.S as QEMU's `ftoui_s` gives it: a NaN or a value too large saturates to all ones; a
    /// negative value converts as a signed one (so -1.0 gives 0xffffffff), and is invalid unless
    /// it truncates to zero.
    pub fn to_u32(&mut self, a: u32, scale: u32) -> u32 {
        let x = f32::from_bits(a) as f64 * (1u64 << scale) as f64;
        let negative = x < 0.0;
        let (r, flags) = softfp::wide_to_int(x, 1, negative);
        *self.fsr |= if negative && r != 0 { softfp::NV } else { flags } << 7;
        r
    }

    /// FLOAT.S and UFLOAT.S: the integer rounded, then divided by 2^`scale` (which is exact).
    pub fn from_int(&mut self, v: u32, signed: bool, scale: u32) -> u32 {
        let rm = self.rm();
        let (r, flags) = softfp::from_int(v, signed, rm);
        *self.fsr |= flags << 7;
        (f32::from_bits(r) / (1u64 << scale) as f32).to_bits()
    }

    /// The compares: whether `a` is unordered with, equal to, less than `b`. OLT.S and OLE.S are
    /// invalid for any NaN (`signalling`), the others only for a signalling one (`float32_lt` against
    /// `float32_compare_quiet` in QEMU).
    pub fn compare(&mut self, a: u32, b: u32, signalling: bool) -> Option<std::cmp::Ordering> {
        let snan = |x: u32| is_nan(x) && x & 0x0040_0000 == 0;
        if snan(a) || snan(b) || signalling && (is_nan(a) || is_nan(b)) { *self.fsr |= softfp::NV << 7; }
        f32::from_bits(a).partial_cmp(&f32::from_bits(b))
    }
}

/// A table seed of `f` at |`x`|: 7 fraction bits of the operand, scaled to [1, 2^`octaves`), select
/// `f` of the middle of their interval, to 8 bits. The size is the ISA summary's ("the first
/// eight bits"); the entries themselves are a guess, which the Newton steps after it hide.
fn seed(x: f64, octaves: f64, f: impl Fn(f64) -> f64) -> f32 {
    let x = x.abs();
    let e = (x.log2() / octaves).floor() * octaves;
    let m = x / e.exp2();
    let unit = m.log2().floor().exp2();
    let middle = unit * (1.0 + ((m / unit - 1.0) * 128.0).floor() / 128.0 + 1.0 / 256.0);
    let y = f(middle);
    let step = (y.log2().floor() - 7.0).exp2();
    ((y / step).round() * step * (-e / octaves).exp2()) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One operation with FCR and a clear FSR; the result and the flags it left.
    fn with(fcr: u32, f: impl Fn(&mut Env) -> u32) -> (u32, u32) { let mut fsr = 0; let r = f(&mut Env { fcr, fsr: &mut fsr }); (r, fsr >> 7) }

    #[test]
    fn invalid_operations_give_the_positive_default_nan() {
        let inf = f32::INFINITY.to_bits();
        assert_eq!(with(0, |e| e.sub(inf, inf)), (DEFAULT_NAN, 0x10));
        assert_eq!(with(0, |e| e.mul(0, inf)), (DEFAULT_NAN, 0x10));
        assert_eq!(with(0, |e| e.sqrt((-1.0f32).to_bits())), (DEFAULT_NAN, 0x10));
        assert_eq!(with(0, |e| e.div(0, 0)), (DEFAULT_NAN, 0x10));
    }

    #[test]
    fn nan_operands_propagate_quieted_second_first() {
        let (qa, qb, sb) = (0xffc0_1234, 0x7fc0_5678, 0x7f80_0001);
        assert_eq!(with(0, |e| e.add(qa, qb)), (qb, 0));
        assert_eq!(with(0, |e| e.add(qa, 0)), (qa, 0));
        assert_eq!(with(0, |e| e.add(sb, qa)), (qa, 0x10), "the second operand wins, signalling or not");
        assert_eq!(with(0, |e| e.add(qa, sb)), (quiet(sb), 0x10), "quieted");
        assert_eq!(with(0, |e| e.muladd(qa, 0, qb, true)).0, qb, "the addend first, not negated");
        assert_eq!(with(0, |e| e.muladd(qa, 0x3f80_0000, 0, true)).0, qa);
    }

    /// Expected values from QEMU (`tests/qemu_cases.rs`).
    #[test]
    fn rounding_modes_and_flags() {
        let one_third = |fcr| with(fcr, |e| e.div(1f32.to_bits(), 3f32.to_bits()));
        assert_eq!([0, 1, 2, 3].map(one_third), [(0x3eaa_aaab, 1), (0x3eaa_aaaa, 1), (0x3eaa_aaab, 1), (0x3eaa_aaaa, 1)]);
        assert_eq!(with(0, |e| e.div(1f32.to_bits(), 0)), (f32::INFINITY.to_bits(), 8));
        assert_eq!(with(0, |e| e.to_u32((-5.0f32).to_bits(), 0)), (-5i32 as u32, 0x10));
        assert_eq!(with(2, |e| e.from_int(0x0100_0001, true, 0)), (16777218f32.to_bits(), 1));
    }
    /// libgcc's `__recipsf2` and `__rsqrtsf2` (esp-14.2.0) must come within the ISA summary's error
    /// bounds of the exact values, one and two units in the last place.
    #[test]
    fn newton_sequences_converge() {
        let mut x = 0x1234_5678u32;
        for _ in 0..200_000 {
            x ^= x << 13; x ^= x >> 17; x ^= x << 5;
            let a = (x & 0x7fff_ffff) % 0x6000_0000 + 0x1000_0000;     // normal, and so is its reciprocal
            let mut fsr = 0;
            let mut e = Env { fcr: 0, fsr: &mut fsr };
            let (one, half) = (1f32.to_bits(), 0.5f32.to_bits());
            let mut y = e.recip0(a);
            for _ in 0..2 { let r = e.muladd(a, y, one, true); y = Env::muladd_nearest(y, r, y); }
            let exact = (1.0 / f32::from_bits(a) as f64) as f32;
            assert!(y.abs_diff(exact.to_bits()) <= 1, "1/{a:08x}: {y:08x}, exact {:08x}", exact.to_bits());
            let mut y = e.rsqrt0(a);
            for _ in 0..2 { let (p, h) = (e.mul(a, y), e.mul(half, y)); let r = e.muladd(p, y, one, true); y = Env::muladd_nearest(h, r, y); }
            let exact = (1.0 / (f32::from_bits(a) as f64).sqrt()) as f32;
            assert!(y.abs_diff(exact.to_bits()) <= 2, "1/sqrt({a:08x}): {y:08x}, exact {:08x}", exact.to_bits());
        }
        assert_eq!(with(0, |e| e.recip0(0x8000_0000)), (f32::NEG_INFINITY.to_bits(), 8));
        assert_eq!(with(0, |e| e.rsqrt0((-1.0f32).to_bits())), (DEFAULT_NAN, 0x10));
    }
}
