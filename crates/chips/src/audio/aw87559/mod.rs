//! Awinic AW87559: a mono class-K speaker amplifier with a boost converter, its analog input after
//! a codec's output and its settings on I2C (0x5B on M5Stack's Echo Pyramid). From xiaozhi-esp32's
//! Echo Pyramid board (`main/boards/m5stack/atoms3r-echo-pyramid/atoms3r_echo_pyramid.cc`
//! L42-L49, L135-L156; pinned in the README), which is all the driver there is:
//!
//! - 00h reads the chip ID 5Ah;
//! - 01h SYSCTRL: bit 6 EN_SW, bit 4 EN_BOOST, bit 3 EN_PA — the driver sets each with a
//!   read-modify-write;
//! - 06h PAGR: the gain in bits 4..0, 11 being 16.5 dB (`AW87559_GAIN_16_5DB`), so 1.5 dB a step.
//!
//! The model is the speaker path: on while EN_SW and EN_PA are set (the boost only lifts the
//! supply), with the PAGR gain. Guesses (README): the reset values (SYSCTRL 00h, all off; PAGR
//! 00h, 0 dB); registers other than these three are stored as written; the register pointer
//! auto-increments.
use super::{AudioChip, Path, Port, Regs, Src};
use esp_periph::i2c::I2cDevice;

/// The address on the Echo Pyramid.
pub const ADDRESS: u8 = 0x5b;
const ID: u8 = 0x5a;
const SYSCTRL: u8 = 0x01;
const PAGR: u8 = 0x06;

#[derive(emu_snap::Snap)]
pub struct Aw87559 { regs: Regs }
impl Default for Aw87559 { fn default() -> Self { Self::new() } }

impl Aw87559 {
    pub fn new() -> Self { Aw87559 { regs: Regs::new(&[(0x00, ID)]) } }
    pub fn gain_db(&self) -> f32 { (self.regs.get(PAGR) & 0x1f) as f32 * 1.5 }
    pub fn enabled(&self) -> bool { self.regs.bit(SYSCTRL, 6) && self.regs.bit(SYSCTRL, 3) }
}

impl AudioChip for Aw87559 {
    /// `port` is meaningless here: the input is analog.
    fn playback(&self) -> Path {
        let g = self.gain_db();
        Path { on: self.enabled(), muted: false, gain_db: [g, g], route: [Src::Left, Src::Zero], port: Port::I2S16 }
    }
    fn set_reset(&mut self, asserted: bool) { if asserted { self.regs.reset(); } }
}

impl I2cDevice for Aw87559 {
    fn start(&mut self, read: bool) -> bool { self.regs.p.start(read); true }
    fn write(&mut self, b: u8) -> bool {
        if let Some(r) = self.regs.p.write(b) {
            if r != 0x00 { self.regs.r[r as usize] = b; }
            self.regs.p.ptr = r.wrapping_add(1);
        }
        true
    }
    fn read(&mut self) -> u8 { let r = self.regs.p.ptr; self.regs.p.ptr = r.wrapping_add(1); self.regs.get(r) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rd(c: &mut Aw87559, r: u8) -> u8 { c.start(false); c.write(r); c.start(true); let v = c.read(); c.stop(); v }
    fn update(c: &mut Aw87559, r: u8, mask: u8, v: u8) { let old = rd(c, r); c.start(false); c.write(r); c.write(old & !mask | v & mask); c.stop(); }

    #[test]
    fn xiaozhi_echo_pyramid_init() {
        let mut c = Aw87559::new();
        assert_eq!(rd(&mut c, 0x00), 0x5a);
        assert!(!c.playback().on);
        update(&mut c, SYSCTRL, 1 << 6, 1 << 6);
        update(&mut c, SYSCTRL, 1 << 4, 1 << 4);
        assert!(!c.playback().on, "EN_PA still off");
        update(&mut c, SYSCTRL, 1 << 3, 1 << 3);
        update(&mut c, PAGR, 0x1f, 11);
        let p = c.playback();
        assert!(p.on);
        assert_eq!(p.gain_db[0], 16.5);
        assert_eq!(rd(&mut c, 0x00), 0x5a, "the ID is read only");
    }
}
