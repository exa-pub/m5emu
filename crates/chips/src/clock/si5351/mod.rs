//! Stub of the Skyworks (Silicon Labs) Si5351A-B, an I2C clock generator (0x60): two PLLs from a
//! 25 MHz crystal, multisynth dividers and up to three clock outputs. M5Stack's Echo Pyramid makes
//! its codecs' MCLK with it on CLK1.
//!
//! From the Si5351 datasheet and AN619 (register map; pinned in the README) and xiaozhi-esp32's
//! Echo Pyramid board (`atoms3r_echo_pyramid.cc`, the `Si5351` class): register 3 is the output
//! enable control (a set bit disables the output), 16..23 the clock controls (bit 7 powers a
//! clock down), 26..33 PLLA's parameters, 42.. the multisynths' (8 bytes each), 177 resets the
//! PLLs, 183 the crystal's load capacitance; register 0 is the device status (bit 7 SYS_INIT,
//! bit 5 LOL_A, bit 4 LOL_B, bit 0..1 REVID).
//!
//! The model stores what is written and answers a status of 00h (initialised, both PLLs locked,
//! revision 0), and computes CLK1's frequency from PLLA and multisynth 1 for the board. Nothing
//! is clocked by it in m5emu: the codec models do not need an MCLK. Guesses: the reset values
//! (all outputs disabled, every clock powered down), the register pointer auto-increments.
use crate::RegPtr;
use esp_periph::i2c::I2cDevice;

pub const ADDRESS: u8 = 0x60;
const XTAL_HZ: f64 = 25_000_000.0;

#[derive(emu_snap::Snap)]
pub struct Si5351 { regs: [u8; 256], p: RegPtr }
impl Default for Si5351 { fn default() -> Self { Self::new() } }

impl Si5351 {
    pub fn new() -> Self {
        let mut regs = [0u8; 256];
        regs[3] = 0xff;
        for r in 16..24 { regs[r] = 0x80; }
        Si5351 { regs, p: RegPtr::default() }
    }
    /// `(p1, p2, p3)` of the eight parameter bytes at `base` (AN619's layout).
    fn params(&self, base: usize) -> (u32, u32, u32) {
        let r = |i: usize| self.regs[base + i] as u32;
        let p3 = r(0) << 8 | r(1);
        let p1 = (r(2) & 3) << 16 | r(3) << 8 | r(4);
        let p2 = (r(5) & 0x0f) << 16 | r(6) << 8 | r(7);
        (p1, p2, p3)
    }
    fn ratio((p1, p2, p3): (u32, u32, u32)) -> f64 {
        // p1 = 128 a + floor(128 b / c) - 512, p2 = 128 b - c floor(128 b / c), p3 = c
        let c = p3.max(1) as f64;
        (p1 as f64 + 512.0 + p2 as f64 / c) / 128.0
    }
    /// CLK`n`'s frequency in Hz (0..=2, from PLLA or PLLB as its control register says), or `None`
    /// while it is disabled or powered down.
    pub fn clock_hz(&self, n: usize) -> Option<f64> {
        let ctrl = self.regs[16 + n];
        if self.regs[3] & (1 << n) != 0 || ctrl & 0x80 != 0 { return None; }
        let pll = if ctrl & 0x20 != 0 { 34 } else { 26 };
        let vco = XTAL_HZ * Self::ratio(self.params(pll));
        let r_div = 1u32 << ((self.regs[44 + 8 * n] >> 4) & 7);
        Some(vco / Self::ratio(self.params(42 + 8 * n)) / r_div as f64)
    }
}

impl I2cDevice for Si5351 {
    fn start(&mut self, read: bool) -> bool { self.p.start(read); true }
    fn write(&mut self, b: u8) -> bool {
        if let Some(r) = self.p.write(b) { if r != 0 { self.regs[r as usize] = b; } self.p.ptr = r.wrapping_add(1); }
        true
    }
    fn read(&mut self) -> u8 { let r = self.p.ptr; self.p.ptr = r.wrapping_add(1); if r == 0 { 0x00 } else { self.regs[r as usize] } }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn wr(c: &mut Si5351, r: u8, data: &[u8]) { c.start(false); c.write(r); for &b in data { c.write(b); } c.stop(); }

    /// xiaozhi's `Si5351::SetMclk(24000)`: PLLA at 25 MHz x 36 = 900 MHz, multisynth 1 dividing it
    /// to 256 x 24 kHz = 6.144 MHz (900 MHz / 146.484375).
    #[test]
    fn xiaozhi_sets_the_mclk() {
        let mut c = Si5351::new();
        wr(&mut c, 3, &[0xff]);
        wr(&mut c, 16, &[0x80]); wr(&mut c, 17, &[0x80]); wr(&mut c, 18, &[0x80]);
        wr(&mut c, 183, &[0xc0]);
        assert_eq!(c.clock_hz(1), None);
        // PLLA: a = 36, b = 0, c = 1 -> p1 = 128 * 36 - 512, p2 = 0, p3 = 1
        let p1 = 128 * 36 - 512u32;
        wr(&mut c, 26, &[0x00, 0x01, (p1 >> 16) as u8 & 3, (p1 >> 8) as u8, p1 as u8, 0x00, 0x00, 0x00]);
        // multisynth 1: 146 + 31/64 -> p1 = 128 * 146 + floor(128 * 31 / 64) - 512, p2 = 0, p3 = 64
        let ms1 = 128 * 146 + 62 - 512u32;
        wr(&mut c, 50, &[0x00, 0x40, (ms1 >> 16) as u8 & 3, (ms1 >> 8) as u8, ms1 as u8, 0x00, 0x00, 0x00]);
        wr(&mut c, 17, &[0x4f]);
        wr(&mut c, 177, &[0xa0]);
        wr(&mut c, 3, &[0xfd]);
        let hz = c.clock_hz(1).unwrap();
        assert!((hz - 6_144_000.0).abs() < 1.0, "{hz}");
        c.start(false); c.write(0); c.start(true);
        assert_eq!(c.read() & 0xa0, 0, "initialised, PLLA locked");
    }
}
