//! PCM5122 stereo audio DAC (Texas Instruments) with I2C control: an I2S/TDM/RTJ/LTJ input,
//! a PLL, a miniDSP, two line outputs, paged registers, I2C at 0b10011xx (0x4C-0x4F, x =
//! ADR2 ADR1; datasheet SLAS763C §8.4.1.1.2.1).
//!
//! From the datasheet: the register address byte carries an auto-increment bit (bit 7) and
//! the index wraps from 0x7F to 0 (§8.4.1.1.2.2-4); page 0 register 1 resets the registers
//! (RSTR, bit 0); register 2 requests standby (RQST, bit 4) or power-down (RQPD, bit 0), and
//! register 118 reports the power state (PSTM: 0 powerdown, 5 run, 8 standby; BOTM, the DSP
//! boot flag, bit 7); register 3 soft-mutes left (bit 4) and right (bit 0); register 40 holds
//! the format (AFMT bits 5:4: I2S, TDM/DSP, RTJ, LTJ) and word length (ALEN bits 1:0: 16,
//! 20, 24, 32); register 42 the data path of each DAC (zero, own or other channel); registers
//! 61 and 62 the digital volumes, +24 dB at 0 to -103 dB at 254 in 0.5 dB steps, 0 dB at
//! 0x30, mute at 255; page 1 register 2 the -6 dB analog gain of each channel; the XSMT pin
//! soft-mutes both channels while low. The reset values are the datasheet's, as the Linux
//! driver lists them
//! ([pcm512x.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/sound/soc/codecs/pcm512x.c#L76),
//! `pcm512x_reg_defaults`).
//!
//! Guesses (listed in the README): the DAC reaches "run" at once whenever neither standby nor
//! power-down is requested (the real chip also needs valid clocks); BCK/LRCK output (register
//! 9 BCKO/LRKO) is master mode; volume linking (register 60), the PLL, the DSP programs and
//! coefficient RAM, auto-mute and the GPIOs are stored but not modelled.
use super::{AudioChip, Framing, Paged, Path, Port, Src};
use esp_periph::i2c::I2cDevice;

/// I2C address for the ADR2 and ADR1 pins.
pub fn address(adr2: bool, adr1: bool) -> u8 { 0x4C | (adr2 as u8) << 1 | adr1 as u8 }

/// Reset values (page, register, value): Linux `pcm512x_reg_defaults` (the datasheet's).
const DEFAULTS: &[(u8, u8, u8)] = &[
    (0, 12, 0x7C), (0, 19, 0x10), (0, 35, 0x01), (0, 40, 0x02), (0, 42, 0x11), (0, 43, 0x01),
    (0, 61, 0x30), (0, 62, 0x30), (0, 63, 0x22), (0, 65, 0x07), (1, 9, 0x01),
];

#[derive(emu_snap::Snap)]
pub struct Pcm5122 { regs: Paged, xsmt: bool, auto_inc: bool }

impl Default for Pcm5122 { fn default() -> Self { Self::new() } }

impl Pcm5122 {
    pub fn new() -> Self { Pcm5122 { regs: Paged::new(DEFAULTS, false), xsmt: true, auto_inc: false } }
    pub fn reg(&self, page: u8, r: u8) -> u8 { self.read_reg(page, r) }
    /// The XSMT pin: low soft-mutes.
    pub fn set_xsmt(&mut self, high: bool) { self.xsmt = high; }

    /// PSTM of register 118.
    pub fn power_state(&self) -> u8 {
        let p = self.regs.get(0, 2);
        if p & 0x01 != 0 { 0 } else if p & 0x10 != 0 { 8 } else { 5 }
    }
    fn read_reg(&self, page: u8, r: u8) -> u8 {
        match (page, r) {
            (0, 118) => 0x80 | self.power_state(),
            (0, 108) => {                                                  // analog mute monitor: 1 unmuted
                let p = self.playback();
                ((p.live() && p.route[0] != Src::Zero) as u8) << 1 | (p.live() && p.route[1] != Src::Zero) as u8
            }
            _ => self.regs.get(page, r),
        }
    }
    fn set(&mut self, r: u8, v: u8) {
        if self.regs.page == 0 && r == 1 && v & 0x01 != 0 { self.regs.reset(); }   // RSTR
        if self.regs.page == 0 && matches!(r, 91..=95 | 108..=120) { return; }  // read-only status
        self.regs.set(r, v);
    }
}

impl AudioChip for Pcm5122 {
    fn playback(&self) -> Path {
        let r = &self.regs;
        let on = self.power_state() == 5;
        let f = r.get(0, 40);
        let framing = match f >> 4 & 3 { 0 => Framing::I2s, 1 => Framing::DspA, 2 => Framing::RightJustified, _ => Framing::LeftJustified };
        let port = Port { framing, bits: [16, 20, 24, 32][(f & 3) as usize], master: r.get(0, 9) & 0x11 != 0 };
        let d = r.get(0, 42);
        let pick = |code: u8, own: Src, other: Src| match code { 1 => own, 2 => other, _ => Src::Zero };
        let mut route = [pick(d >> 4 & 3, Src::Left, Src::Right), pick(d & 3, Src::Right, Src::Left)];
        let soft_mute = [r.bit(0, 3, 4), r.bit(0, 3, 0)];
        let mut db = [0.0; 2];
        for ch in 0..2 {
            let vol = r.get(0, 61 + ch as u8);
            if vol == 0xFF || soft_mute[ch] { route[ch] = Src::Zero; }
            let analog = if r.bit(1, 2, if ch == 0 { 4 } else { 0 }) { -6.0 } else { 0.0 };
            db[ch] = (0x30 as f32 - vol as f32) * 0.5 + analog;
        }
        Path { on, muted: !self.xsmt || (soft_mute[0] && soft_mute[1]), gain_db: db, route, port }
    }
    fn set_reset(&mut self, asserted: bool) { if asserted { self.regs.reset(); } }
}

impl I2cDevice for Pcm5122 {
    fn start(&mut self, read: bool) -> bool { self.regs.p.start(read); true }
    fn write(&mut self, b: u8) -> bool {
        if let Some(a) = self.regs.p.write(b) {
            self.set(a & 0x7F, b);
            if self.auto_inc { self.regs.next(); }
        } else {
            // the register address byte: bit 7 enables auto-increment
            self.auto_inc = b & 0x80 != 0;
            self.regs.p.ptr = b & 0x7F;
        }
        true
    }
    fn read(&mut self) -> u8 {
        let v = self.read_reg(self.regs.page, self.regs.p.ptr & 0x7F);
        if self.auto_inc { self.regs.next(); }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::test_bus::{rd, wr, wr_n};

    #[test]
    fn esphome_setup_plays_and_mutes() {
        let mut c = Pcm5122::new();
        c.set_xsmt(false);                                                 // ESPHome holds XSMT low first (L13-14)
        // ESPHome pcm5122.cpp (e7756d91) PCM5122::setup (L12-86), 32-bit, stereo, 0 dB analog
        wr(&mut c, 0x00, 0x00);
        wr(&mut c, 0x01, 0x10); wr(&mut c, 0x01, 0x00);                    // RSTM
        let e = rd(&mut c, 0x25); wr(&mut c, 0x25, (e | 0x08) & !0x02);
        wr(&mut c, 0x28, 0x00 | 0x03);
        wr(&mut c, 0x00, 0x00); wr(&mut c, 0x2A, 0x11);                    // write_channel_mix_ (L186-193)
        wr(&mut c, 0x00, 0x01); wr(&mut c, 0x02, 0x00);                    // write_analog_gain_ (L177-184)
        wr(&mut c, 0x00, 0x00);
        let p = rd(&mut c, 0x0D); wr(&mut c, 0x0D, (p & !0x70) | 0x10);
        wr(&mut c, 0x00, 0x00); wr(&mut c, 0x03, 0x11);                    // set_mute_on: write_mute_ (L148-155)
        wr(&mut c, 0x00, 0x00); wr(&mut c, 0x3D, 0x30); wr(&mut c, 0x3E, 0x30);   // write_volume_ (L157-175) at 0 dB
        c.set_xsmt(true);
        assert!(c.playback().muted, "the soft mute bits are still set");
        wr(&mut c, 0x00, 0x00); wr(&mut c, 0x03, 0x00);                    // set_mute_off
        let p = c.playback();
        assert!(p.live());
        assert_eq!(p.port, Port { framing: Framing::I2s, bits: 32, master: false });
        assert_eq!(p.route, [Src::Left, Src::Right]);
        assert_eq!(p.gain_db, [0.0, 0.0]);
        assert_eq!(rd(&mut c, 118), 0x85, "run, DSP booted");
        // set_standby(true) (L195-203, L215-221)
        wr(&mut c, 0x00, 0x00); wr(&mut c, 0x02, 0x10);
        assert_eq!(rd(&mut c, 118) & 0x0F, 8);
        assert!(!c.playback().on);
    }

    #[test]
    fn linux_auto_increment_and_register_reset() {
        // Linux pcm512x-i2c.c (0c2bc7e7) L20-22: bit 7 of the address enables auto-increment
        let mut c = Pcm5122::new();
        wr_n(&mut c, 0x80 | 61, &[0x40, 0x50]);
        assert_eq!([rd(&mut c, 61), rd(&mut c, 62)], [0x40, 0x50]);
        assert_eq!(c.playback().gain_db, [-8.0, -16.0]);
        wr_n(&mut c, 61, &[0x31, 0x32]);                                   // no auto-increment: one register
        assert_eq!([rd(&mut c, 61), rd(&mut c, 62)], [0x32, 0x50]);
        // pcm512x_probe (pcm512x.c L1618-1625): RSTM | RSTR, then 0
        wr(&mut c, 1, 0x11); wr(&mut c, 1, 0x00);
        assert_eq!([rd(&mut c, 61), rd(&mut c, 40), rd(&mut c, 42)], [0x30, 0x02, 0x11]);
        wr(&mut c, 0, 1); wr(&mut c, 2, 0x11); wr(&mut c, 0, 0);
        assert_eq!(c.playback().gain_db, [-6.0, -6.0], "-6 dB analog gain");
        assert_eq!(address(true, false), 0x4E);
    }
}
