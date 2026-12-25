//! Awinic AW88298, a mono class-D speaker amplifier with an I2S input (I2C 0x34..0x37).
//!
//! Registers are 16 bits, most significant byte first. What is modelled, with the register use
//! of esp_codec_dev's driver and of M5Unified (see README.md):
//! - ID (0x00) reads 0x1852; writing 0x55AA to it resets the register file.
//! - SYSCTRL (0x04): PWDN bit 0 and AMPPD bit 1 power the part and its output stage down,
//!   I2SEN bit 6 enables the I2S input. Sound comes out while I2SEN is set and both are clear.
//! - SYSCTRL2 (0x05): HMUTE bit 4 mutes.
//! - HAGCCFG4 (0x0C): the volume in the upper byte, an attenuation of 0.5 dB a step
//!   (0x00 = 0 dB, 0xC0 = -96 dB).
//! - Every other register keeps what is written to it.
//!
//! Guesses, not from the datasheet: the reset values (powered down, I2S off, 0 dB, BSTCTRL2 0x6673
//! as esp_codec_dev's comment gives it), that the I2S format, sample rate and channel selection
//! of I2SCTRL (0x06) do not change the samples (the part plays the left channel it is given,
//! which is what the SoC model keeps), and that the boost and AGC settings change nothing audible.
use super::{db, scaled, AudioOut};
use crate::RegPtr;
use esp_periph::i2c::I2cDevice;

pub const CHIP_ID: u16 = 0x1852;

#[derive(emu_snap::Snap)]
pub struct Aw88298 {
    pub regs: [u16; 0x80],
    powered: bool,
    p: RegPtr,
    high: Option<u8>,
    low_next: bool,
    /// samples played, for the run report
    pub samples: u64,
}
impl Default for Aw88298 { fn default() -> Self { Self::new() } }
impl Aw88298 {
    pub fn new() -> Self { let mut a = Aw88298 { regs: [0; 0x80], powered: true, p: RegPtr::default(), high: None, low_next: false, samples: 0 }; a.reset(); a }
    fn reset(&mut self) {
        self.regs = [0; 0x80];
        self.regs[0x00] = CHIP_ID;
        self.regs[0x04] = 0x0003;
        self.regs[0x61] = 0x6673;
    }
    /// The factor the input reaches the speaker with; 0 while the part is off or muted.
    pub fn gain(&self) -> f64 {
        let (sys, sys2) = (self.regs[0x04], self.regs[0x05]);
        if !self.powered || sys & 0x0003 != 0 || sys & (1 << 6) == 0 || sys2 & (1 << 4) != 0 { return 0.0; }
        db(-0.5 * (self.regs[0x0c] >> 8) as f64)
    }
}

impl AudioOut for Aw88298 {
    fn play(&mut self, _rate: u32, _channels: u8, samples: &mut [i16]) {
        let g = self.gain();
        for s in samples.iter_mut() { *s = if g == 0.0 { 0 } else { scaled(*s, g) }; }
        self.samples += samples.len() as u64;
    }
    /// "In speaker mode it's 16V" for an input of 1 ([datasheet](https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/datasheet/core/K128%20CoreS3/AW88298.PDF),
    /// "Amplifier transfer function", p. 23-24): a sine of 11.3 V rms. The clipping at the supply
    /// before that is not modelled, nor the receiver mode's 5 V.
    fn line_out_dbv(&self) -> f32 { 21.1 }
    fn set_powered(&mut self, on: bool) {
        if !on { self.reset(); }
        self.powered = on;
    }
}

impl I2cDevice for Aw88298 {
    fn start(&mut self, read: bool) -> bool { self.p.start(read); self.high = None; self.low_next = false; true }
    fn write(&mut self, b: u8) -> bool {
        if let Some(r) = self.p.write(b) {
            match self.high.take() {
                None => self.high = Some(b),
                Some(h) => {
                    let v = u16::from_be_bytes([h, b]);
                    match r {
                        0x00 => if v == 0x55aa { self.reset(); },
                        r if (r as usize) < self.regs.len() => self.regs[r as usize] = v,
                        _ => {}
                    }
                    self.p.ptr = self.p.ptr.wrapping_add(1);
                }
            }
        }
        true
    }
    fn read(&mut self) -> u8 {
        let v = self.regs.get(self.p.ptr as usize).copied().unwrap_or(0).to_be_bytes()[self.low_next as usize];
        if self.low_next { self.p.ptr = self.p.ptr.wrapping_add(1); }
        self.low_next = !self.low_next;
        v
    }
    fn stop(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    fn write16(a: &mut Aw88298, reg: u8, v: u16) { a.start(false); a.write(reg); for b in v.to_be_bytes() { a.write(b); } a.stop(); }
    fn read16(a: &mut Aw88298, reg: u8) -> u16 { a.start(false); a.write(reg); a.start(true); let v = u16::from_be_bytes([a.read(), a.read()]); a.stop(); v }

    #[test]
    fn plays_once_enabled_at_its_volume() {
        let mut a = Aw88298::new();
        assert_eq!(read16(&mut a, 0x00), CHIP_ID);
        let mut s = [1000i16, -1000];
        a.play(44_100, 1, &mut s);
        assert_eq!(s, [0, 0], "powered down after reset");
        // M5Unified's CoreS3 sequence
        for (r, v) in [(0x61, 0x0673), (0x04, 0x4040), (0x05, 0x0008), (0x06, 0x14c9), (0x0c, 0x0064)] { write16(&mut a, r, v); }
        let mut s = [1000i16, -1000];
        a.play(44_100, 1, &mut s);
        assert_eq!(s, [1000, -1000], "0 dB");
        write16(&mut a, 0x0c, 0x0c64);                     // -6 dB
        let mut s = [1000i16];
        a.play(44_100, 1, &mut s);
        assert_eq!(s, [501]);
        write16(&mut a, 0x05, 0x0018);                     // HMUTE
        let mut s = [1000i16];
        a.play(44_100, 1, &mut s);
        assert_eq!(s, [0]);
        write16(&mut a, 0x00, 0x55aa);
        assert_eq!(read16(&mut a, 0x04), 0x0003, "reset");
    }
}
