//! The crypto accelerators of the classic ESP32, which mbedTLS and the bootloader drive
//! directly: AES (one block per start), SHA (one engine per hash family, each keeping its
//! state between blocks) and the RSA / big-number unit. The arithmetic is `esp-periph`'s;
//! what is here are this chip's register files and its Montgomery-flavoured multiplication.
use esp_periph::crypto::{aes_block, bn_mod, bn_modexp, bn_mul};
use esp_periph::{Device, WriteEffect};

// ------------------------------------------------------------------ AES (0x3FF0_1000)
/// START 0x00, IDLE 0x04, MODE 0x08 (0..2 encrypt with 128 / 192 / 256-bit keys, 4..6 decrypt),
/// KEY 0x10..0x2c, TEXT 0x30..0x3c (in place), ENDIAN 0x40.
#[derive(emu_snap::Snap)]
pub struct Aes { pub key: [u32; 8], pub text: [u32; 4], pub mode: u32, pub endian: u32, pub idle: bool, pub blocks: u64 }
impl Default for Aes { fn default() -> Self { Self::new() } }
impl Aes {
    pub fn new() -> Self { Aes { key: [0; 8], text: [0; 4], mode: 0, endian: 0, idle: true, blocks: 0 } }
    fn start(&mut self) {
        let key_len = match self.mode & 3 { 0 => 16, 1 => 24, _ => 32 };
        let key: Vec<u8> = self.key.iter().flat_map(|w| w.to_le_bytes()).take(key_len).collect();
        let mut block = [0u8; 16];
        for (i, w) in self.text.iter().enumerate() { block[4 * i..4 * i + 4].copy_from_slice(&w.to_le_bytes()); }
        let out = aes_block(&key, &block, self.mode & 4 != 0);
        for (i, w) in self.text.iter_mut().enumerate() { *w = u32::from_le_bytes(out[4 * i..4 * i + 4].try_into().unwrap()); }
        self.blocks += 1;
        self.idle = true;
    }
}
impl Device for Aes {
    fn read(&mut self, off: u32) -> u32 {
        match off { 0x04 => self.idle as u32, 0x08 => self.mode, 0x10..=0x2c => self.key[((off - 0x10) / 4) as usize], 0x30..=0x3c => self.text[((off - 0x30) / 4) as usize], 0x40 => self.endian, _ => { esp_periph::mmio::unmodelled(); 0 } }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        match off {
            0x00 => if v & 1 != 0 { self.start(); },
            0x08 => self.mode = v & 7,
            0x10..=0x2c => self.key[((off - 0x10) / 4) as usize] = v,
            0x30..=0x3c => self.text[((off - 0x30) / 4) as usize] = v,
            0x40 => self.endian = v,
            _ => esp_periph::mmio::unmodelled(),
        }
        WriteEffect::NONE
    }
}

// ------------------------------------------------------------------ SHA (0x3FF0_3000)
/// TEXT 0x00..0x7c holds a message block as big-endian words; each family has START, CONTINUE,
/// LOAD and BUSY registers (SHA-1 at 0x80, SHA-256 at 0x90, SHA-384 at 0xa0, SHA-512 at 0xb0).
/// START hashes the block from the initial state, CONTINUE from where the engine stands, LOAD
/// copies the engine's state into TEXT. The three engines (384 and 512 share one) are independent.
#[derive(emu_snap::Snap)]
pub struct Sha { pub text: [u32; 32], engines: [esp_periph::Sha; 3], pub blocks: u64 }
impl Default for Sha { fn default() -> Self { Self::new() } }
impl Sha {
    pub fn new() -> Self { Sha { text: [0; 32], engines: [esp_periph::Sha::new(), esp_periph::Sha::new(), esp_periph::Sha::new()], blocks: 0 } }
    /// (engine, mode of the shared model, message words, state words) of the family at `off`.
    fn family(off: u32) -> (usize, u32, usize, usize) { match (off - 0x80) / 0x10 { 0 => (0, 0, 16, 5), 1 => (1, 2, 16, 8), 2 => (2, 3, 32, 16), _ => (2, 4, 32, 16) } }
    fn hash(&mut self, off: u32, first: bool) {
        let (engine, mode, words, _) = Self::family(off);
        let bytes: Vec<u8> = self.text[..words].iter().flat_map(|w| w.to_be_bytes()).collect();
        let e = &mut self.engines[engine];
        if first { e.mode = mode; }
        e.hash_block(&bytes, first);
        self.blocks += 1;
    }
}
impl Device for Sha {
    fn read(&mut self, off: u32) -> u32 {
        match off {
            0x00..=0x7c => self.text[(off / 4) as usize],
            o if (0x80..=0xbc).contains(&o) && o & 0xf == 0xc => 0,      // BUSY: an engine is done at once
            _ => { esp_periph::mmio::unmodelled(); 0 }
        }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        match off {
            0x00..=0x7c => self.text[(off / 4) as usize] = v,
            0x80..=0xbc => match off & 0xf {
                0x0 => self.hash(off, true),
                0x4 => self.hash(off, false),
                0x8 => { let (engine, _, _, state) = Self::family(off); self.text[..state].copy_from_slice(&self.engines[engine].h[..state]); }
                _ => esp_periph::mmio::unmodelled(),
            },
            _ => esp_periph::mmio::unmodelled(),
        }
        WriteEffect::NONE
    }
}

// ------------------------------------------------------------------ RSA (0x3FF0_2000)
/// Memory blocks M 0x000, Z 0x200, Y 0x400, X 0x600 (little-endian words); M' 0x800,
/// MODEXP_MODE 0x804, MODEXP_START 0x808, MULT_MODE 0x80c, MULT_START 0x810, INTERRUPT 0x814
/// (set when an operation completes, write 1 to clear), CLEAN 0x818 (memory initialised).
///   modular exponentiation:  Z = X ^ Y mod M over (mode + 1) × 512 bits
///   MULT_MODE < 8:           Z = Z · X · R⁻¹ mod M, R = 2^((mode + 1) × 512) — one Montgomery step
///   MULT_MODE ≥ 8:           Z = X · Z, the operands in the low half of X and the high half of Z
#[derive(emu_snap::Snap)]
pub struct Rsa { pub mem: Vec<u32>, pub m_prime: u32, pub modexp_mode: u32, pub mult_mode: u32, pub interrupt: bool, pub ops: u64, pub log: bool }
impl Default for Rsa { fn default() -> Self { Self::new() } }

/// 2^-bits mod m for odd m: halve `bits` times, adding m first whenever the value is odd.
fn inverse_power_of_two(m: &[u32], bits: usize) -> Vec<u32> {
    let n = m.len();
    let mut x = vec![0u32; n + 1];
    x[0] = 1;
    for _ in 0..bits {
        if x[0] & 1 != 0 {
            let mut carry = 0u64;
            for i in 0..n { let s = x[i] as u64 + m[i] as u64 + carry; x[i] = s as u32; carry = s >> 32; }
            x[n] = x[n].wrapping_add(carry as u32);
        }
        for i in 0..n { x[i] = (x[i] >> 1) | (x[i + 1] << 31); }
        x[n] >>= 1;
    }
    x.truncate(n);
    x
}

impl Rsa {
    pub fn new() -> Self { Rsa { mem: vec![0; 512], m_prime: 0, modexp_mode: 0, mult_mode: 0, interrupt: false, ops: 0, log: false } }
    pub fn irq(&self) -> bool { self.interrupt }
    fn block(&self, base: usize, words: usize) -> Vec<u32> { self.mem[base..base + words.min(128)].to_vec() }
    fn finish(&mut self, z: &[u32], words: usize) {
        for i in 0..words.min(128) { self.mem[128 + i] = z.get(i).copied().unwrap_or(0); }
        self.interrupt = true;
        self.ops += 1;
    }
    fn modexp(&mut self) {
        let n = ((self.modexp_mode & 7) as usize + 1) * 16;
        let (x, y, m) = (self.block(384, n), self.block(256, n), self.block(0, n));
        if self.log { eprintln!("[rsa] modexp {} bits", n * 32); }
        if m.iter().all(|&w| w == 0) { self.finish(&[], n); return; }
        let z = bn_modexp(&x, &y, &m);
        self.finish(&z, n);
    }
    fn mult(&mut self) {
        if self.mult_mode < 8 {
            let n = (self.mult_mode as usize + 1) * 16;
            let (x, z, m) = (self.block(384, n), self.block(128, n), self.block(0, n));
            if self.log { eprintln!("[rsa] modmult {} bits", n * 32); }
            if m[0] & 1 == 0 { self.finish(&[], n); return; }                 // Montgomery needs an odd modulus
            let rinv = inverse_power_of_two(&m, n * 32);
            let xz = bn_mod(&bn_mul(&x, &z), &m);
            let r = bn_mod(&bn_mul(&xz, &rinv), &m);
            self.finish(&r, n);
        } else {
            let n = ((self.mult_mode & 7) as usize + 1) * 16;
            let half = n / 2;
            let (x, z) = (self.block(384, half), self.block(128 + half, half));
            if self.log { eprintln!("[rsa] mult {} × {} bits", half * 32, half * 32); }
            let r = bn_mul(&x, &z);
            self.finish(&r, n);
        }
    }
}
impl Device for Rsa {
    fn read(&mut self, off: u32) -> u32 {
        match off { 0x000..=0x7fc => self.mem[(off / 4) as usize], 0x800 => self.m_prime, 0x804 => self.modexp_mode, 0x80c => self.mult_mode, 0x814 => self.interrupt as u32, 0x818 => 1, _ => { esp_periph::mmio::unmodelled(); 0 } }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        match off {
            0x000..=0x7fc => self.mem[(off / 4) as usize] = v,
            0x800 => self.m_prime = v,
            0x804 => self.modexp_mode = v,
            0x808 => self.modexp(),
            0x80c => self.mult_mode = v & 0xf,
            0x810 => self.mult(),
            0x814 => if v & 1 != 0 { self.interrupt = false; },
            _ => esp_periph::mmio::unmodelled(),
        }
        WriteEffect::NONE
    }
    fn irq_sources(&self) -> u64 { self.interrupt as u64 }
    fn debug(&mut self, on: bool) { self.log = on; }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aes_encrypts_and_decrypts_the_fips_197_example_in_place() {
        let mut a = Aes::new();
        let key: Vec<u8> = (0..16).collect();
        let plain: Vec<u8> = (0..16).map(|i| i * 0x11).collect();
        for i in 0..4 { a.write(0x10 + 4 * i, u32::from_le_bytes(key[4 * i as usize..4 * i as usize + 4].try_into().unwrap())); }
        for i in 0..4 { a.write(0x30 + 4 * i, u32::from_le_bytes(plain[4 * i as usize..4 * i as usize + 4].try_into().unwrap())); }
        a.write(0x08, 0); a.write(0x00, 1);
        assert_eq!(a.read(0x04), 1);
        let cipher: Vec<u8> = (0..4).flat_map(|i| a.read(0x30 + 4 * i).to_le_bytes()).collect();
        assert_eq!(cipher, [0x69, 0xc4, 0xe0, 0xd8, 0x6a, 0x7b, 0x04, 0x30, 0xd8, 0xcd, 0xb7, 0x80, 0x70, 0xb4, 0xc5, 0x5a]);
        a.write(0x08, 4); a.write(0x00, 1);
        let back: Vec<u8> = (0..4).flat_map(|i| a.read(0x30 + 4 * i).to_le_bytes()).collect();
        assert_eq!(back, plain);
    }

    /// One padded block through an engine: START, LOAD, read the state.
    fn digest(s: &mut Sha, base: u32, block_words: usize, state_words: usize, msg: &[u8]) -> Vec<u32> {
        let mut block = msg.to_vec();
        block.push(0x80);
        block.resize(block_words * 4, 0);
        let bits = (msg.len() as u64 * 8).to_be_bytes();
        let n = block.len();
        block[n - 8..].copy_from_slice(&bits);
        for (i, w) in block.chunks(4).enumerate() { s.write(4 * i as u32, u32::from_be_bytes(w.try_into().unwrap())); }
        s.write(base, 1);
        s.write(base + 8, 1);
        (0..state_words).map(|i| s.read(4 * i as u32)).collect()
    }

    #[test]
    fn sha_engines_produce_the_abc_digests() {
        let mut s = Sha::new();
        assert_eq!(digest(&mut s, 0x80, 16, 5, b"abc"), [0xa9993e36, 0x4706816a, 0xba3e2571, 0x7850c26c, 0x9cd0d89d]);
        assert_eq!(digest(&mut s, 0x90, 16, 8, b"abc"), [0xba7816bf, 0x8f01cfea, 0x414140de, 0x5dae2223, 0xb00361a3, 0x96177a9c, 0xb410ff61, 0xf20015ad]);
        let d = digest(&mut s, 0xb0, 32, 4, b"abc");
        assert_eq!(d, [0xddaf35a1, 0x93617aba, 0xcc417349, 0xae204131], "SHA-512, first two words of the state");
        // the SHA-256 engine kept its own state while SHA-512 ran
        s.write(0x98, 1);
        assert_eq!(s.read(0x00), 0xba7816bf);
    }

    #[test]
    fn rsa_operations_match_plain_arithmetic() {
        let mut r = Rsa::new();
        // 3^5 mod 1000003 over one 512-bit block
        r.write(0x600, 3); r.write(0x400, 5); r.write(0x000, 1_000_003);
        r.write(0x804, 0); r.write(0x808, 1);
        assert_eq!((r.read(0x200), r.read(0x814)), (243, 1));
        r.write(0x814, 1);
        assert_eq!(r.read(0x814), 0);
        // plain multiplication: operands in the low half of X and the high half of Z
        let mut r = Rsa::new();
        r.write(0x600, 0xffff_ffff); r.write(0x200 + 4 * 8, 0xffff_ffff);
        r.write(0x80c, 8); r.write(0x810, 1);
        assert_eq!((r.read(0x200), r.read(0x204)), (1, 0xffff_fffe));
        // Montgomery step: Z · X · R⁻¹ mod M, checked by multiplying the result by R again
        let mut r = Rsa::new();
        let m = 1_000_003u32;
        r.write(0x000, m); r.write(0x600, 123_456); r.write(0x200, 654_321);
        r.write(0x80c, 0); r.write(0x810, 1);
        let z = r.read(0x200) as u64;
        let r_mod_m = { let mut v = 1u64; for _ in 0..512 { v = v * 2 % m as u64; } v };
        assert_eq!(z * r_mod_m % m as u64, 123_456u64 * 654_321 % m as u64);
    }
}
