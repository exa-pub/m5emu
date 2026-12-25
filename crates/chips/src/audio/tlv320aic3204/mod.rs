//! TLV320AIC3204 stereo audio codec (Texas Instruments): two ADCs behind microphone PGAs, two
//! DACs into headphone (HPL/HPR) and line (LOL/LOR) drivers, an I2S/DSP/RJF/LJF port, paged
//! registers, I2C control at 0x18 (datasheet SLOS602E §9.3.8.1: "responds to the I2C address
//! of 0011000").
//!
//! The register file follows the Application Reference Guide (SLAA557, November 2012, §5
//! "Register map"): register 0 of every page selects the page, P0_R1 bit 0 is a
//! self-clearing software reset, and the reset values of pages 0 and 1 are the guide's. The
//! audio paths are decoded from the clock divider power bits (NDAC/MDAC P0_R11-12,
//! NADC/MADC P0_R18-19), the interface (P0_R27: format and word length, BCLK/WCLK
//! direction), the DAC setup (P0_R63: channel power and data path, P0_R64: mutes), the DAC
//! volumes (P0_R65-66: signed, 0.5 dB, -63.5..+24 dB), the ADC setup, mutes and volumes
//! (P0_R81-84: signed, 0.5 dB, -12..+20 dB), the analog block power (P1_R2 bit 3), the output
//! driver power, routing and gains (P1_R9, P1_R12-19: signed 1 dB, -6..+29 dB, bit 6 mute)
//! and the MICPGA volumes (P1_R59-60: 0.5 dB, bit 7 forces 0 dB). Which driver pair carries
//! the board's sound is given at construction.
//!
//! Guesses (listed in the README): the input routing to the MICPGAs (P1_R52-57) is taken as
//! connected; the PLL, the processing blocks and their coefficient RAM, the AGC, DRC and
//! beep generator are stored but not modelled; register access auto-increments within a page.
use super::{AudioChip, Framing, Mic, Paged, Path, Port, Src};
use esp_periph::i2c::I2cDevice;

pub const ADDRESS: u8 = 0x18;

/// The driver pair the board's speaker or line out hangs on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub enum Output { Headphone, LineOut }

/// Reset values (page, register, value), SLAA557 §5.2-5.3; registers not listed reset to 0.
const DEFAULTS: &[(u8, u8, u8)] = &[
    (0, 5, 0x11), (0, 6, 0x04), (0, 11, 0x01), (0, 12, 0x01), (0, 14, 0x80), (0, 15, 0x02), (0, 17, 0x08),
    (0, 18, 0x01), (0, 19, 0x01), (0, 20, 0x80), (0, 21, 0x01), (0, 23, 0x04), (0, 26, 0x01), (0, 30, 0x01),
    (0, 54, 0x02), (0, 55, 0x02), (0, 56, 0x02), (0, 60, 0x01), (0, 61, 0x01), (0, 63, 0x14), (0, 64, 0x0C),
    (0, 68, 0x6C), (0, 69, 0x38), (0, 75, 0xEE), (0, 76, 0x10), (0, 77, 0xD8), (0, 78, 0x7E), (0, 79, 0xE3),
    (0, 82, 0x88), (0, 88, 0x7F),
    (1, 2, 0x08), (1, 11, 0x10), (1, 16, 0x40), (1, 17, 0x40), (1, 18, 0x40), (1, 19, 0x40), (1, 59, 0x80), (1, 60, 0x80),
];

/// A 6-bit two's complement driver gain in dB.
fn driver_db(v: u8) -> f32 { (((v & 0x3F) << 2) as i8 >> 2) as f32 }

#[derive(emu_snap::Snap)]
pub struct Tlv320aic3204 { regs: Paged, pub output: Output }

impl Tlv320aic3204 {
    pub fn new(output: Output) -> Self { Tlv320aic3204 { regs: Paged::new(DEFAULTS, false), output } }
    /// Register `r` of page `page`.
    pub fn reg(&self, page: u8, r: u8) -> u8 { self.regs.get(page, r) }

    fn set(&mut self, r: u8, v: u8) {
        if self.regs.page == 0 && r == 1 {
            if v & 1 != 0 { self.regs.reset(); }                         // self-clearing software reset
            return;
        }
        self.regs.set(r, v);
    }
    fn read_reg(&self, r: u8) -> u8 {
        if self.regs.page == 0 && r == 1 { 0 } else { self.regs.get(self.regs.page, r) }
    }

    fn port(&self) -> Port {
        let v = self.regs.get(0, 27);
        let framing = match v >> 6 { 0 => Framing::I2s, 1 => Framing::DspA, 2 => Framing::RightJustified, _ => Framing::LeftJustified };
        Port { framing, bits: [16, 20, 24, 32][(v >> 4 & 3) as usize], master: v & 0x0C != 0 }
    }
    fn analog_on(&self) -> bool { !self.regs.bit(1, 2, 3) }
}

impl AudioChip for Tlv320aic3204 {
    fn playback(&self) -> Path {
        let r = &self.regs;
        let setup = r.get(0, 63);
        let on = self.analog_on() && r.bit(0, 11, 7) && r.bit(0, 12, 7) && setup & 0xC0 != 0;
        let data = |field: u8, own: Src, other: Src| match field { 1 => own, 2 => other, 3 => Src::Mix, _ => Src::Zero };
        let mut route = [data(setup >> 4 & 3, Src::Left, Src::Right), data(setup >> 2 & 3, Src::Right, Src::Left)];
        let mutes = [r.bit(0, 64, 3), r.bit(0, 64, 2)];
        let (pwr, routing, gain) = match self.output { Output::Headphone => ([5, 4], [12, 13], [16, 17]), Output::LineOut => ([3, 2], [14, 15], [18, 19]) };
        let mut db = [0.0; 2];
        for ch in 0..2 {
            let driver_on = r.bit(1, 9, pwr[ch]) && r.bit(1, routing[ch], 3) && !r.bit(1, gain[ch], 6);
            if !(setup >> (7 - ch) & 1 != 0 && driver_on && !mutes[ch]) { route[ch] = Src::Zero; }
            db[ch] = r.get(0, 65 + ch as u8) as i8 as f32 * 0.5 + driver_db(r.get(1, gain[ch]));
        }
        Path { on, muted: mutes[0] && mutes[1], gain_db: db, route, port: self.port() }
    }

    fn capture(&self) -> Path {
        let r = &self.regs;
        let on = self.analog_on() && r.bit(0, 18, 7) && r.bit(0, 19, 7) && r.get(0, 81) & 0xC0 != 0;
        let mutes = [r.bit(0, 82, 7), r.bit(0, 82, 3)];
        let mut route = [Src::Left, Src::Right];
        let mut db = [0.0; 2];
        for ch in 0..2 {
            if !r.bit(0, 81, 7 - ch as u8) || mutes[ch] { route[ch] = Src::Zero; }
            let pga = r.get(1, 59 + ch as u8);
            let pga_db = if pga & 0x80 != 0 { 0.0 } else { (pga & 0x7F).min(0x5F) as f32 * 0.5 };
            let vol = ((r.get(0, 83 + ch as u8) << 1) as i8 >> 1) as f32 * 0.5;    // 7-bit two's complement
            db[ch] = pga_db + vol;
        }
        Path { on, muted: mutes[0] && mutes[1], gain_db: db, route, port: self.port() }
    }

    /// Full-scale input 0.5 V rms at a common mode of 0.9 V (datasheet, p. 9).
    fn microphone(&self) -> Mic { Mic::on_adc(-6.0) }
    fn set_reset(&mut self, asserted: bool) { if asserted { self.regs.reset(); } }
}

impl I2cDevice for Tlv320aic3204 {
    fn start(&mut self, read: bool) -> bool { self.regs.p.start(read); true }
    fn write(&mut self, b: u8) -> bool {
        if let Some(a) = self.regs.p.write(b) { self.set(a, b); self.regs.next(); }
        true
    }
    fn read(&mut self) -> u8 { let v = self.read_reg(self.regs.p.ptr); self.regs.next(); v }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::test_bus::{rd, wr};

    fn seq(c: &mut Tlv320aic3204, s: &[(u8, u8)]) { for &(r, v) in s { wr(c, r, v); } }

    /// ESPHome aic3204.cpp (e7756d91) AIC3204_INIT (L17-87), then the deferred power-up of
    /// setup (L94-103): DAC_CH_SET1 0xD4, volume, unmute (write_volume_ L147-162 writes
    /// `-127 + volume * 175`, write_mute_ L137-145).
    fn esphome_setup(c: &mut Tlv320aic3204, v: i8) {
        seq(c, &[(0x00, 0x00), (0x01, 0x01), (0x0B, 0x82), (0x0C, 0x82), (0x0E, 0x80), (0x1B, 0x30), (0x38, 0x02),
                 (0x1F, 0x01), (0x20, 0x01), (0x3C, 0x01), (0x00, 0x01), (0x02, 0x09), (0x01, 0x08), (0x02, 0x01),
                 (0x0A, 0x40), (0x03, 0x00), (0x04, 0x00), (0x7B, 0x01), (0x14, 0x25), (0x0C, 0x08), (0x0D, 0x08),
                 (0x0E, 0x08), (0x0F, 0x08), (0x10, 0x3E), (0x11, 0x3E), (0x12, 0x00), (0x13, 0x00), (0x09, 0x3C)]);
        assert!(!c.playback().on, "DACs still down until the deferred power-up");
        wr(c, 0x00, 0x00);
        wr(c, 0x3F, 0xD4);
        seq(c, &[(0x00, 0x00), (0x41, v as u8), (0x42, v as u8), (0x00, 0x00), (0x40, 0x00)]);
    }

    #[test]
    fn esphome_brings_up_the_dac_into_the_headphone_and_line_drivers() {
        let mut c = Tlv320aic3204::new(Output::LineOut);
        esphome_setup(&mut c, 0);                                         // volume 127/175: 0 dB
        let p = c.playback();
        assert!(p.live());
        assert_eq!(p.port, Port { framing: Framing::I2s, bits: 32, master: false });
        assert_eq!(p.route, [Src::Left, Src::Right]);
        assert_eq!(p.gain_db, [0.0, 0.0]);
        let mut h = Tlv320aic3204::new(Output::Headphone);
        esphome_setup(&mut h, 48);                                        // volume 1.0: +24 dB, HP driver -2 dB
        assert_eq!(h.playback().gain_db, [22.0, 22.0]);
        // set_mute_on (L117-120): DAC_CH_SET2 mute bits 2-3
        seq(&mut h, &[(0x00, 0x00), (0x40, 0x0C)]);
        assert!(h.playback().muted);
        assert!(!h.capture().on, "the ADC dividers are not powered");
    }

    #[test]
    fn pages_reset_and_signed_volumes() {
        let mut c = Tlv320aic3204::new(Output::Headphone);
        assert_eq!(rd(&mut c, 64), 0x0C, "DACs muted at reset");
        wr(&mut c, 0, 1);
        assert_eq!(rd(&mut c, 0), 1, "register 0 reads the page");
        assert_eq!(rd(&mut c, 16), 0x40, "HPL muted at reset");
        assert_eq!(rd(&mut c, 2), 0x08, "analog blocks disabled at reset");
        wr(&mut c, 59, 0x20);
        wr(&mut c, 0, 0);
        wr(&mut c, 83, 0x68);                                             // -12 dB
        seq(&mut c, &[(18, 0x81), (19, 0x82), (81, 0xC0), (82, 0x00)]);
        wr(&mut c, 0, 1); wr(&mut c, 2, 0x01); wr(&mut c, 0, 0);
        let m = c.capture();
        assert!(m.live());
        assert_eq!(m.gain_db, [16.0 - 12.0, 0.0], "MICPGA 0x20 = 16 dB on the left, the right forced to 0 dB");
        wr(&mut c, 1, 1);                                                 // software reset
        assert_eq!([rd(&mut c, 1), rd(&mut c, 83), rd(&mut c, 0)], [0, 0, 0]);
        assert!(!c.capture().on);
    }
}
