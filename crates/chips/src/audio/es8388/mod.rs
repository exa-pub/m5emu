//! ES8388 stereo audio codec (Everest Semiconductor): two ADCs behind microphone PGAs, two
//! DACs into output mixers and two pairs of outputs (LOUT1/ROUT1, LOUT2/ROUT2), an I2S port
//! for each direction, I2C control at 0x10 (AD0 low) or 0x11 (AD0 high). No chip-ID register.
//!
//! The register file follows the datasheet (revision 5.0, July 2018, §6 "Register map", the
//! m5stack copy linked in the README): registers 0-52 with their defaults, SCPReset (reg 0
//! bit 7) restoring them. The audio paths are decoded from the power-management registers
//! (1-4, 43), the serial-port formats (12, 23), the mutes (15, 25), the digital volumes (16,
//! 17, 26, 27: 0.5 dB attenuation steps), the microphone PGAs (9: 3 dB steps), the output
//! mixers (39, 42: DAC to mixer) and the output volumes (46-49: -45 dB at 0, 1.5 dB steps,
//! 0 dB at 30). Which output pair the board takes sound from is given at construction.
//!
//! Guesses (listed in the README): MicAmp codes above 8 (+24 dB, the last in the table; the
//! drivers write 0xBB) are taken as +24 dB; SCPReset leaves the register at its default (bit 7 clear);
//! reads and writes continue at the next register; the ALC, the noise gate, the bypass of the
//! line inputs to the mixers (LI2LO), the 3D and shelving filters, the master-mode clock
//! dividers and the power-up timing are not modelled.
use super::{steps_db, AudioChip, Framing, Path, Port, Regs, Src};
use esp_periph::i2c::I2cDevice;

/// I2C address: 0b001000x, x = AD0 (datasheet §5.2).
pub fn address(ad0_high: bool) -> u8 { 0x10 | ad0_high as u8 }

/// The output pair the board's speaker or line out hangs on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub enum Output { Out1, Out2 }

/// Reset defaults, datasheet §6 (registers not listed reset to 0).
const DEFAULTS: &[(u8, u8)] = &[
    (0, 0x06), (1, 0x5C), (2, 0xC3), (3, 0xFC), (4, 0xC0), (7, 0x7C), (8, 0x80), (11, 0x02),
    (13, 0x06), (14, 0x30), (15, 0x20), (16, 0xC0), (17, 0xC0), (18, 0x38), (19, 0xB0),
    (20, 0x32), (21, 0x06), (24, 0x06), (25, 0x22), (26, 0xC0), (27, 0xC0), (28, 0x08),
    (30, 0x1F), (31, 0xF7), (32, 0xFD), (33, 0xFF), (34, 0x1F), (35, 0xF7), (36, 0xFD),
    (37, 0xFF), (39, 0x38), (40, 0x28), (41, 0x28), (42, 0x38), (51, 0xAA), (52, 0xAA),
];

#[derive(emu_snap::Snap)]
pub struct Es8388 { regs: Regs, pub output: Output }

impl Es8388 {
    pub fn new(output: Output) -> Self { Es8388 { regs: Regs::new(DEFAULTS), output } }
    pub fn reg(&self, a: u8) -> u8 { self.regs.get(a) }

    fn set(&mut self, a: u8, v: u8) {
        if a == 0 && v & 0x80 != 0 { self.regs.reset(); return; }        // SCPReset
        self.regs.r[a as usize] = v;
    }

    /// The analog part is up: PdnAna clear, VMID divider selected.
    fn analog_on(&self) -> bool { let r = &self.regs; !r.bit(1, 3) && r.get(0) & 3 != 0 }

    /// Serial port: word length and format fields of reg 12 (ADC, at bit 2 and 0) or 23 (DAC,
    /// at bit 3 and 1); LRP at bit 5 (ADC) or 6 (DAC).
    fn port(&self, v: u8, wl_shift: u8, fmt_shift: u8, lrp: bool) -> (Port, bool) {
        let framing = match (v >> fmt_shift) & 3 {
            0 => Framing::I2s,
            1 => Framing::LeftJustified,
            2 => Framing::RightJustified,
            _ => if lrp { Framing::DspB } else { Framing::DspA },
        };
        let bits = match (v >> wl_shift) & 7 { 1 => 20, 2 => 18, 3 => 16, 4 => 32, _ => 24 };
        let swapped = lrp && !matches!(framing, Framing::DspA | Framing::DspB);
        (Port { framing, bits, master: self.regs.bit(8, 7) }, swapped)
    }
}

impl AudioChip for Es8388 {
    fn playback(&self) -> Path {
        let r = &self.regs;
        // reg 2: dac_DigPDN, dac_stm_rst, DAC DLL_PDN, dacVref_PDN; reg 43: mclk_dis, dac_dll_pwd
        let on = self.analog_on() && r.get(2) & 0x55 == 0 && r.get(43) & 0x14 == 0;
        let (port, lrp_swap) = self.port(r.get(23), 3, 1, r.bit(23, 6));
        let (en, vol) = match self.output { Output::Out1 => ([5, 4], [46, 47]), Output::Out2 => ([3, 2], [48, 49]) };
        let mut route = if r.bit(29, 5) { [Src::Mix, Src::Mix] } else { [Src::Left, Src::Right] };   // Mono
        if r.bit(23, 7) != lrp_swap { route.swap(0, 1); }                // DACLRSWAP
        let mut gain = [0.0; 2];
        for ch in 0..2 {
            let dac_up = !r.bit(4, 7 - ch as u8);                         // PdnDACL / PdnDACR
            let mixer = r.bit([39, 42][ch], 7);                           // LD2LO / RD2RO
            let zero = r.bit(29, 7 - ch as u8);                           // ZeroL / ZeroR
            if !(dac_up && mixer && r.bit(4, en[ch]) && !zero) { route[ch] = Src::Zero; }
            let dvol = if r.bit(25, 3) { r.get(26) } else { r.get(26 + ch as u8) };   // DACLeR: both from the left
            gain[ch] = -(dvol as f32) * 0.5 + steps_db(r.get(vol[ch]) & 0x3F, 30, 1.5);
        }
        Path { on, muted: r.bit(25, 2), gain_db: gain, route, port }
    }

    fn capture(&self) -> Path {
        let r = &self.regs;
        // reg 2: adc_DigPDN, adc_stm_rst, ADC DLL_PDN, adcVref_PDN; reg 3: PdnADCBiasgen; reg 43: mclk_dis, adc_dll_pwd
        let on = self.analog_on() && r.get(2) & 0xAA == 0 && !r.bit(3, 2) && r.get(43) & 0x18 == 0;
        let (port, swapped) = self.port(r.get(12), 2, 0, r.bit(12, 5));
        let up = |ch: u8| !r.bit(3, 7 - ch) && !r.bit(3, 5 - ch);        // PdnAINx, PdnADCx
        let adc = |ch: u8| if up(ch) { if ch == 0 { Src::Left } else { Src::Right } } else { Src::Zero };
        // DATSEL: what the left and right slots carry
        let mut route = match r.get(12) >> 6 { 0 => [adc(0), adc(1)], 1 => [adc(0), adc(0)], 2 => [adc(1), adc(1)], _ => [adc(1), adc(0)] };
        if swapped { route.swap(0, 1); }
        let ch_gain = |ch: u8| {
            let pga = ((r.get(9) >> if ch == 0 { 4 } else { 0 }) & 0x0F).min(8) as f32 * 3.0;
            let vol = if r.bit(15, 3) { r.get(16) } else { r.get(16 + ch) };     // ADCLeR
            pga - vol as f32 * 0.5
        };
        let gain_of = |s: Src| match s { Src::Right => ch_gain(1), _ => ch_gain(0) };
        Path { on, muted: r.bit(15, 2), gain_db: [gain_of(route[0]), gain_of(route[1])], route, port }
    }

    fn set_reset(&mut self, asserted: bool) { if asserted { self.regs.reset(); } }
}

impl I2cDevice for Es8388 {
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

    // esp_codec_dev es8388.c (esp-adf dc76461e), transcribed: es8388_open (L223-286) for a
    // slave codec, es8388_set_fs (L360-373) 16-bit I2S, es8388_enable(true) (L288-329) in
    // WORK_MODE_BOTH: es8388_start (L84-116).
    fn esp_codec_dev_bring_up(c: &mut Es8388) {
        for (r, v) in [(25, 0x04), (1, 0x50), (2, 0x00), (0x35, 0xA0), (0x37, 0xD0), (0x39, 0xD0), (8, 0x00),
                       (4, 0xC0), (0, 0x12), (23, 0x18), (24, 0x02), (38, 0x00), (39, 0x90), (42, 0x90), (43, 0x80),
                       (45, 0x00), (27, 0), (26, 0), (46, 0x1E), (47, 0x1E), (48, 0), (49, 0), (4, 0x3C), (3, 0xFF),
                       (9, 0xBB), (10, 0x00), (11, 0x02), (12, 0x0C), (13, 0x02), (16, 0), (17, 0), (3, 0x09)] {
            wr(c, r, v);
        }
        // set_fs: es8388_config_fmt (L141-156) then es8388_set_bits_per_sample (L182-199), 16 bits = 3
        update(c, 12, 0x03, 0); update(c, 23, 0x06, 0);
        update(c, 12, 0x1C, 3 << 2); update(c, 23, 0x38, 3 << 3);
        // es8388_start: DACCONTROL21 kept at 0x80, so the state machine is not restarted; then power
        let prev = rd(c, 43);
        wr(c, 43, 0x80);
        if rd(c, 43) != prev { wr(c, 2, 0xF0); wr(c, 2, 0x00); }
        wr(c, 3, 0x00); wr(c, 4, 0x3C);
        // es8388_set_voice_mute(false) through es8388_mute (L74-82, L331-341)
        update(c, 25, 0x04, 0);
    }

    #[test]
    fn esp_codec_dev_plays_through_lout1_and_records_both_channels() {
        let mut c = Es8388::new(Output::Out1);
        assert!(!c.playback().on, "the DACs and outputs are down at reset");
        esp_codec_dev_bring_up(&mut c);
        let p = c.playback();
        assert!(p.live());
        assert_eq!(p.port, Port { framing: Framing::I2s, bits: 16, master: false });
        assert_eq!(p.route, [Src::Left, Src::Right]);
        assert_eq!(p.gain_db, [0.0, 0.0], "DAC 0 dB, LOUT1/ROUT1 0x1E = 0 dB");
        // es8388_set_vol(-10 dB) (L343-358): attenuation 20 half-dB steps on both DACs
        wr(&mut c, 27, 20); wr(&mut c, 26, 20);
        assert_eq!(c.playback().gain_db, [-10.0, -10.0]);
        let m = c.capture();
        assert!(m.live());
        assert_eq!(m.route, [Src::Left, Src::Right]);
        assert_eq!(m.gain_db, [24.0, 24.0], "MicAmp 0xBB: code 11, beyond the table, taken as +24 dB");
    }

    #[test]
    fn out2_is_silent_when_only_out1_is_driven_and_stop_powers_down() {
        let mut c = Es8388::new(Output::Out2);
        esp_codec_dev_bring_up(&mut c);
        let p = c.playback();
        assert!(p.on);
        assert_eq!(p.gain_db, [-45.0, -45.0], "LOUT2/ROUT2 left at volume 0");
        // es8388_stop (L118-139) in WORK_MODE_BOTH
        wr(&mut c, 4, 0x00); wr(&mut c, 3, 0xFF); wr(&mut c, 43, 0x9C);
        assert!(!c.playback().on && !c.capture().on);
    }

    #[test]
    fn esphome_setup_with_line1_output() {
        // ESPHome es8388.cpp (e7756d91) ES8388::setup (L89-105): mute, ES8388_INIT (L26-75),
        // mic gain, power, unmute, ES8388_UNMUTE (L77-85), then set_dac_output(LINE1) (L189-227)
        let mut c = Es8388::new(Output::Out1);
        update(&mut c, 25, 0x04, 0x04);
        for (r, v) in [(8, 0x00), (1, 0x50), (2, 0x00), (0, 0x12), (23, 0x18), (24, 0x02), (38, 0x00), (39, 0x90),
                       (42, 0x90), (43, 0x80), (45, 0x00), (3, 0xFF), (11, 0x02), (12, 0x0D), (13, 0x02), (16, 0x00),
                       (17, 0x00), (18, 0xE2), (19, 0xA0), (20, 0x12), (21, 0x06), (22, 0xC3), (43, 0x80), (2, 0xF0)] {
            wr(&mut c, r, v);
        }
        wr(&mut c, 9, 0x44);
        wr(&mut c, 2, 0x00);
        update(&mut c, 25, 0x04, 0);
        for (r, v) in [(15, 0x60), (25, 0x20), (3, 0x09)] { wr(&mut c, r, v); }
        assert!(!c.playback().route.iter().any(|s| *s != Src::Zero), "no output selected yet: DACPOWER is still 0xC0");
        for (r, v) in [(46, 0x1E), (47, 0x1E), (48, 0), (49, 0), (4, 0x30)] { wr(&mut c, r, v); }
        let p = c.playback();
        assert!(p.live());
        assert_eq!(p.route, [Src::Left, Src::Right]);
        let m = c.capture();
        assert!(m.live());
        assert_eq!(m.port.framing, Framing::LeftJustified, "ADCCONTROL4 0x0D");
        assert_eq!(m.gain_db, [12.0, 12.0]);
    }

    #[test]
    fn scp_reset_restores_defaults() {
        let mut c = Es8388::new(Output::Out1);
        assert_eq!(rd(&mut c, 8), 0x80, "master mode at reset");
        wr(&mut c, 26, 0);
        wr(&mut c, 0, 0x80);
        assert_eq!([rd(&mut c, 26), rd(&mut c, 0), rd(&mut c, 51)], [0xC0, 0x06, 0xAA]);
        assert_eq!(address(true), 0x11);
    }
}
