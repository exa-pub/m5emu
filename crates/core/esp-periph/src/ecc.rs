//! The elliptic-curve accelerator (ECC_MULT) of the C5, C6, P4 and S31: point multiplication,
//! point verification and arithmetic modulo the curve's prime or order, on P-192, P-256 and, on the
//! C5 and S31, P-384. mbedTLS puts every multiplication on these curves through it
//! (`CONFIG_MBEDTLS_HARDWARE_ECC`), so a TLS handshake needs it. Registers from `soc/ecc_mult_reg.h`;
//! which memory holds which operand and result from ESP-IDF's `hal/ecc_hal.c` and its `ecc_ll.h`.
//!
//! A calculation is over at once. A result in Jacobian coordinates is a correct one with Z = 1;
//! silicon's has another Z, which follows from its undocumented order of additions. SM2 is not
//! modelled (its calculations end with a zero result).
use crate::crypto::{bn_mod, bn_modexp, bn_mul};
use crate::{Device, RegRam, WriteEffect};

type N = Vec<u32>;

/// Where a chip has the fields of CONF (0x1c) and the operand memories (from 0x100).
#[derive(Clone, Copy, emu_snap::Snap)]
pub struct EccLayout {
    /// KEY_LENGTH [2..], MOD_BASE (None: always the order), WORK_MODE [..], VERIFICATION_RESULT
    pub key_bits: u32, pub mod_base: Option<u32>, pub mode: (u32, u32), pub verified: u32,
    /// bytes from one operand memory to the next: K, PX, PY and, where there are six, QX, QY, QZ
    pub stride: u32,
}
pub const ECC_C6: EccLayout = EccLayout { key_bits: 1, mod_base: None, mode: (5, 7), verified: 8, stride: 0x20 };
/// The P4 before revision 3; from then on it has the C5's
/// ([ecc_mult_reg.h](https://github.com/espressif/esp-idf/blob/bd705822bf0032c862422c999a8ef7d89bdff617/components/soc/esp32p4/register/hw_ver3/soc/ecc_mult_reg.h#L64-L204)).
pub const ECC_P4: EccLayout = EccLayout { key_bits: 1, mod_base: Some(3), mode: (4, 0xf), verified: 29, stride: 0x20 };
pub const ECC_C5: EccLayout = EccLayout { key_bits: 2, mod_base: Some(4), mode: (5, 0xf), verified: 29, stride: 0x30 };

const START: u32 = 1 << 0;
const RESET: u32 = 1 << 1;
const K: usize = 0;
const PX: usize = 1;
const PY: usize = 2;
const QX: usize = 3;
const QY: usize = 4;
const QZ: usize = 5;

/// A curve y^2 = x^3 - 3x + b over the prime p, with the order n of its group (FIPS 186-4 D.1.2),
/// as little-endian words.
struct Curve { p: N, n: N, b: N }

/// Words of a big-endian hexadecimal number.
fn hex(s: &str) -> N {
    let digits: Vec<u32> = s.chars().filter_map(|c| c.to_digit(16)).collect();
    digits.rchunks(8).map(|w| w.iter().fold(0, |a, d| a << 4 | d)).collect()
}
fn curve(key: u32) -> Option<Curve> {
    let (p, n, b) = match key {
        0 => ("ffffffff ffffffff ffffffff fffffffe ffffffff ffffffff", "ffffffff ffffffff ffffffff 99def836 146bc9b1 b4d22831",
              "64210519 e59c80e7 0fa7e9ab 72243049 feb8deec c146b9b1"),
        1 => ("ffffffff 00000001 00000000 00000000 00000000 ffffffff ffffffff ffffffff", "ffffffff 00000000 ffffffff ffffffff bce6faad a7179e84 f3b9cac2 fc632551",
              "5ac635d8 aa3a93e7 b3ebbd55 769886bc 651d06b0 cc53b0f6 3bce3c3e 27d2604b"),
        2 => ("ffffffff ffffffff ffffffff ffffffff ffffffff ffffffff ffffffff fffffffe ffffffff 00000000 00000000 ffffffff",
              "ffffffff ffffffff ffffffff ffffffff ffffffff ffffffff c7634d81 f4372ddf 581a0db2 48b0a77a ecec196a ccc52973",
              "b3312fa7 e23ee7e4 988e056b e3f82d19 181d9c6e fe814112 0314088f 5013875a c656398d 8a2ed19d 2a85c8ed d3ec2aef"),
        _ => return None,
    };
    Some(Curve { p: hex(p), n: hex(n), b: hex(b) })
}

fn is_zero(a: &[u32]) -> bool { a.iter().all(|&w| w == 0) }
/// a + b, a - b, a * b and a / b modulo m, of numbers below m.
fn add(a: &[u32], b: &[u32], m: &[u32]) -> N {
    let mut carry = 0u64;
    let mut r: N = (0..m.len()).map(|i| { let s = *a.get(i).unwrap_or(&0) as u64 + *b.get(i).unwrap_or(&0) as u64 + carry; carry = s >> 32; s as u32 }).collect();
    r.push(carry as u32);
    bn_mod(&r, m)
}
fn neg(a: &[u32], m: &[u32]) -> N {
    let a = bn_mod(a, m);
    if is_zero(&a) { return a; }
    let mut borrow = 0i64;
    (0..m.len()).map(|i| { let d = m[i] as i64 - *a.get(i).unwrap_or(&0) as i64 + borrow; borrow = d >> 32; d as u32 }).collect()
}
fn sub(a: &[u32], b: &[u32], m: &[u32]) -> N { add(&bn_mod(a, m), &neg(b, m), m) }
fn mul(a: &[u32], b: &[u32], m: &[u32]) -> N { bn_mod(&bn_mul(a, b), m) }
/// By Fermat: a^(m-2), 0 for 0.
fn inverse(a: &[u32], m: &[u32]) -> N { let mut e = m.to_vec(); e[0] -= 2; bn_modexp(a, &e, m) }

/// A point in Jacobian coordinates, the one at infinity with Z = 0.
#[derive(Clone)]
struct Point { x: N, y: N, z: N }

impl Curve {
    fn infinity() -> Point { Point { x: vec![1], y: vec![1], z: vec![0] } }
    /// Y^2 = X^3 - 3XZ^4 + bZ^6.
    fn holds(&self, q: &Point) -> bool {
        let p = &self.p;
        let z2 = mul(&q.z, &q.z, p);
        let z4 = mul(&z2, &z2, p);
        let x3 = mul(&mul(&q.x, &q.x, p), &q.x, p);
        let right = add(&sub(&x3, &mul(&[3], &mul(&q.x, &z4, p), p), p), &mul(&self.b, &mul(&z4, &z2, p), p), p);
        !is_zero(&bn_mod(&q.z, p)) && is_zero(&sub(&mul(&q.y, &q.y, p), &right, p))
    }
    fn double(&self, q: &Point) -> Point {
        let p = &self.p;
        if is_zero(&q.z) || is_zero(&q.y) { return Self::infinity(); }
        let z2 = mul(&q.z, &q.z, p);
        let m = mul(&[3], &mul(&sub(&q.x, &z2, p), &add(&q.x, &z2, p), p), p);
        let y2 = mul(&q.y, &q.y, p);
        let s = mul(&[4], &mul(&q.x, &y2, p), p);
        let x = sub(&mul(&m, &m, p), &add(&s, &s, p), p);
        let y = sub(&mul(&m, &sub(&s, &x, p), p), &mul(&[8], &mul(&y2, &y2, p), p), p);
        Point { x, y, z: mul(&[2], &mul(&q.y, &q.z, p), p) }
    }
    fn sum(&self, a: &Point, b: &Point) -> Point {
        let p = &self.p;
        if is_zero(&a.z) { return b.clone(); }
        if is_zero(&b.z) { return a.clone(); }
        let (za, zb) = (mul(&a.z, &a.z, p), mul(&b.z, &b.z, p));
        let (ua, ub) = (mul(&a.x, &zb, p), mul(&b.x, &za, p));
        let (sa, sb) = (mul(&a.y, &mul(&zb, &b.z, p), p), mul(&b.y, &mul(&za, &a.z, p), p));
        let (h, r) = (sub(&ub, &ua, p), sub(&sb, &sa, p));
        if is_zero(&h) { return if is_zero(&r) { self.double(a) } else { Self::infinity() }; }
        let h2 = mul(&h, &h, p);
        let (h3, v) = (mul(&h2, &h, p), mul(&ua, &h2, p));
        let x = sub(&sub(&mul(&r, &r, p), &h3, p), &add(&v, &v, p), p);
        let y = sub(&mul(&r, &sub(&v, &x, p), p), &mul(&sa, &h3, p), p);
        Point { x, y, z: mul(&h, &mul(&a.z, &b.z, p), p) }
    }
    fn times(&self, k: &[u32], q: &Point) -> Point {
        let mut r = Self::infinity();
        for w in k.iter().rev() { for i in (0..32).rev() { r = self.double(&r); if w >> i & 1 != 0 { r = self.sum(&r, q); } } }
        r
    }
    /// The affine coordinates, (0, 0) of the point at infinity.
    fn affine(&self, q: &Point) -> (N, N) {
        let p = &self.p;
        let i = inverse(&q.z, p);
        let i2 = mul(&i, &i, p);
        (mul(&q.x, &i2, p), mul(&q.y, &mul(&i2, &i, p), p))
    }
}

#[derive(emu_snap::Snap)]
pub struct Ecc { layout: EccLayout, conf: u32, int_raw: bool, int_ena: bool, mem: Vec<u32>, ram: RegRam }

impl Ecc {
    pub fn new(layout: EccLayout) -> Self { Ecc { layout, conf: if layout.mod_base.is_none() { 1 << 31 } else { 0 }, int_raw: false, int_ena: false, mem: vec![0; 6 * 12], ram: RegRam::new() } }
    pub fn reset(&mut self) { *self = Ecc::new(self.layout); }
    fn words(&self) -> usize { (self.layout.stride / 4) as usize }
    fn get(&self, i: usize, words: usize) -> N { let s = self.words(); self.mem[i * s..i * s + words].to_vec() }
    /// A result into operand memory `i`, the rest of which reads zero.
    fn put(&mut self, i: usize, v: &[u32]) { let s = self.words(); for k in 0..s { self.mem[i * s + k] = v.get(k).copied().unwrap_or(0); } }
    fn calculate(&mut self) {
        self.int_raw = true;
        let l = self.layout;
        self.conf &= !(1 << l.verified);
        let Some(c) = curve(self.conf >> 2 & ((1 << l.key_bits) - 1)) else { for i in PX..=QZ { self.put(i, &[]); } return };
        let w = c.p.len();
        let (k, px, py) = (self.get(K, w), self.get(PX, w), self.get(PY, w));
        let modulus = if l.mod_base.is_some_and(|b| self.conf >> b & 1 != 0) { c.p.clone() } else { c.n.clone() };
        let mode = self.conf >> l.mode.0 & l.mode.1;
        let point = Point { x: px.clone(), y: py.clone(), z: vec![1] };
        let mut verified = true;
        if matches!(mode, 2 | 3 | 7) { verified = c.holds(&point); }
        if mode == 6 { verified = c.holds(&Point { x: self.get(QX, w), y: self.get(QY, w), z: self.get(QZ, w) }); }
        if matches!(mode, 2 | 3 | 6 | 7) && verified { self.conf |= 1 << l.verified; }
        match mode {
            0 | 3 | 4 | 7 => {
                let (x, y) = if verified { c.affine(&c.times(&k, &point)) } else { (vec![0], vec![0]) };
                if mode >= 4 { self.put(QX, &x); self.put(QY, &y); self.put(QZ, &[verified as u32]); } else { self.put(PX, &x); self.put(PY, &y); }
            }
            5 => {
                let q = Point { x: self.get(QX, w), y: self.get(QY, w), z: self.get(QZ, w) };
                let (x, y) = c.affine(&c.sum(&point, &q));
                self.put(PX, &x); self.put(PY, &y);
                self.put(QX, &x); self.put(QY, &y); self.put(QZ, &[1]);
            }
            8 => { let r = add(&px, &py, &modulus); self.put(PX, &r); }
            9 => { let r = sub(&px, &py, &modulus); self.put(PX, &r); }
            10 => { let r = mul(&px, &py, &modulus); self.put(PY, &r); }
            1 | 11 => { let r = mul(&px, &inverse(&py, &modulus), &modulus); self.put(PY, &r); }
            _ => {}
        }
    }
}

impl Device for Ecc {
    fn read(&mut self, off: u32) -> u32 {
        match off {
            0x0c => self.int_raw as u32,
            0x10 => (self.int_raw && self.int_ena) as u32,
            0x14 => self.int_ena as u32,
            0x18 => 0,
            0x1c => self.conf,
            0x100.. if ((off - 0x100) / 4) < 6 * self.words() as u32 => self.mem[((off - 0x100) / 4) as usize],
            _ => self.ram.fallback_read(off),
        }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        match off {
            0x0c | 0x10 => {}
            0x14 => self.int_ena = v & 1 != 0,
            0x18 => if v & 1 != 0 { self.int_raw = false; },
            0x1c => {
                self.conf = v & !(START | RESET);
                if v & RESET != 0 { self.mem.fill(0); self.int_raw = false; }
                if v & START != 0 { self.calculate(); }
            }
            0x100.. if ((off - 0x100) / 4) < 6 * self.words() as u32 => self.mem[((off - 0x100) / 4) as usize] = v,
            _ => self.ram.fallback_write(off, v),
        }
        WriteEffect::NONE
    }
    fn irq_sources(&self) -> u64 { (self.int_raw && self.int_ena) as u64 }
}

#[cfg(test)]
mod tests {
    //! The vectors of ESP-IDF v5.5's on-target test (`hal/test_apps/crypto/main/ecc/ecc_params.h`).
    use super::*;

    fn run(l: EccLayout, conf: u32, operands: &[(usize, &N)]) -> Ecc {
        let mut e = Ecc::new(l);
        for &(i, v) in operands { for (k, &w) in v.iter().enumerate() { e.write(0x100 + i as u32 * l.stride + 4 * k as u32, w); } }
        e.write(0x1c, conf | START);
        assert_eq!(e.read(0x0c), 1);
        e
    }
    /// A number written with its lowest byte first, as the vectors for the modular operations are.
    fn le(s: &str) -> N {
        let b: Vec<u8> = (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect();
        b.chunks(4).map(|w| u32::from_le_bytes(w.try_into().unwrap())).collect()
    }

    #[test]
    fn point_multiplication_and_verification() {
        let p256 = (hex("6B17D1F2E12C4247F8BCE6E563A440F277037D812DEB33A0F4A13945D898C296"), hex("4FE342E2FE1A7F9B8EE7EB4A7C0F9E162BCE33576B315ECECBB6406837BF51F5"),
                    hex("B2C59E9264CD5F669EC8836D99611872C860831EE579CC73A9B4748570112DA2"),
                    hex("261A0FBDA5E51EE7B3C3B709D14A7A2A16694BAF765CD40E9357B867F9A1E5E8"), hex("A0F42E6236259FE0F2A04142D295894138F0EB6EA7962924C7D40C90A1C9D33A"));
        let p192 = (hex("188DA80EB03090F67CBF20EB43A18800F4FF0AFD82FF1012"), hex("07192B95FFC8DA78631011ED6B24CDD573F977A11E794811"),
                    hex("6f1834eb16b7ac9f3c7771b3023070487587bb6f80348d5e"),
                    hex("3FEE6F1F99DCCB78B7471C2AF5A0ACE6EC2482376CC027C5"), hex("DFF39E7624F4F6B4F00A18E10BD2D983E8295ED94654C3E1"));
        for (key, (x, y, k, rx, ry)) in [(1u32, &p256), (0, &p192)] {
            for (l, mode) in [(ECC_C6, 3 << 5), (ECC_C6, 0), (ECC_P4, 3 << 4), (ECC_C5, 3 << 5)] {
                let e = run(l, key << 2 | mode, &[(K, k), (PX, x), (PY, y)]);
                assert_eq!((&e.get(PX, x.len()), &e.get(PY, y.len())), (rx, ry));
                assert_eq!(e.conf >> l.verified & 1, (mode != 0) as u32);
            }
            // a point off the curve
            let e = run(ECC_C6, key << 2 | 2 << 5, &[(PX, x), (PY, x)]);
            assert_eq!(e.conf >> 8 & 1, 0);
            // the sum of a point with itself is its double, in either form
            let sum = run(ECC_P4, key << 2 | 5 << 4, &[(PX, x), (PY, y), (QX, x), (QY, y), (QZ, &vec![1])]);
            let twice = run(ECC_P4, key << 2, &[(K, &vec![2]), (PX, x), (PY, y)]);
            assert_eq!((sum.get(PX, x.len()), sum.get(PY, x.len())), (twice.get(PX, x.len()), twice.get(PY, x.len())));
        }
    }

    #[test]
    fn arithmetic_modulo_the_order() {
        let (x, y) = (le("96C298D84539A1F4A033EB2D817D0377F240A463E5E6BCF847422CE1F2D1176B"), le("F551BF376840B6CBCE5E316B5733CE2B169E0F7C4AEBE78E9B7F1AFEE242E34F"));
        for (mode, at, want) in [(8, PX, "8B145810AE7957C06F921C99D8B0D1A208DFB3DF2FD2A487E3C146DFD514FBBA"), (9, PX, "A170D9A0DDF8EA28D2D4B9C2294A354BDCA294E79AFBD469ACC211E30F8F341B"),
                                 (10, PY, "184DCECC1AA8EC72D731DA418C756BF12A2E5B538DCA79616B46F92E27B54315")] {
            assert_eq!(run(ECC_P4, 1 << 2 | mode << 4, &[(PX, &x), (PY, &y)]).get(at, 8), le(want), "mode {mode}");
        }
        let (num, den) = (le("205614B6AF94A0B60CDF131AE6BF5787F1027396531ABCA90F5EA1FC0EFC9D9B"), le("543B1178C4CA52FDCC89510FFE7D378381D52E5842F94F199A797898FA95402E"));
        let want = le("33F3553B468A13C01D7E41A6FF53FD78D5C0E59F78D18666773C6EEF58F62934");
        assert_eq!(run(ECC_C6, 1 << 2 | 1 << 5, &[(PX, &num), (PY, &den)]).get(PY, 8), want);
        assert_eq!(run(ECC_C5, 1 << 2 | 11 << 5, &[(PX, &num), (PY, &den)]).get(PY, 8), want);
    }
}
