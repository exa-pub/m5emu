//! TI LP5562: a four-channel (R, G, B, W) LED driver on I2C (0x30 with both address pins low)
//! with three program engines. Boards use a channel as a backlight's brightness (the AtomS3R
//! drives its LCD backlight from W).
//!
//! From the Linux driver `drivers/leds/leds-lp5562.c` (L26-L75) and xiaozhi's AtomS3R board:
//! ENABLE 0x00 (bit 6 master enable, bit 7 logarithmic PWM, bits 5:0 engine execution), OP_MODE
//! 0x01, PWM B 0x02, G 0x03, R 0x04, W 0x0E; currents B 0x05, G 0x06, R 0x07, W 0x0F; CONFIG 0x08
//! (bit 0 internal clock, bit 6 PWM HF); RESET 0x0D (0xFF resets every register); the program
//! memories 0x10/0x30/0x50; ENG_SEL 0x70 (two bits a channel, W in 7:6: 0 = the I2C PWM
//! register, else an engine).
//!
//! Modelled: the register file, reset, and a channel's output duty — its PWM register while the
//! chip is enabled and the channel is mapped to I2C control (linear; the logarithmic curve is not
//! applied: guess). Not modelled: the engines (an engine-mapped channel is off), the current
//! setting's effect on brightness.
use crate::RegPtr;
use esp_periph::i2c::I2cDevice;

pub const ADDRESS: u8 = 0x30;

#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub enum Channel { R, G, B, W }

#[derive(emu_snap::Snap)]
pub struct Lp5562 { pub regs: [u8; 0x80], p: RegPtr }

impl Default for Lp5562 { fn default() -> Self { Self::new() } }

impl Lp5562 {
    pub fn new() -> Self { let mut l = Lp5562 { regs: [0; 0x80], p: RegPtr::default() }; l.reset(); l }
    fn reset(&mut self) {
        self.regs = [0; 0x80];
        for r in [0x05, 0x06, 0x07, 0x0f] { self.regs[r] = 0xaf; }  // 17.5 mA (datasheet default, as the Linux driver assumes)
    }
    /// What channel `c` drives, 0..1.
    pub fn duty(&self, c: Channel) -> f64 {
        let (pwm, map_shift) = match c { Channel::B => (0x02, 0), Channel::G => (0x03, 2), Channel::R => (0x04, 4), Channel::W => (0x0e, 6) };
        if self.regs[0x00] & 0x40 == 0 || (self.regs[0x70] >> map_shift) & 3 != 0 { return 0.0; }
        self.regs[pwm] as f64 / 255.0
    }
}

impl I2cDevice for Lp5562 {
    fn start(&mut self, read: bool) -> bool { self.p.start(read); true }
    fn write(&mut self, b: u8) -> bool {
        if let Some(r) = self.p.write(b) {
            if r == 0x0d { if b == 0xff { self.reset(); } } else if let Some(x) = self.regs.get_mut(r as usize) { *x = b; }
            self.p.ptr = self.p.ptr.wrapping_add(1);
        }
        true
    }
    fn read(&mut self) -> u8 { let v = self.regs.get(self.p.ptr as usize).copied().unwrap_or(0); self.p.ptr = self.p.ptr.wrapping_add(1); v }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wr(l: &mut Lp5562, r: u8, v: u8) { l.start(false); l.write(r); l.write(v); l.stop(); }
    fn rd(l: &mut Lp5562, r: u8) -> u8 { l.start(false); l.write(r); l.start(true); let v = l.read(); l.stop(); v }

    /// xiaozhi's AtomS3R: enable, internal clock, all channels on I2C, PWM HF, W = brightness.
    #[test]
    fn xiaozhi_backlight() {
        let mut l = Lp5562::new();
        wr(&mut l, 0x00, 0x40); wr(&mut l, 0x08, 0x01); wr(&mut l, 0x70, 0x00);
        let c = rd(&mut l, 0x08); wr(&mut l, 0x08, c | 0x40);
        assert_eq!(l.duty(Channel::W), 0.0);
        wr(&mut l, 0x0e, 255);
        assert_eq!(l.duty(Channel::W), 1.0);
        wr(&mut l, 0x70, 0x40);
        assert_eq!(l.duty(Channel::W), 0.0, "W on engine 1");
        wr(&mut l, 0x0d, 0xff);
        assert_eq!((rd(&mut l, 0x0e), rd(&mut l, 0x0f)), (0, 0xaf));
    }
}
