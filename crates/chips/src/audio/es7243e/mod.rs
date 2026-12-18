//! ES7243E stereo audio ADC (Everest Semiconductor): two microphone PGAs and ADCs into an
//! I2S/TDM serial port, I2C control at 0x10 by default (other straps are board wiring: the
//! SenseCAP Watcher puts it at 0x14).
//!
//! No datasheet was available; the register map comes from the reference drivers. Facts:
//! chip ID 0x7A 0x43 and version 0x00 read-only at 0xFD-0xFF
//! ([ESPHome es7243e_const.h](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/es7243e/es7243e_const.h#L48),
//! L48-50), which also names the registers: 0x00 reset, 0x01 clocks on/off, 0x0B serial port
//! mute/format/word length, 0x0E volume, 0x16 power-down/reset, 0x17 VMIDSEL, 0x20/0x21
//! microphone select and PGA gain, 0xFA register reset, 0xFC flags. PGA gain codes are 3 dB
//! apart up to 33 dB, then 34.5, 36 and 37.5 dB at 12-14
//! ([esp_codec_dev es7243e.c](https://github.com/espressif/esp-adf/blob/dc76461e6e24b021d3d33f51281ed0b5206f7a9b/components/esp_codec_dev/device/es7243e/es7243e.c#L21),
//! L21-35); 0x0B = 0xC0 mutes (L180).
//!
//! Guesses (listed in the README), taken from the ES8311 of the same family where the drivers
//! use the registers the same way: every register resets to 0 except the ID; 0x00 bit 7 turns
//! the state machine on and bit 6 selects master mode (esp_codec_dev writes 0x80 for slave); the capture path runs when 0x01 has the ADC digital and analog
//! clocks on (bits 3 and 1) with MCLK or BCLK (bits 5, 4), 0x16 has no power-down bit set and
//! VMIDSEL (0x17 bits 1:0) is not 0; 0x0B has the mutes in bits 7:6, LRP in 5, the word length
//! in 4:2 and the format in 1:0 as on the ES8311; 0x0E is 0.5 dB per step, 0 dB at 0xBF;
//! 0xFA bit 0 restores the defaults. Register access auto-increments.
use super::{steps_db, AudioChip, Framing, Path, Port, Regs, Src};
use esp_periph::i2c::I2cDevice;

pub const CHIP_ID: [u8; 2] = [0x7A, 0x43];

const DEFAULTS: &[(u8, u8)] = &[(0xFD, 0x7A), (0xFE, 0x43), (0xFF, 0x00)];

/// PGA gain of a 0x20/0x21 code.
fn pga_db(code: u8) -> f32 {
    match code & 0x0F { c @ 0..=11 => c as f32 * 3.0, 12 => 34.5, 13 => 36.0, _ => 37.5 }
}

#[derive(emu_snap::Snap)]
pub struct Es7243e { regs: Regs }

impl Default for Es7243e { fn default() -> Self { Self::new() } }

impl Es7243e {
    pub fn new() -> Self { Es7243e { regs: Regs::new(DEFAULTS) } }
    pub fn reg(&self, a: u8) -> u8 { self.regs.get(a) }

    fn set(&mut self, a: u8, v: u8) {
        match a {
            0xFC..=0xFF => {}
            0xFA => { if v & 1 != 0 { self.regs.reset(); } self.regs.r[0xFA] = v; }
            _ => self.regs.r[a as usize] = v,
        }
    }
}

impl AudioChip for Es7243e {
    fn capture(&self) -> Path {
        let r = &self.regs;
        let clocks = r.get(0x01) & 0x0A == 0x0A && r.get(0x01) & 0x30 != 0;
        let on = r.bit(0x00, 7) && clocks && r.get(0x16) == 0 && r.get(0x17) & 3 != 0;
        let v = r.get(0x0B);
        let lrp = v & 0x20 != 0;
        let framing = match v & 3 { 1 => Framing::LeftJustified, 3 => if lrp { Framing::DspB } else { Framing::DspA }, _ => Framing::I2s };
        let bits = match (v >> 2) & 7 { 1 => 20, 2 => 18, 3 => 16, 4 => 32, _ => 24 };
        let mut route = [Src::Left, Src::Right];
        if lrp && matches!(framing, Framing::I2s | Framing::LeftJustified) { route.swap(0, 1); }
        let vol = steps_db(r.get(0x0E), 0xBF, 0.5);
        let db = |s: Src| vol + pga_db(r.get(if s == Src::Right { 0x21 } else { 0x20 }));
        Path { on, muted: v & 0xC0 != 0, gain_db: [db(route[0]), db(route[1])], route, port: Port { framing, bits, master: r.bit(0x00, 6) } }
    }
    fn set_reset(&mut self, asserted: bool) { if asserted { self.regs.reset(); } }
}

impl I2cDevice for Es7243e {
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
    use crate::audio::test_bus::{rd, wr};

    fn seq(c: &mut Es7243e, s: &[(u8, u8)]) { for &(r, v) in s { wr(c, r, v); } }

    #[test]
    fn esp_codec_dev_open_enable_and_disable() {
        let mut c = Es7243e::new();
        assert_eq!([rd(&mut c, 0xFD), rd(&mut c, 0xFE), rd(&mut c, 0xFF)], [0x7A, 0x43, 0x00]);
        // es7243e_open (esp-adf dc76461e es7243e.c L74-131)
        seq(&mut c, &[(0x01, 0x3A), (0x00, 0x80), (0xF9, 0x00), (0x04, 0x02), (0x04, 0x01), (0xF9, 0x01), (0x00, 0x1E),
                      (0x01, 0x00), (0x02, 0x00), (0x03, 0x20), (0x04, 0x01), (0x0D, 0x00), (0x05, 0x00), (0x06, 0x03),
                      (0x07, 0x00), (0x08, 0xFF), (0x09, 0xCA), (0x0A, 0x85), (0x0B, 0x00), (0x0E, 0xBF), (0x0F, 0x80),
                      (0x14, 0x0C), (0x15, 0x0C), (0x17, 0x02), (0x18, 0x26), (0x19, 0x77), (0x1A, 0xF4), (0x1B, 0x66),
                      (0x1C, 0x44), (0x1E, 0x00), (0x1F, 0x0C), (0x20, 0x1A), (0x21, 0x1A), (0x00, 0x80), (0x01, 0x3A),
                      (0x16, 0x3F), (0x16, 0x00)]);
        let m = c.capture();
        assert!(m.live());
        assert_eq!(m.gain_db, [30.0, 30.0], "PGA 0x1A: +30 dB, the driver's comment at L117");
        // es7243e_set_gain(37.5) (L153-167) and es7243e_set_mute(true) (L169-186)
        wr(&mut c, 0x20, 0x10 | 14); wr(&mut c, 0x21, 0x10 | 14);
        assert_eq!(c.capture().gain_db, [37.5, 37.5]);
        wr(&mut c, 0x0B, 0xC0);
        assert!(c.capture().muted);
        wr(&mut c, 0x0B, 0x00);
        // es7243e_adc_enable(false) (L57-70)
        seq(&mut c, &[(0x04, 0x02), (0x04, 0x01), (0xF7, 0x30), (0xF9, 0x01), (0x16, 0xFF), (0x17, 0x00), (0x01, 0x38),
                      (0x20, 0x00), (0x21, 0x00), (0x00, 0x00), (0x00, 0x1E), (0x01, 0x30), (0x01, 0x00)]);
        assert!(!c.capture().on);
        // es7243e_adc_enable(true) (L46-56)
        seq(&mut c, &[(0xF9, 0x00), (0x04, 0x01), (0x17, 0x01), (0x20, 0x10), (0x21, 0x10), (0x00, 0x80), (0x01, 0x3A),
                      (0x16, 0x3F), (0x16, 0x00)]);
        assert!(c.capture().live());
        assert_eq!(c.capture().gain_db, [0.0, 0.0]);
    }

    #[test]
    fn esphome_setup_starts_capture() {
        // ESPHome es7243e.cpp (e7756d91) ES7243E::setup (L80-86): ES7243E_INIT (L29-70), the
        // mic gain (L96-103, 24 dB: code 8), ES7243E_START (L73-78)
        let mut c = Es7243e::new();
        seq(&mut c, &[(0x01, 0x3A), (0x00, 0x80), (0xF9, 0x00), (0x04, 0x02), (0x04, 0x01), (0xF9, 0x01), (0x00, 0x1E),
                      (0x01, 0x00), (0x02, 0x00), (0x03, 0x20), (0x04, 0x01), (0x0D, 0x00), (0x05, 0x00), (0x06, 0x03),
                      (0x07, 0x00), (0x08, 0xFF), (0x09, 0xCA), (0x0A, 0x85), (0x0B, 0x00), (0x0E, 0xBF), (0x0F, 0x80),
                      (0x14, 0x0C), (0x15, 0x0C), (0x17, 0x02), (0x18, 0x26), (0x19, 0x77), (0x1A, 0xF4), (0x1B, 0x66),
                      (0x1C, 0x44), (0x1E, 0x00), (0x1F, 0x0C), (0x20, 0x1A), (0x21, 0x1A), (0x00, 0x80), (0x01, 0x3A),
                      (0x16, 0x3F), (0x16, 0x00), (0xF9, 0x00), (0x04, 0x01), (0x17, 0x01)]);
        seq(&mut c, &[(0x20, 0x18), (0x21, 0x18), (0x00, 0x80), (0x01, 0x3A), (0x16, 0x3F), (0x16, 0x00)]);
        let m = c.capture();
        assert!(m.live());
        assert_eq!(m.route, [Src::Left, Src::Right]);
        assert_eq!(m.gain_db, [24.0, 24.0]);
        assert_eq!(m.port, Port { framing: Framing::I2s, bits: 24, master: false });
    }
}
