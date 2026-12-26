//! Everest Semiconductor ES7210, a four-channel microphone ADC (I2C 0x40..0x43), as an I2S
//! slave: the SoC clocks it and it puts ADC1..ADC4 on its serial data output.
//!
//! Registers are 8 bits, the pointer increments after each byte. What is modelled, with the
//! register use of esp_codec_dev's driver and of M5Unified (see README.md):
//! - RESET (0x00): 0xFF resets the register file; the digital part runs while bits 4..5 are
//!   clear (the drivers end their start sequence with 0x41 after 0xFF or 0x71).
//! - ADC12 / ADC34 power (0x4B / 0x4C) with the reference, MICBIAS and PGA power-down bits (7..4)
//!   clear, the MICn power register (0x47..0x4A) not 0xFF and the PGA of MICn (bit 4 of
//!   0x43..0x46) on: ADCn converts. Bits 3..0 of 0x4B / 0x4C (PDN_MOD and MODTOP_RST in the
//!   datasheet) are not looked at: Espressif's esp-bsp driver writes 0x0F there "to power on MIC1-4
//!   bias & ADC1-4 & PGA1-4" (`es7210_config_codec`, with POWER_DOWN 0x06 = 0x04, the DLL off),
//!   and so does the ESP32-Korvo's factory firmware of 2020, which hears on the board; esp_codec_dev
//!   writes 0x00 and 0x06 = 0x00. Neither the DLL's power-down (0x06 bit 2) nor the pads' pull
//!   resistors (bits 1..0) stop the conversion here.
//! - MICn_GAIN (0x43..0x46) bits 3..0: 0 dB .. 33 dB in 3 dB steps, then 34.5, 36, 37.5 dB.
//! - ADC12 / ADC34 mute (bits 1..0 of 0x15 / 0x14) silence their two channels.
//! - SDP_INTERFACE2 (0x12) bit 1: TDM, the four ADCs in slots 0..3 of one line in the order
//!   ADC1, ADC3, ADC2, ADC4 (xiaozhi's `box_audio_codec.cc`: "the TDM slot order (MIC1, MIC3,
//!   MIC2, MIC4)", reading its reference from slot 1 on boards that wire MIC3 to the speaker);
//!   otherwise ADC1 and ADC2 are the left and right slots of SDOUT1 (ADC3 and ADC4 go to SDOUT2).
//!   In TDM the slots are as wide as the word length of SDP_INTERFACE1 (0x11 bits 7..5: 000 24,
//!   001 20, 010 18, 011 16, 100 32 bits; esp-bsp `es7210.c` L163-L177).
//! - The analog inputs a board wires to its speaker's signal (an echo reference, e.g. the
//!   ESP32-Korvo's AEC_ADC_MIC3) hear that signal instead of the air (`set_reference_inputs`,
//!   bit n = MICn+1; [`MIC3`] on every board wired so far).
//!
//! Guesses, not from the datasheet: that the input resistance it gives is between P and N (it
//! loads the resistors of a wired reference); the reset values (in reset, powered down, ADC12 and ADC34
//! off: the part is silent until a driver starts it; the ID registers read zero), and
//! that the clock dividers (0x02..0x05, 0x07), the word length and format of 0x11, the
//! high-pass filters and the digital volume do not change the samples: the part follows the
//! clocks the SoC gives it.
use super::{db, Air, AudioIn, Line, Mic};
use crate::RegPtr;
use esp_periph::i2c::I2cDevice;

/// The full-scale input at 0 dB: 2 * AVDD / 3.3 V rms, differential
/// ([datasheet](https://files.waveshare.com/wiki/common/ES7210_DS.pdf), p. 9), in dBV.
const FULL_SCALE_DBV: f32 = 6.0;
/// The input resistance, ohms: at a PGA gain of 15 dB and up, and at 12 dB and below (same page).
const INPUT_OHMS: [f32; 2] = [6_000.0, 24_000.0];
const GAIN_DB: [f64; 16] = [0.0, 3.0, 6.0, 9.0, 12.0, 15.0, 18.0, 21.0, 24.0, 27.0, 30.0, 33.0, 34.5, 36.0, 37.5, 37.5];

/// The reference-input mask of MIC3, where the boards with an echo reference wire it.
pub const MIC3: u8 = 1 << 2;

#[derive(emu_snap::Snap)]
pub struct Es7210 {
    pub regs: [u8; 0x50],
    powered: bool,
    p: RegPtr,
    /// samples converted, for the run report
    pub frames: u64,
    /// ADCs (bit n = ADC n + 1) whose input the board wires to its speaker's signal
    reference_inputs: u8,
    /// how that signal gets there
    line: Line,
}
impl Default for Es7210 { fn default() -> Self { Self::new() } }
impl Es7210 {
    pub fn new() -> Self { let mut c = Es7210 { regs: [0; 0x50], powered: true, p: RegPtr::default(), frames: 0, reference_inputs: 0, line: Line { dbv: 0.0, series: 0.0, shunt: f32::INFINITY } }; c.reset(); c }

    fn reset(&mut self) {
        self.regs = [0; 0x50];
        self.regs[0x00] = 0x32;                         // in reset until a driver starts it
        self.regs[0x06] = 0x07;
        self.regs[0x4b] = 0xff;
        self.regs[0x4c] = 0xff;
    }
    fn running(&self) -> bool { self.powered && self.regs[0x00] & 0x30 == 0 }
    /// The gain of ADC `n` (0..3), or `None` while it does not convert.
    pub fn adc_gain(&self, n: usize) -> Option<f64> {
        let pair_on = self.regs[if n < 2 { 0x4b } else { 0x4c }] & 0xf0 == 0;
        let muted = self.regs[if n < 2 { 0x15 } else { 0x14 }] & 3 == 3;
        let gain = self.regs[0x43 + n];
        (self.running() && pair_on && self.regs[0x47 + n] != 0xff && gain & 0x10 != 0)
            .then(|| if muted { 0.0 } else { db(GAIN_DB[(gain & 0x0f) as usize]) })
    }
    fn tdm(&self) -> bool { self.regs[0x12] & 0x02 != 0 }
    /// The word length of the serial port, bits.
    fn word_bits(&self) -> u8 { match self.regs[0x11] >> 5 { 0 => 24, 1 => 20, 2 => 18, 3 => 16, _ => 32 } }
    fn convert(&mut self, air: &mut Air, rate: u32, slots: u8, frames: usize, reference: &[i16]) -> Option<Vec<i16>> {
        if !self.running() { return None; }
        let sound = air.take(rate, frames);
        let ear = Mic::on_adc(FULL_SCALE_DBV).ear();
        let wire = |n: usize| self.line.factor(FULL_SCALE_DBV, INPUT_OHMS[(self.regs[0x43 + n] & 0x0f < 5) as usize]);
        let wires = [wire(0), wire(1), wire(2), wire(3)];
        let gains: Vec<Option<f64>> = (0..4).map(|n| self.adc_gain(n)).collect();
        // the ADC each slot carries
        const TDM_ORDER: [usize; 4] = [0, 2, 1, 3];
        let adc = |slot: usize| if self.tdm() { TDM_ORDER.get(slot).copied() } else { (slot < 2).then_some(slot) };
        let slots = slots.max(1) as usize;
        let mut out = Vec::with_capacity(frames * slots);
        for (i, s) in sound.into_iter().enumerate() {
            for slot in 0..slots {
                out.push(adc(slot).and_then(|n| {
                    let input = if self.reference_inputs & (1 << n) != 0 { reference.get(i).copied().unwrap_or(0) as f32 * wires[n] } else { air.hear(s, &ear) };
                    gains[n].map(|g| (input as f64 * g).round().clamp(i16::MIN as f64, i16::MAX as f64) as i16)
                }).unwrap_or(0));
            }
        }
        self.frames += frames as u64;
        Some(out)
    }
}

impl AudioIn for Es7210 {
    fn capture(&mut self, air: &mut Air, rate: u32, slots: u8, frames: usize) -> Option<Vec<i16>> { self.convert(air, rate, slots, frames, &[]) }
    fn capture_with_reference(&mut self, air: &mut Air, rate: u32, slots: u8, frames: usize, reference: &[i16]) -> Option<Vec<i16>> {
        self.convert(air, rate, slots, frames, reference)
    }
    fn tdm_slot_bits(&self) -> Option<u8> { (self.running() && self.tdm()).then(|| self.word_bits()) }
    fn set_reference_inputs(&mut self, mask: u8, line: Line) { (self.reference_inputs, self.line) = (mask & 0x0f, line); }
    fn reference_inputs(&self) -> u8 { self.reference_inputs }
    fn set_powered(&mut self, on: bool) {
        if on && !self.powered { self.reset(); }
        self.powered = on;
    }
}

impl I2cDevice for Es7210 {
    fn start(&mut self, read: bool) -> bool { self.p.start(read); true }
    fn write(&mut self, b: u8) -> bool {
        if let Some(r) = self.p.write(b) {
            match r {
                0x00 if b == 0xff => { self.reset(); self.regs[0x00] = 0xff; }
                r if (r as usize) < self.regs.len() => self.regs[r as usize] = b,
                _ => {}
            }
            self.p.ptr = self.p.ptr.wrapping_add(1);
        }
        true
    }
    fn read(&mut self) -> u8 {
        let v = self.regs.get(self.p.ptr as usize).copied().unwrap_or(0);
        self.p.ptr = self.p.ptr.wrapping_add(1);
        v
    }
    fn stop(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    fn write(c: &mut Es7210, reg: u8, v: u8) { c.start(false); c.write(reg); c.write(v); c.stop(); }
    fn read(c: &mut Es7210, reg: u8) -> u8 { c.start(false); c.write(reg); c.start(true); let v = c.read(); c.stop(); v }
    /// M5Unified's CoreS3 sequence: MIC1 and MIC2 at 33 dB, MIC3 and MIC4 off, standard I2S.
    fn m5unified(c: &mut Es7210) {
        write(c, 0x00, 0xff);
        for (r, v) in [(0x00, 0x41), (0x01, 0x1f), (0x06, 0x00), (0x07, 0x20), (0x08, 0x10), (0x09, 0x30), (0x0a, 0x30), (0x20, 0x0a), (0x21, 0x2a),
                       (0x22, 0x0a), (0x23, 0x2a), (0x02, 0xc1), (0x04, 0x01), (0x05, 0x00), (0x11, 0x60), (0x40, 0x42), (0x41, 0x70), (0x42, 0x70),
                       (0x43, 0x1b), (0x44, 0x1b), (0x45, 0x00), (0x46, 0x00), (0x47, 0x00), (0x48, 0x00), (0x49, 0x00), (0x4a, 0x00), (0x4b, 0x00),
                       (0x4c, 0xff), (0x01, 0x14)] { write(c, r, v); }
    }

    #[test]
    fn stays_quiet_until_started() {
        let mut c = Es7210::new();
        write(&mut c, 0x43, 0x1b);
        assert_eq!(read(&mut c, 0x43), 0x1b);
        let mut air = Air::default();
        assert_eq!(c.capture(&mut air, 16_000, 2, 4), None);
        write(&mut c, 0x00, 0xff);
        assert_eq!(c.capture(&mut air, 16_000, 2, 4), None, "held in reset");
    }

    /// `heard` is within the noise of `level`: 20 steps, five of its standard deviations at 33 dB.
    fn near(heard: &[i16], level: &[i16]) { assert!(heard.len() == level.len() && heard.iter().zip(level).all(|(h, l)| (h - l).abs() < 20), "{heard:?}, not about {level:?}"); }

    #[test]
    fn two_microphones_at_the_programmed_gain() {
        let mut c = Es7210::new();
        m5unified(&mut c);
        let mut air = Air::default();
        air.feed(16_000, &[10_000, -10_000]);
        let s = c.capture(&mut air, 16_000, 2, 2).unwrap();
        // -38 dBV into 6 dBV, and 33 dB: 11 dB down, each input with a noise of its own
        near(&s, &[2818, 2818, -2818, -2818]);
        assert_ne!(s[0], s[1]);
        write(&mut c, 0x15, 0x03);
        air.feed(16_000, &[1000]);
        assert_eq!(c.capture(&mut air, 16_000, 2, 1).unwrap(), [0, 0], "ADC12 muted");
        write(&mut c, 0x15, 0x00);
        write(&mut c, 0x12, 0x02);
        air.feed(16_000, &[10_000]);
        let s = c.capture(&mut air, 16_000, 4, 1).unwrap();
        near(&s, &[2818, 0, 2818, 0]);
        assert_eq!([s[1], s[3]], [0, 0], "TDM (MIC1, MIC3, MIC2, MIC4): MIC3 and MIC4 are off");
        c.set_powered(false);
        assert_eq!(c.capture(&mut air, 16_000, 2, 1), None);
        c.set_powered(true);
        assert_eq!(c.capture(&mut air, 16_000, 2, 1), None, "a power cycle resets it");
    }

    #[test]
    fn esp_bsp_and_the_korvo_firmware_power_it_with_0f() {
        // esp-bsp es7210_config_codec (and the ESP32-Korvo's firmware of 2020, here with MIC1..4 at 37.5 dB),
        // POWER_DOWN 0x04 (the DLL off), MIC12/34 power 0x0F, then 0x71 / 0x41
        let mut c = Es7210::new();
        write(&mut c, 0x00, 0xff);
        for (r, v) in [(0x00, 0x30), (0x01, 0x21), (0x12, 0x02), (0x11, 0x60), (0x40, 0xc3), (0x43, 0x1e), (0x44, 0x1e), (0x45, 0x1e), (0x46, 0x1e),
                       (0x47, 0x08), (0x48, 0x08), (0x49, 0x08), (0x4a, 0x08), (0x06, 0x04), (0x4b, 0x0f), (0x4c, 0x0f), (0x00, 0x71), (0x00, 0x41)] { write(&mut c, r, v); }
        let mut air = Air::default();
        air.feed(16_000, &[10_000]);
        near(&c.capture(&mut air, 16_000, 4, 1).unwrap(), &[4732; 4]);       // TDM, all four at 37.5 dB
        write(&mut c, 0x4b, 0xff);
        air.feed(16_000, &[10_000]);
        let s = c.capture(&mut air, 16_000, 4, 1).unwrap();
        near(&s, &[0, 4732, 0, 4732]);
        assert_eq!([s[0], s[2]], [0, 0], "MIC1/2 powered down (slots 0 and 2)");
    }

    #[test]
    fn tdm_slot_order_and_a_wired_reference() {
        let mut c = Es7210::new();
        // MIC3 hears an ES8311 through the usual divider: -0.9 - 28.5 - 6 = -35.4 dB, then the gain
        c.set_reference_inputs(MIC3, Line { dbv: -0.9, series: Line::DIVIDER.0, shunt: Line::DIVIDER.1 });
        write(&mut c, 0x00, 0xff);
        for (r, v) in [(0x12, 0x02), (0x11, 0x60), (0x43, 0x1a), (0x44, 0x1a), (0x45, 0x1a), (0x46, 0x1a),
                       (0x47, 0x08), (0x48, 0x08), (0x49, 0x08), (0x4a, 0x08), (0x4b, 0x0f), (0x4c, 0x0f), (0x00, 0x41)] { write(&mut c, r, v); }
        assert_eq!(c.tdm_slot_bits(), Some(16));
        let mut air = Air::default();
        air.feed(16_000, &[10_000]);
        // 30 dB everywhere: the voice in MIC1, MIC2, MIC4, 14 dB down; the speaker in MIC3, slot 1
        let s = c.capture_with_reference(&mut air, 16_000, 4, 1, &[-10_000]).unwrap();
        near(&s, &[1995, -5350, 1995, 1995]);
        assert_eq!(s[1], -5350, "a wire has no noise");
        assert_eq!(c.capture_with_reference(&mut air, 16_000, 4, 1, &[0]).unwrap()[1], 0);
        // at 0 dB the input takes less current: -0.9 - 25.4 - 6 dB
        write(&mut c, 0x45, 0x10);
        assert_eq!(c.capture_with_reference(&mut air, 16_000, 4, 1, &[-10_000]).unwrap()[1], -242);
        // a direct wire, as on the ESP32-S3-BOX: 6.9 dB down, and 30 dB of gain overload the ADC
        c.set_reference_inputs(MIC3, Line { dbv: -0.9, series: 0.0, shunt: f32::INFINITY });
        assert_eq!(c.capture_with_reference(&mut air, 16_000, 4, 1, &[-10_000]).unwrap()[1], -4519);
        write(&mut c, 0x45, 0x1a);
        assert_eq!(c.capture_with_reference(&mut air, 16_000, 4, 1, &[-10_000]).unwrap()[1], i16::MIN);
        write(&mut c, 0x12, 0x00);
        assert_eq!(c.tdm_slot_bits(), None, "standard I2S");
    }
}
