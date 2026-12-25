//! TLV320AIC3104 stereo audio codec (Texas Instruments): two ADCs behind PGAs and input
//! mixers, two DACs into headphone (HPLOUT/HPROUT, with HPLCOM/HPRCOM) and line
//! (LEFT_LOP/RIGHT_LOP) drivers, an I2S/DSP/RJ/LJ port, I2C at 0x18 ("responds to the I2C
//! address of 0011000", datasheet SLAS510G §10.3).
//!
//! From the datasheet (§10.6 "Register map", page 0, with its reset values): register 0
//! selects the page (1 holds the filter coefficients); register 1 bit 7 is a self-clearing
//! software reset; register 7 the DAC data paths (bits 4:3 left, 2:1 right: off, own, other
//! channel, mono mix); register 8 the BCLK and WCLK directions (bits 7, 6); register 9 the
//! format (bits 7:6: I2S, DSP, RJ, LJ) and word length (bits 5:4: 16, 20, 24, 32); registers
//! 15 and 16 the ADC PGA mute (bit 7) and gain (0.5 dB steps to 59.5 dB); registers 19 and 22
//! the MIC1/LINE1 input level into the left and right PGA (bits 6:3: 0 dB, -1.5 dB steps,
//! 1111 not connected) and the ADC power (bit 2); register 37 the DAC power (bits 7, 6);
//! registers 43 and 44 the DAC mute (bit 7) and volume (0.5 dB attenuation steps); registers
//! 47/64 (DAC to HPLOUT/HPROUT) and 82/92 (DAC to LEFT_LOP/RIGHT_LOP) the routing (bit 7) and
//! analog volume; registers 51/65 and 86/93 the output level (bits 7:4, 0-9 dB), unmute (bit
//! 3) and power (bit 0); register 94 reports what is powered. Which driver pair carries the
//! board's sound is given at construction.
//!
//! Guesses (listed in the README): the analog output volume (Table 10-51) is taken as 0.5 dB
//! per step (the table drifts to -45.2 dB at 90); only MIC1/LINE1 feed the PGAs (MIC2/LINE2,
//! the bypass paths and the HPxCOM outputs are stored, not modelled); the AGC, PLL, filters
//! and headset detection are not modelled; register access auto-increments within a page.
use super::{AudioChip, Framing, Mic, Paged, Path, Port, Src};
use esp_periph::i2c::I2cDevice;

pub const ADDRESS: u8 = 0x18;

/// The driver pair the board's speaker or line out hangs on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub enum Output { Headphone, LineOut }

/// Reset values (page, register, value), read from the datasheet's register tables (§10.6) by
/// machine: 143 registers; others reset to 0 or are not described.
const DEFAULTS: &[(u8, u8, u8)] = &[
    (0, 3, 0x10), (0, 4, 0x04), (0, 11, 0x01), (0, 15, 0x80), (0, 16, 0x80), (0, 17, 0xFF), (0, 18, 0xFF), (0, 19, 0x78), (0, 20, 0x78),
    (0, 21, 0x78), (0, 22, 0x78), (0, 23, 0x78), (0, 24, 0x78), (0, 27, 0xFE), (0, 30, 0xFE), (0, 43, 0x80), (0, 44, 0x80), (0, 51, 0x04), (0, 58, 0x04), (0, 65, 0x04), (0, 72, 0x04),
    (0, 79, 0x02), (0, 102, 0x02), (0, 107, 0x30),
    // page 1: the coefficients of the effects filters (left 1..20, right 27..46) and de-emphasis
    (1, 1, 0x6B), (1, 2, 0xE3), (1, 3, 0x96), (1, 4, 0x66), (1, 5, 0x67), (1, 6, 0x5D), (1, 7, 0x6B), (1, 8, 0xE3), (1, 9, 0x96), (1, 10, 0x66),
    (1, 11, 0x67), (1, 12, 0x5D), (1, 13, 0x7D), (1, 14, 0x83), (1, 15, 0x84), (1, 16, 0xEE), (1, 17, 0x7D), (1, 18, 0x83), (1, 19, 0x84), (1, 20, 0xEE),
    (1, 21, 0x39), (1, 22, 0x55), (1, 23, 0xF3), (1, 24, 0x2D), (1, 25, 0x53), (1, 26, 0x7E),
    (1, 27, 0x6B), (1, 28, 0xE3), (1, 29, 0x96), (1, 30, 0x66), (1, 31, 0x67), (1, 32, 0x5D), (1, 33, 0x6B), (1, 34, 0xE3),
    (1, 35, 0x96), (1, 36, 0x66), (1, 37, 0x67), (1, 38, 0x5D), (1, 39, 0x7D), (1, 40, 0x83), (1, 41, 0x84), (1, 42, 0xEE),
];

#[derive(emu_snap::Snap)]
pub struct Tlv320aic3104 { regs: Paged, pub output: Output }

impl Tlv320aic3104 {
    pub fn new(output: Output) -> Self { Tlv320aic3104 { regs: Paged::new(DEFAULTS, false), output } }
    pub fn reg(&self, page: u8, r: u8) -> u8 { self.read_reg(page, r) }

    fn read_reg(&self, page: u8, r: u8) -> u8 {
        if page == 0 {
            match r {
                1 => return 0,
                94 => {
                    let g = |reg: u8, b: u8| self.regs.bit(0, reg, b) as u8;
                    return g(37, 7) << 7 | g(37, 6) << 6 | g(86, 0) << 4 | g(93, 0) << 3 | g(51, 0) << 2 | g(65, 0) << 1;
                }
                _ => {}
            }
        }
        self.regs.get(page, r)
    }
    fn set(&mut self, r: u8, v: u8) {
        if self.regs.page == 0 {
            match r {
                1 => { if v & 0x80 != 0 { self.regs.reset(); } return; }
                94..=97 => return,                                         // status: read only
                _ => {}
            }
        }
        self.regs.set(r, v);
    }
    fn port(&self) -> Port {
        let v = self.regs.get(0, 9);
        let framing = match v >> 6 { 0 => Framing::I2s, 1 => Framing::DspA, 2 => Framing::RightJustified, _ => Framing::LeftJustified };
        Port { framing, bits: [16, 20, 24, 32][(v >> 4 & 3) as usize], master: self.regs.get(0, 8) & 0xC0 != 0 }
    }
}

impl AudioChip for Tlv320aic3104 {
    fn playback(&self) -> Path {
        let r = &self.regs;
        let p37 = r.get(0, 37);
        let on = p37 & 0xC0 != 0;
        let dp = r.get(0, 7);
        let path = |code: u8, own: Src, other: Src| match code { 1 => own, 2 => other, 3 => Src::Mix, _ => Src::Zero };
        let mut route = [path(dp >> 3 & 3, Src::Left, Src::Right), path(dp >> 1 & 3, Src::Right, Src::Left)];
        let (routing, level) = match self.output { Output::Headphone => ([47, 64], [51, 65]), Output::LineOut => ([82, 92], [86, 93]) };
        let mut db = [0.0; 2];
        let mutes = [r.bit(0, 43, 7), r.bit(0, 44, 7)];
        for ch in 0..2 {
            let (rt, lv) = (r.get(0, routing[ch]), r.get(0, level[ch]));
            let driven = p37 >> (7 - ch) & 1 != 0 && rt & 0x80 != 0 && lv & 0x09 == 0x09 && !mutes[ch];
            if !driven { route[ch] = Src::Zero; }
            db[ch] = -((r.get(0, 43 + ch as u8) & 0x7F) as f32) * 0.5 - (rt & 0x7F) as f32 * 0.5 + (lv >> 4).min(9) as f32;
        }
        Path { on, muted: mutes[0] && mutes[1], gain_db: db, route, port: self.port() }
    }

    fn capture(&self) -> Path {
        let r = &self.regs;
        let power = [r.bit(0, 19, 2), r.bit(0, 22, 2)];
        let on = power[0] || power[1];
        let mutes = [r.bit(0, 15, 7), r.bit(0, 16, 7)];
        let mut route = [Src::Left, Src::Right];
        let mut db = [0.0; 2];
        for ch in 0..2 {
            let level = r.get(0, [19, 22][ch]) >> 3 & 0x0F;
            if !power[ch] || mutes[ch] || level == 0x0F { route[ch] = Src::Zero; }
            db[ch] = (r.get(0, 15 + ch as u8) & 0x7F).min(119) as f32 * 0.5 - level.min(8) as f32 * 1.5;
        }
        Path { on, muted: mutes[0] && mutes[1], gain_db: db, route, port: self.port() }
    }

    /// Full-scale input 0.707 V rms, single-ended (datasheet, p. 8).
    fn microphone(&self) -> Mic { Mic::on_adc(-3.0) }
    fn set_reset(&mut self, asserted: bool) { if asserted { self.regs.reset(); } }
}

impl I2cDevice for Tlv320aic3104 {
    fn start(&mut self, read: bool) -> bool { self.regs.p.start(read); true }
    fn write(&mut self, b: u8) -> bool {
        if let Some(a) = self.regs.p.write(b) { self.set(a, b); self.regs.next(); }
        true
    }
    fn read(&mut self) -> u8 { let v = self.read_reg(self.regs.page, self.regs.p.ptr); self.regs.next(); v }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::test_bus::{rd, wr};

    fn seq(c: &mut Tlv320aic3104, s: &[(u8, u8)]) { for &(r, v) in s { wr(c, r, v); } }

    #[test]
    fn linux_aic3x_init_and_a_line_out_route() {
        // linux tlv320aic3x.c (0c2bc7e7) aic3x_init (L1567-1639): page 0, software reset,
        // DACs muted at DEFAULT_VOL (0x7F - 0x50 = 0x2F: -23.5 dB), every DAC route on at
        // DEFAULT_VOL, the outputs unmuted, ADC PGAs at DEFAULT_GAIN (0x20: +16 dB), LINE1 into
        // the ADCs at 0 dB
        let mut c = Tlv320aic3104::new(Output::LineOut);
        seq(&mut c, &[(0, 0), (1, 0x80)]);
        assert_eq!(rd(&mut c, 1), 0, "self-clearing");
        seq(&mut c, &[(43, 0x2F | 0x80), (44, 0x2F | 0x80), (47, 0x2F | 0x80), (64, 0x2F | 0x80), (54, 0x2F | 0x80),
                      (71, 0x2F | 0x80), (82, 0x2F | 0x80), (92, 0x2F | 0x80)]);
        for r in [86, 93, 51, 65, 58, 72] { let v = rd(&mut c, r); wr(&mut c, r, v | 0x08); }
        seq(&mut c, &[(15, 0x20), (16, 0x20), (19, 0x00), (22, 0x00)]);
        assert!(!c.playback().on && !c.capture().on, "DAPM has powered nothing yet");
        // aic3x_hw_params (L1118-1124): LDAC2LCH | RDAC2RCH at 48 kHz; 16-bit I2S (L1066-1080)
        wr(&mut c, 7, 0x0A);
        wr(&mut c, 9, 0x00);
        // DAPM for a line-out playback and capture: "Left/Right DAC" (DAC_PWR bits 7, 6, L646),
        // "Left/Right Line Out" (LLOPM_CTRL/RLOPM_CTRL bit 0, L651), "Left/Right ADC"
        // (LINE1x_2_xADC_CTRL bit 2, L666); then the DAI unmute clears the DAC mute bits
        let v = rd(&mut c, 37); wr(&mut c, 37, v | 0xC0);
        for r in [86, 93] { let v = rd(&mut c, r); wr(&mut c, r, v | 0x01); }
        for r in [19, 22] { let v = rd(&mut c, r); wr(&mut c, r, v | 0x04); }
        for r in [43, 44] { let v = rd(&mut c, r); wr(&mut c, r, v & 0x7F); }
        let p = c.playback();
        assert!(p.live());
        assert_eq!(p.route, [Src::Left, Src::Right]);
        assert_eq!(p.gain_db, [-47.0, -47.0], "DAC -23.5 dB and DAC_L1 to LOP -23.5 dB");
        assert_eq!(p.port, Port { framing: Framing::I2s, bits: 16, master: false });
        assert_eq!(rd(&mut c, 94), 0xC0 | 0x18, "DACs and both LOPs powered");
        let m = c.capture();
        assert!(m.live());
        assert_eq!(m.gain_db, [16.0, 16.0]);
        let mut h = Tlv320aic3104::new(Output::Headphone);
        seq(&mut h, &[(7, 0x0A), (37, 0xC0), (43, 0x00), (44, 0x00)]);
        assert_eq!(h.playback().route, [Src::Zero, Src::Zero], "nothing routed to the headphone drivers");
        seq(&mut h, &[(47, 0x80 | 12), (64, 0x80 | 12), (51, 0x29), (65, 0x29)]);
        assert_eq!(h.playback().gain_db, [-6.0 + 2.0, -4.0]);
    }

    #[test]
    fn capture_from_mic1() {
        let mut c = Tlv320aic3104::new(Output::LineOut);
        assert!(!c.capture().on);
        seq(&mut c, &[(19, 0x04), (22, 0x04), (15, 40), (16, 0x80)]);       // MIC1 at 0 dB, left PGA +20 dB, right muted
        let m = c.capture();
        assert!(m.live());
        assert_eq!(m.route, [Src::Left, Src::Zero]);
        assert_eq!(m.gain_db[0], 20.0);
    }
}
