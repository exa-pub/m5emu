//! ES8311 mono audio codec (Everest Semiconductor): one ADC with a microphone PGA or a PDM
//! microphone input, one DAC with a headphone/line driver, an I2S/PCM serial port, I2C control
//! at 0x18 (CE low) or 0x19 (CE high).
//!
//! The register file follows the datasheet (rev 10.0, January 2021, §8 "Configuration
//! register definition", the Waveshare copy linked in the README): every register 0x00-0x45,
//! 0xFA, 0xFC-0xFF with its reset default, the chip ID 0x83 0x11 and version 0x00 read-only,
//! INI_REG (0xFA bit 0) restoring the defaults. The audio path is decoded from the power-down,
//! clock-enable, mute, volume, gain and serial-port registers into [`Path`]s.
//!
//! Guesses (listed in the README): the datasheet's register 0x01 header says default 0x00
//! while its bit table marks ANACLKADC_ON and ANACLKDAC_ON on by default; the model takes the
//! header. Register reads and writes continue at the next address (the datasheet only shows
//! single-byte transfers). The chip state machine flag (0xFC) reads S0. The ALC, DRC, the
//! equalisers, the ADC-to-DAC loopback (0x44 bit 7) and the power-up sequencing delays are
//! not modelled: the path is on as soon as its bits say so.
use super::{AudioChip, Framing, Mic, Path, Port, Regs, Src, steps_db};
use esp_periph::i2c::I2cDevice;

/// I2C address: 0b0011_00x, x = CE (datasheet §5 "I2C interface").
pub fn address(ce_high: bool) -> u8 { 0x18 | ce_high as u8 }

/// Reset defaults, datasheet §8 (registers not listed reset to 0).
const DEFAULTS: &[(u8, u8)] = &[
    (0x00, 0x1F), (0x03, 0x10), (0x04, 0x10), (0x06, 0x03), (0x08, 0xFF), (0x0C, 0x20),
    (0x0D, 0xFC), (0x0E, 0x6A), (0x10, 0x13), (0x11, 0x7C), (0x12, 0x02), (0x13, 0x40),
    (0x14, 0x10), (0x16, 0x04), (0x1B, 0x0C), (0x1C, 0x4C), (0x37, 0x08),
    (0xFD, 0x83), (0xFE, 0x11), (0xFF, 0x00),
];

pub const CHIP_ID: [u8; 2] = [0x83, 0x11];

#[derive(emu_snap::Snap)]
pub struct Es8311 { regs: Regs }

impl Default for Es8311 { fn default() -> Self { Self::new() } }

impl Es8311 {
    pub fn new() -> Self { Es8311 { regs: Regs::new(DEFAULTS) } }
    pub fn reg(&self, a: u8) -> u8 { self.regs.get(a) }

    fn set(&mut self, a: u8, v: u8) {
        match a {
            0xFC..=0xFF => {}                                            // flags, chip ID, version: read only
            0xFA => {
                // INI_REG: reset registers to default except itself
                if v & 1 != 0 { self.regs.reset(); }
                self.regs.r[0xFA] = v;
            }
            _ => self.regs.r[a as usize] = v,
        }
    }

    /// The internal master clock runs: from the MCLK pin (MCLK_ON) or, with MCLK_SEL, from BCLK (BCLK_ON).
    fn clocked(&self) -> bool {
        let r = &self.regs;
        if r.bit(0x01, 7) { r.bit(0x01, 4) } else { r.bit(0x01, 5) }
    }
    /// The state machine is on and the analog part is out of power-down with VMID up.
    fn core_on(&self) -> bool {
        let r = &self.regs;
        r.bit(0x00, 7) && !r.bit(0x00, 4) && !r.bit(0x0D, 7) && r.get(0x0D) & 3 != 0 && self.clocked()
    }
    /// Serial port of SDP in (0x09) or out (0x0A): format bits 1:0, LRP bit 5, word length 4:2.
    fn port(&self, a: u8) -> (Port, bool) {
        let v = self.regs.get(a);
        let lrp = v & 0x20 != 0;
        let framing = match v & 3 {
            1 => Framing::LeftJustified,
            3 => if lrp { Framing::DspB } else { Framing::DspA },
            _ => Framing::I2s,                                           // 2 is reserved
        };
        let bits = match (v >> 2) & 7 { 1 => 20, 2 => 18, 3 => 16, 4 => 32, _ => 24 };
        // in I2S and left-justified modes LRP swaps left and right
        let swapped = lrp && matches!(framing, Framing::I2s | Framing::LeftJustified);
        (Port { framing, bits, master: self.regs.bit(0x00, 6) }, swapped)
    }
}

impl AudioChip for Es8311 {
    fn playback(&self) -> Path {
        let r = &self.regs;
        let on = self.core_on() && !r.bit(0x00, 0) && !r.bit(0x12, 1) && r.bit(0x01, 2);
        let (port, swapped) = self.port(0x09);
        // SDP_IN_SEL: left (0) or right (1) slot to the DAC
        let src = if r.bit(0x09, 7) != swapped { Src::Right } else { Src::Left };
        let db = steps_db(r.get(0x32), 0xBF, 0.5);                       // 0x00 -95.5 dB .. 0xBF 0 dB .. 0xFF +32 dB
        Path { on, muted: r.bit(0x09, 6) || r.get(0x31) & 0x60 != 0, gain_db: [db, db], route: [src, Src::Zero], port }
    }

    fn capture(&self) -> Path {
        let r = &self.regs;
        let dmic = r.bit(0x14, 6);
        let analog_up = !r.bit(0x0E, 6) && !r.bit(0x0E, 5);              // PGA and modulator
        let on = self.core_on() && !r.bit(0x00, 1) && r.bit(0x01, 3) && (dmic || analog_up);
        let (port, swapped) = self.port(0x0A);
        // the analog input exists only with LINSEL (Mic1p-Mic1n); the PDM input with DMIC_ON
        let adc = if dmic || r.bit(0x14, 4) { Src::Left } else { Src::Zero };
        let pga = if dmic { 0.0 } else { (r.get(0x14) & 0x0F).min(10) as f32 * 3.0 };
        let db = pga + (r.get(0x16) & 7) as f32 * 6.0 + steps_db(r.get(0x17), 0xBF, 0.5);
        // ADCDAT_SEL: what the left and right slots of ASDOUT carry; the DAC is mono, so DACL
        // and DACR are both its signal
        let mut route = match (r.get(0x44) >> 4) & 7 {
            0 => [adc, adc],
            1 => [adc, Src::Zero],
            2 => [Src::Zero, adc],
            4 => [Src::Echo(0), adc],
            5 => [adc, Src::Echo(0)],
            6 => [Src::Echo(0), Src::Echo(0)],
            _ => [Src::Zero, Src::Zero],
        };
        if swapped { route.swap(0, 1); }
        Path { on, muted: r.bit(0x0A, 6), gain_db: [db, db], route, port }
    }

    /// Full-scale input AVDD / 3.3 V rms ([datasheet](https://files.waveshare.com/wiki/common/ES8311.DS.pdf), p. 11);
    /// with DMIC_ON the microphone is a digital one.
    /// 0.9 * AVDD / 3.3 V rms between OUTP and OUTN (datasheet, p. 12).
    fn line_out_dbv(&self) -> f32 { -0.9 }
    fn microphone(&self) -> Mic { if self.regs.bit(0x14, 6) { Mic::DIGITAL } else { Mic::on_adc(0.0) } }
    fn set_reset(&mut self, asserted: bool) { if asserted { self.regs.reset(); } }
}

impl I2cDevice for Es8311 {
    fn start(&mut self, read: bool) -> bool { self.regs.p.start(read); true }
    fn write(&mut self, b: u8) -> bool {
        if let Some(a) = self.regs.p.write(b) { self.set(a, b); self.regs.p.ptr = a.wrapping_add(1); }
        true
    }
    fn read(&mut self) -> u8 { let a = self.regs.p.ptr; self.regs.p.ptr = a.wrapping_add(1); self.regs.get(a) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::test_bus::{rd, update, wr};

    #[test]
    fn chip_id_and_defaults_read_back_and_are_read_only() {
        let mut c = Es8311::new();
        assert_eq!([rd(&mut c, 0xFD), rd(&mut c, 0xFE), rd(&mut c, 0xFF)], [0x83, 0x11, 0x00]);
        wr(&mut c, 0xFD, 0);
        assert_eq!(rd(&mut c, 0xFD), 0x83);
        assert_eq!(rd(&mut c, 0x0D), 0xFC);
        assert_eq!(rd(&mut c, 0x00), 0x1F);
        assert!(!c.playback().on && !c.capture().on, "powered down at reset");
        wr(&mut c, 0x32, 0xBF);
        wr(&mut c, 0xFA, 0x01);                                          // INI_REG
        assert_eq!(rd(&mut c, 0x32), 0x00);
        assert_eq!(rd(&mut c, 0xFA), 0x01, "INI_REG keeps its own value");
    }

    // esp_codec_dev es8311.c (esp-adf dc76461e), transcribed: es8311_open (L500-579), with a
    // codec_cfg of ES8311 slave, MCLK used, not inverted, DAC reference on (no_dac_ref false).
    fn esp_codec_dev_open(c: &mut Es8311, master: bool) {
        let v = rd(c, 0x0D);                                             // L510
        if v != 0xFA { wr(c, 0x0D, 0xFA); }
        wr(c, 0x44, 0x08); wr(c, 0x44, 0x08);                            // L516-518
        wr(c, 0x01, 0x30); wr(c, 0x02, 0x00); wr(c, 0x03, 0x10); wr(c, 0x16, 0x24);   // L520-523
        wr(c, 0x04, 0x10); wr(c, 0x05, 0x00); wr(c, 0x0B, 0x00); wr(c, 0x0C, 0x00);   // L524-527
        wr(c, 0x10, 0x1F); wr(c, 0x11, 0x7F); wr(c, 0x00, 0x80);                     // L528-530
        let v = rd(c, 0x00);                                             // L532-540
        wr(c, 0x00, if master { v | 0x40 } else { v & 0xBF });
        wr(c, 0x01, 0x3F & 0x7F & !0x40);                                // L543-555: use_mclk, not inverted
        update(c, 0x06, 0x20, 0);                                        // L557-563: SCLK not inverted
        wr(c, 0x13, 0x10); wr(c, 0x1B, 0x0A); wr(c, 0x1C, 0x6A);         // L565-567
        wr(c, 0x44, 0x58);                                               // L570: ADCL + DACR reference
    }
    // es8311_set_fs (L608-618): es8311_set_bits_per_sample (L206-231), es8311_config_fmt
    // ES_I2S_NORMAL (L169-204), es8311_config_sample (L415-490) for 16 kHz at MCLK 256 fs
    // (coeff_div L69: pre_div 3, mult 1, adc_div 1, dac_div 1, fs_mode 0, lrck 0x00 0xff, bclk_div 4, osr 0x10 0x20).
    fn esp_codec_dev_set_fs_16k_16bit(c: &mut Es8311) {
        update(c, 0x09, 0, 0x0c); update(c, 0x0A, 0, 0x0c);
        let (d, a) = (rd(c, 0x09), rd(c, 0x0A));
        wr(c, 0x09, d & 0xFC); wr(c, 0x0A, a & 0xFC);
        let v = rd(c, 0x02) & 7; wr(c, 0x02, v | (3 - 1) << 5);
        wr(c, 0x05, 0x00);
        let v = rd(c, 0x03) & 0x80; wr(c, 0x03, v | 0x10);
        let v = rd(c, 0x04) & 0x80; wr(c, 0x04, v | 0x20);
        let v = rd(c, 0x07) & 0xC0; wr(c, 0x07, v);
        wr(c, 0x08, 0xFF);
        let v = rd(c, 0x06) & 0xE0; wr(c, 0x06, v | (4 - 1));
    }
    // es8311_enable(true) (L620-667) in WORK_MODE_BOTH: es8311_start (L263-331), then es8311_set_mute(false) (L333-348).
    fn esp_codec_dev_enable(c: &mut Es8311, digital_mic: bool) {
        wr(c, 0x00, 0x80);
        wr(c, 0x01, 0x3F);
        let (d, a) = (rd(c, 0x09) & 0xBF, rd(c, 0x0A) & 0xBF);
        wr(c, 0x09, d); wr(c, 0x0A, a);
        wr(c, 0x17, 0xBF); wr(c, 0x0E, 0x02); wr(c, 0x12, 0x00); wr(c, 0x14, 0x1A);
        let v = rd(c, 0x14);
        wr(c, 0x14, if digital_mic { v | 0x40 } else { v & !0x40 });
        wr(c, 0x0D, 0x01); wr(c, 0x15, 0x40); wr(c, 0x37, 0x08); wr(c, 0x45, 0x00);
        let v = rd(c, 0x31) & 0x9f; wr(c, 0x31, v);
    }

    #[test]
    fn esp_codec_dev_brings_both_paths_up() {
        let mut c = Es8311::new();
        esp_codec_dev_open(&mut c, false);
        esp_codec_dev_set_fs_16k_16bit(&mut c);
        assert!(!c.playback().on, "open and set_fs leave the analog part down");
        esp_codec_dev_enable(&mut c, false);
        // es8311_set_vol (L350-363): 0 dB maps to 0xBF on the -95.5..+32 dB range; es8311_set_mic_gain(24 dB) writes 0x16 = 4 (L391)
        wr(&mut c, 0x32, 0xBF);
        wr(&mut c, 0x16, 4);
        let p = c.playback();
        assert!(p.live());
        assert_eq!(p.port, Port { framing: Framing::I2s, bits: 16, master: false });
        assert_eq!(p.route, [Src::Left, Src::Zero]);
        assert_eq!(p.gain_db, [0.0, 0.0]);
        wr(&mut c, 0x32, 0xBF - 40);
        assert_eq!(c.playback().gain_db[0], -20.0, "half a decibel a step");
        wr(&mut c, 0x32, 0xBF);
        let m = c.capture();
        assert!(m.live());
        assert_eq!(m.route, [Src::Left, Src::Echo(0)], "0x44 = 0x58: ADC on the left slot, the DAC reference on the right");
        // PGA 0x1A: 30 dB, ADC scale 24 dB, ADC volume 0xBF 0 dB
        assert_eq!(m.gain_db[0], 54.0);
        // es8311_set_mute(true) (L342-343)
        update(&mut c, 0x31, 0x60, 0x60);
        assert!(c.playback().muted && c.capture().live());
    }

    #[test]
    fn esp_codec_dev_suspend_powers_down() {
        let mut c = Es8311::new();
        esp_codec_dev_open(&mut c, false);
        esp_codec_dev_enable(&mut c, true);
        wr(&mut c, 0x0E, 0x62);
        assert!(c.capture().live(), "a PDM microphone runs with the analog PGA down");
        // es8311_suspend (L243-261)
        for (r, v) in [(0x32, 0x00), (0x17, 0x00), (0x0E, 0xFF), (0x12, 0x02), (0x14, 0x00), (0x0D, 0xFA), (0x15, 0x00),
                       (0x02, 0x10), (0x00, 0x00), (0x00, 0x1F), (0x01, 0x30), (0x01, 0x00), (0x45, 0x00), (0x0D, 0xFC), (0x02, 0x00)] {
            wr(&mut c, r, v);
        }
        assert!(!c.playback().on && !c.capture().on);
    }

    #[test]
    fn esphome_setup_plays_at_its_volume() {
        // ESPHome es8311.cpp (e7756d91) ES8311::setup (L41-54), MCLK used, 16-bit in and out,
        // 16 kHz at 256 fs, analog microphone, mic_gain 42 dB (7)
        let mut c = Es8311::new();
        wr(&mut c, 0x00, 0x1F); wr(&mut c, 0x00, 0x00);
        wr(&mut c, 0x01, 0x3F);                                          // configure_clock_ (L118-130)
        update(&mut c, 0x02, 0xF8, (3 - 1) << 5);                        // L141-143
        wr(&mut c, 0x03, 0x10); wr(&mut c, 0x04, 0x20); wr(&mut c, 0x05, 0x00);
        update(&mut c, 0x06, 0x3F, 3); update(&mut c, 0x07, 0x3F, 0); wr(&mut c, 0x08, 0xFF);
        update(&mut c, 0x00, 0x40, 0);                                   // configure_format_ (L171-186)
        wr(&mut c, 0x09, 3 << 2); wr(&mut c, 0x0A, 3 << 2);
        wr(&mut c, 0x14, 0x1A); wr(&mut c, 0x16, 7); wr(&mut c, 0x17, 0xC8);   // configure_mic_ (L188-200)
        wr(&mut c, 0x32, (0.75f32 * 255.0) as u8);                       // set_volume(0.75) (L51, L66-70)
        assert!(!c.playback().on);
        for (r, v) in [(0x0D, 0x01), (0x0E, 0x02), (0x12, 0x00), (0x13, 0x10), (0x1C, 0x6A), (0x37, 0x08), (0x00, 0x80)] {
            wr(&mut c, r, v);                                            // ES8311_POWER_UP (L24-39)
        }
        let p = c.playback();
        assert!(p.live());
        assert_eq!(p.gain_db[0], 0.0, "0.75 of 255 is 0xBF, 0 dB");
        let m = c.capture();
        assert!(m.live());
        assert_eq!(m.route, [Src::Left, Src::Left]);
        assert_eq!(m.gain_db[0], 30.0 + 42.0 + 4.5);
    }

    #[test]
    fn serial_port_bits_decode() {
        let mut c = Es8311::new();
        wr(&mut c, 0x09, 0x80 | 0x20 | (4 << 2) | 3);                    // right slot, LRP, 32-bit, DSP
        let p = c.playback();
        assert_eq!(p.port.framing, Framing::DspB);
        assert_eq!(p.port.bits, 32);
        assert_eq!(p.route[0], Src::Right, "LRP does not swap channels in DSP mode");
        wr(&mut c, 0x09, 0x80 | 0x20 | 1);                               // right slot, inverted polarity, left justified
        assert_eq!(c.playback().route[0], Src::Left);
        assert_eq!(c.playback().port.bits, 24);
        assert_eq!(address(true), 0x19);
    }
}
