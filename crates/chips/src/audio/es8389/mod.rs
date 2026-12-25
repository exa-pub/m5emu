//! ES8389 stereo audio codec (Everest Semiconductor): two microphone PGAs and ADCs, two DACs
//! with line or headphone outputs, an I2S/PCM/TDM port, a chip state machine, I2C control at
//! 0b00100xx (0x10-0x13, x = AD1 AD0).
//!
//! The register file follows the datasheet (the Waveshare copy linked in the README, §8
//! "Register definition"): the defaults of every register it lists, chip ID 0x83 0x89
//! read-only at 0xFD 0xFE, RST_REGS (reg 0x00 bit 7) restoring the other registers, and the
//! state machine reported in 0xF1 (power down 0, normal 13, the value the Linux driver waits
//! for). The audio paths are decoded from the reset and clock-enable bits (0x00, 0x03), the
//! analog enables (0x61, 0x64), the serial ports and mutes (0x20, 0x40), the channel
//! cross-routing (0x23, 0x44), the volumes (0x26-0x28 and 0x46-0x47: 0.5 dB steps, 0 dB at
//! 0xBF) and the PGA gains (0x72-0x73).
//!
//! Guesses (listed in the README): reg 0x00 resets to 0xFE as the datasheet says, although the
//! Linux driver, on resume, takes 0xFF there as a chip that lost power and initialises it; PGA codes 4 and 5, "not
//! allowed", are taken as 9.5 dB; register 0xFF (version) reads 0; register access
//! auto-increments; the state machine reaches "normal" at once; ALC, the ADC-DAC mixers, the
//! echo reference esp_codec_dev selects through 0xF0 and the TDM slot layout are not modelled.
use super::{AudioChip, Framing, Mic, Path, Port, Regs, Src, steps_db};
use esp_periph::i2c::I2cDevice;

/// I2C address for the AD1 and AD0 straps.
pub fn address(ad1: bool, ad0: bool) -> u8 { 0x10 | (ad1 as u8) << 1 | ad0 as u8 }

pub const CHIP_ID: [u8; 2] = [0x83, 0x89];

/// Reset defaults of the datasheet's register list (registers not listed reset to 0).
const DEFAULTS: &[(u8, u8)] = &[
    (0x00, 0xFE), (0x01, 0xE0), (0x08, 0x40), (0x0B, 0x04), (0x0C, 0x01),
    (0x21, 0x1F), (0x22, 0x7F), (0x24, 0x66), (0x25, 0x06), (0x26, 0xBF), (0x27, 0xBF), (0x28, 0xBF),
    (0x2C, 0xC0), (0x41, 0x7F), (0x42, 0x7F), (0x46, 0xBF), (0x47, 0xBF), (0x48, 0xBE),
    (0x60, 0x27), (0x61, 0x08), (0x62, 0x8C), (0x63, 0x08), (0x64, 0x30), (0x69, 0xA0),
    (0x6D, 0x28), (0x6E, 0x88), (0x6F, 0x86), (0x70, 0x66), (0x71, 0x44),
    (0xF0, 0x10), (0xF2, 0x7F), (0xF3, 0xC7), (0xFD, 0x83), (0xFE, 0x89),
];

/// PGA gain of a 0x72/0x73 code (datasheet: 0, 3.5, 6.5, 9.5, then 12.5 at code 6 in 3 dB steps).
fn pga_db(code: u8) -> f32 {
    match code & 0x0F {
        0 => 0.0,
        1 => 3.5,
        2 => 6.5,
        3..=5 => 9.5,
        c => 12.5 + (c.min(14) - 6) as f32 * 3.0,
    }
}

#[derive(emu_snap::Snap)]
pub struct Es8389 { regs: Regs }

impl Default for Es8389 { fn default() -> Self { Self::new() } }

impl Es8389 {
    pub fn new() -> Self { Es8389 { regs: Regs::new(DEFAULTS) } }
    pub fn reg(&self, a: u8) -> u8 { self.read_reg(a) }

    fn csm_normal(&self) -> bool { let r = &self.regs; r.bit(0x00, 0) && !r.bit(0x00, 6) }
    fn read_reg(&self, a: u8) -> u8 {
        match a {
            0xF1 => self.regs.get(0xF1) & 0xE0 | if self.csm_normal() { 13 } else { 0 },
            _ => self.regs.get(a),
        }
    }
    fn set(&mut self, a: u8, v: u8) {
        match a {
            0xFD..=0xFF => {}
            0x00 if v & 0x80 != 0 => { self.regs.reset(); self.regs.r[0] = v; }   // RST_REGS: all but itself
            0xF1 => self.regs.r[0xF1] = v & 0xE0,                         // CSM_STATE is read only
            _ => self.regs.r[a as usize] = v,
        }
    }

    /// Serial port of reg 0x20 (ADC) or 0x40 (DAC): WL 7:5, LRP 4, PTL 3:2.
    fn port(&self, v: u8, tdm: bool) -> (Port, bool) {
        let lrp = v & 0x10 != 0;
        let framing = match (v >> 2) & 3 {
            0 => Framing::I2s,
            1 => Framing::LeftJustified,
            _ => if lrp { Framing::DspB } else { Framing::DspA },
        };
        let framing = if tdm { Framing::Tdm } else { framing };
        let bits = match v >> 5 { 1 => 20, 2 => 18, 3 => 16, 4 => 32, _ => 24 };
        let swapped = lrp && matches!(framing, Framing::I2s | Framing::LeftJustified);
        (Port { framing, bits, master: self.regs.bit(0x01, 0) }, swapped)
    }
}

impl AudioChip for Es8389 {
    fn playback(&self) -> Path {
        let r = &self.regs;
        let on = self.csm_normal() && !r.bit(0x00, 1) && r.bit(0x03, 6) && r.bit(0x61, 7) && r.get(0x4D) & 0x0F == 0;
        let (port, swapped) = self.port(r.get(0x40), false);
        let m = r.get(0x44);
        let mut route = [
            if m & 0x08 != 0 { Src::Mix } else if m & 0x20 != 0 { Src::Right } else { Src::Left },
            if m & 0x04 != 0 { Src::Mix } else if m & 0x10 != 0 { Src::Left } else { Src::Right },
        ];
        if swapped { route.swap(0, 1); }
        let mute = [r.bit(0x40, 1), r.bit(0x40, 0)];                      // DAC1/DAC2_S2P_SWMUTE
        for ch in 0..2 { if mute[ch] { route[ch] = Src::Zero; } }
        let gain = [steps_db(r.get(0x46), 0xBF, 0.5), steps_db(r.get(0x47), 0xBF, 0.5)];
        Path { on, muted: mute[0] && mute[1], gain_db: gain, route, port }
    }

    fn capture(&self) -> Path {
        let r = &self.regs;
        let on = self.csm_normal() && !r.bit(0x00, 2) && r.bit(0x03, 7) && r.bit(0x61, 7) && r.bit(0x64, 7);
        let (port, swapped) = self.port(r.get(0x20), r.bit(0x23, 7));
        let up = [!r.bit(0x64, 5), !r.bit(0x64, 4)];                      // MOD1_RST, MOD2_RST
        let adc = |ch: usize| if up[ch] { [Src::Left, Src::Right][ch] } else { Src::Zero };
        let mut route = [
            if r.bit(0x23, 5) { adc(1) } else { adc(0) },                 // ADC1_CF_SRCSEL: ADC2 to ADC1
            if r.bit(0x23, 4) { adc(0) } else { adc(1) },
        ];
        if swapped { route.swap(0, 1); }
        let mute = [r.bit(0x20, 1), r.bit(0x20, 0)];
        for ch in 0..2 { if mute[ch] { route[ch] = Src::Zero; } }
        let osr = steps_db(r.get(0x26), 0xBF, 0.5);
        let ch_db = |s: Src| match s {
            Src::Right => pga_db(r.get(0x73)) + osr + steps_db(r.get(0x28), 0xBF, 0.5),
            _ => pga_db(r.get(0x72)) + osr + steps_db(r.get(0x27), 0xBF, 0.5),
        };
        Path { on, muted: mute[0] && mute[1], gain_db: [ch_db(route[0]), ch_db(route[1])], route, port }
    }

    /// Full-scale input 2.2 * AVDD / 3.3 V rms ([datasheet](https://files.waveshare.com/wiki/common/ES8389_DS.pdf), p. 12).
    /// 1.85 * AVDD / 3.3 V rms, differential (datasheet, p. 13).
    fn line_out_dbv(&self) -> f32 { 5.3 }
    fn microphone(&self) -> Mic { Mic::on_adc(6.8) }
    fn set_reset(&mut self, asserted: bool) { if asserted { self.regs.reset(); } }
}

impl I2cDevice for Es8389 {
    fn start(&mut self, read: bool) -> bool { self.regs.p.start(read); true }
    fn write(&mut self, b: u8) -> bool {
        if let Some(a) = self.regs.p.write(b) { self.set(a, b); self.regs.p.ptr = a.wrapping_add(1); }
        true
    }
    fn read(&mut self) -> u8 { let a = self.regs.p.ptr; self.regs.p.ptr = a.wrapping_add(1); self.read_reg(a) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::test_bus::{rd, update, wr};

    // esp_codec_dev es8389.c (esp-adf dc76461e), transcribed: es8389_open (L503-627), slave,
    // MCLK used, not inverted, DAC reference on; then es8389_set_fs 16-bit I2S
    // (es8389_config_fmt L264-297, es8389_set_bits_per_sample L299-327).
    fn esp_codec_dev_open(c: &mut Es8389) {
        for (r, v) in [(0xF3, 0x00), (0x00, 0x7E), (0xF3, 0x38), (0x24, 0x64), (0x25, 0x04), (0x45, 0x03), (0x60, 0x2A),
                       (0x61, 0xC9), (0x62, 0x4F), (0x63, 0x06), (0x6B, 0x00), (0x6D, 0x16), (0x6E, 0xAA), (0x6F, 0x66),
                       (0x70, 0x99), (0x23, 0x00), (0x72, 0x10), (0x73, 0x10), (0x10, 0xC4), (0x01, 0x08), (0xF1, 0x00),
                       (0x12, 0x01), (0x13, 0x01), (0x14, 0x01), (0x15, 0x01), (0x16, 0x35), (0x17, 0x09), (0x18, 0x91),
                       (0x19, 0x28), (0x1A, 0x01), (0x1B, 0x01), (0x1C, 0x11), (0x2A, 0x00), (0x20, 0x60), (0x40, 0x60),
                       (0xF0, 0x01), (0x02, 0x00), (0x04, 0x00), (0x05, 0x10), (0x06, 0x00), (0x07, 0xC0), (0x08, 0x00),
                       (0x09, 0xC0), (0x0A, 0x80), (0x0B, 4), (0x0C, 1), (0x0D, 0), (0x0F, 0x10), (0x21, 0x1F),
                       (0x22, 0x7F), (0x2F, 0xC0), (0x30, 0xF4), (0x31, 0x00), (0x44, 0x00), (0x41, 0x7F), (0x42, 0x7F),
                       (0x43, 0x10), (0x49, 0x0F), (0x4C, 0xC0), (0x00, 0x00), (0x03, 0xC1), (0x00, 0x01), (0x4D, 0x00),
                       (0x26, 191), (0x27, 191), (0x28, 191), (0x46, 191), (0x47, 191), (0x48, 95 << 1)] {
            wr(c, r, v);
        }
        update(c, 0x01, 0x01, 0);                                         // L596: slave
        update(c, 0x02, 0xC0, 0);                                         // L601: MCLK
        update(c, 0x02, 0x02, 0);
        update(c, 0x23, 0x80, 0x80);                                      // L615-616: "internal reference"
        wr(c, 0xF0, 0x12 + (1 << 3));
        update(c, 0x02, 0x01, 0);
        update(c, 0x0C, 0xE0, 0x00);                                      // set_fs: I2S
        update(c, 0x20, 0x1C, 0); update(c, 0x40, 0x1C, 0);
        update(c, 0x20, 0xE0, 3 << 5); update(c, 0x40, 0xE0, 3 << 5);    // 16 bits
    }
    // es8389_start (L366-372): es8389_set_bias_on (L249-262)
    fn esp_codec_dev_start(c: &mut Es8389) {
        wr(c, 0x4D, 0x00);
        update(c, 0x69, 0x20, 0x20);
        for (r, v) in [(0x61, 0xD9), (0x64, 0x8F), (0x10, 0xE4), (0x00, 0x01), (0x03, 0xC3), (0x24, 0x6A), (0x25, 0x0A)] { wr(c, r, v); }
    }

    #[test]
    fn chip_id_state_and_reset() {
        let mut c = Es8389::new();
        assert_eq!([rd(&mut c, 0xFD), rd(&mut c, 0xFE)], CHIP_ID);
        assert_eq!(rd(&mut c, 0xF1) & 0x1F, 0, "power down");
        wr(&mut c, 0x46, 0x10);
        wr(&mut c, 0x00, 0xFE);
        assert_eq!(rd(&mut c, 0x46), 0xBF);
        assert_eq!(address(false, true), 0x11);
    }

    #[test]
    fn esp_codec_dev_open_and_start() {
        let mut c = Es8389::new();
        esp_codec_dev_open(&mut c);
        assert_eq!(rd(&mut c, 0xF1) & 0x1F, 13, "the state Linux calls ES8389_STATE_ON");
        assert!(!c.capture().on, "the ADC modulators stay in reset until bias on");
        esp_codec_dev_start(&mut c);
        let p = c.playback();
        assert!(p.live());
        assert_eq!(p.route, [Src::Left, Src::Right]);
        assert_eq!(p.gain_db, [0.0, 0.0]);
        assert_eq!(p.port.bits, 16);
        let m = c.capture();
        assert!(m.live());
        assert_eq!(m.port.framing, Framing::Tdm, "0x23 bit 7 is ADC_STDM_ON");
        assert_eq!(m.gain_db, [0.0, 0.0]);
        // es8389_set_mic_gain(30 dB) (L420-426, L171-205): code 12 on both PGAs, input select 1
        wr(&mut c, 0x72, 0x10 | 12); wr(&mut c, 0x73, 0x10 | 12);
        assert_eq!(c.capture().gain_db, [30.5, 30.5]);
        // es8389_set_vol(-20 dB) (L400-418)
        wr(&mut c, 0x46, 0xBF - 40); wr(&mut c, 0x47, 0xBF - 40);
        assert_eq!(c.playback().gain_db, [-20.0, -20.0]);
        // es8389_set_bias_standby (L235-247)
        update(&mut c, 0x40, 0x03, 0x03);
        assert!(c.playback().muted);
        for (r, v) in [(0x10, 0xD4), (0x61, 0x59), (0x64, 0x00), (0x03, 0x00), (0x00, 0x7E)] { wr(&mut c, r, v); }
        update(&mut c, 0x40, 0x03, 0x00);
        assert!(!c.playback().on && !c.capture().on);
    }

    #[test]
    fn linux_resume_reads_reset_and_state() {
        // linux es8389.c (0c2bc7e7) es8389_resume L1045-1055 reinitialises when reg 0 reads
        // 0xFF, else sets bias on: es8389_set_bias_level L877-884 powers up when 0xF1 is not
        // ES8389_STATE_ON (13)
        let mut c = Es8389::new();
        assert_ne!(rd(&mut c, 0x00), 0xFF, "datasheet default 0xFE (see the README)");
        assert_ne!(rd(&mut c, 0xF1), 13);
        update(&mut c, 0x69, 0x20, 0x20);
        for (r, v) in [(0x61, 0xD9), (0x64, 0x8F), (0x10, 0xE4), (0x00, 0x01), (0x03, 0xC3)] { wr(&mut c, r, v); }
        assert_eq!(rd(&mut c, 0xF1), 13);
        assert!(c.playback().live() && c.capture().live());
    }
}
