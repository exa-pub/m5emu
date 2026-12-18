//! ES8156 stereo audio DAC (Everest Semiconductor): an I2S input, two DACs into a line or
//! headphone output, I2C control at 0b000100x (0x08, 0x09; x = CE, product brief §5).
//!
//! Only the product brief was available, without the register map; the map comes from the
//! reference drivers. Facts: the register names of esp_codec_dev es8156_reg.h (0x00 reset,
//! 0x08 clock on/off, 0x11 serial port, 0x13 mute, 0x14 volume, 0x18 misc 3, 0x20-0x25 analog,
//! 0xFD-0xFF chip ID and version); 0x14 runs from -95.5 dB at 0x00 to +32 dB at 0xFF
//! ([es8156.c](https://github.com/espressif/esp-adf/blob/dc76461e6e24b021d3d33f51281ed0b5206f7a9b/components/esp_codec_dev/device/es8156/es8156.c#L27),
//! L27-40), so 0.5 dB steps with 0 dB at 0xBF; 0x13 bits 1 and 2 mute (L96-100); and the bits
//! ESPHome's comments name
//! ([es8156.cpp](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/es8156/es8156.cpp#L12),
//! L12-55): reg 0x00 bit 0 CSM_ON, 0x08 = 0x3F all clocks on, 0x11 = 0 24-bit I2S, 0x18 bits
//! 5:4 the channel cross (L to L and R to R, L to both, R to both, swapped), 0x25 = 0x20 the
//! analog part up (VMIDSEL 2, every power-down bit clear).
//!
//! Guesses (listed in the README): every register resets to 0; the chip ID reads 0 (its value
//! is in no source checked); 0x25 counts as up when VMIDSEL (bits 5:4) is not 0 and bits 7 and
//! 0 (both set by the drivers' stop sequence, 0xA1) are clear; the clocks as running when 0x08
//! is not 0; 0x11 bits 1:0 select the format as on the ES8311, other fields keep 24 bits;
//! which of 0x13 bits 1 and 2 mutes which channel is not known, so either mutes both; register
//! access auto-increments.
use super::{steps_db, AudioChip, Framing, Path, Port, Regs, Src};
use esp_periph::i2c::I2cDevice;

pub fn address(ce_high: bool) -> u8 { 0x08 | ce_high as u8 }

#[derive(emu_snap::Snap)]
pub struct Es8156 { regs: Regs }

impl Default for Es8156 { fn default() -> Self { Self::new() } }

impl Es8156 {
    pub fn new() -> Self { Es8156 { regs: Regs::new(&[]) } }
    pub fn reg(&self, a: u8) -> u8 { self.regs.get(a) }
}

impl AudioChip for Es8156 {
    fn playback(&self) -> Path {
        let r = &self.regs;
        let a = r.get(0x25);
        let on = r.bit(0x00, 0) && r.get(0x08) != 0 && a & 0x30 != 0 && a & 0x81 == 0;
        let framing = match r.get(0x11) & 3 { 1 => Framing::LeftJustified, 3 => Framing::DspA, _ => Framing::I2s };
        let route = match r.get(0x18) >> 4 & 3 { 0 => [Src::Left, Src::Right], 1 => [Src::Left, Src::Left], 2 => [Src::Right, Src::Right], _ => [Src::Right, Src::Left] };
        let db = steps_db(r.get(0x14), 0xBF, 0.5);
        Path { on, muted: r.get(0x13) & 0x06 != 0, gain_db: [db, db], route, port: Port { framing, bits: 24, master: false } }
    }
    fn set_reset(&mut self, asserted: bool) { if asserted { self.regs.reset(); } }
}

impl I2cDevice for Es8156 {
    fn start(&mut self, read: bool) -> bool { self.regs.p.start(read); true }
    fn write(&mut self, b: u8) -> bool {
        if let Some(a) = self.regs.p.write(b) { if a < 0xFD { self.regs.r[a as usize] = b; } self.regs.p.ptr = a.wrapping_add(1); }
        true
    }
    fn read(&mut self) -> u8 { let a = self.regs.p.ptr; self.regs.p.ptr = a.wrapping_add(1); self.regs.get(a) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::test_bus::{update, wr};

    fn seq(c: &mut Es8156, s: &[(u8, u8)]) { for &(r, v) in s { wr(c, r, v); } }

    #[test]
    fn esp_codec_dev_open_start_stop() {
        let mut c = Es8156::new();
        // es8156_open (esp-adf dc76461e es8156.c L137-175)
        seq(&mut c, &[(0x02, 0x04), (0x20, 0x2A), (0x21, 0x3C), (0x22, 0x00), (0x24, 0x07), (0x23, 0x00), (0x0A, 0x01),
                      (0x0B, 0x01), (0x11, 0x00), (0x14, 179), (0x0D, 0x14), (0x18, 0x00), (0x08, 0x3F), (0x00, 0x02),
                      (0x00, 0x03), (0x25, 0x20)]);
        let p = c.playback();
        assert!(p.live());
        assert_eq!(p.gain_db, [-6.0, -6.0], "179 is 16 steps below 0xBF");
        assert_eq!(p.route, [Src::Left, Src::Right]);
        // es8156_set_mute(true) (L85-102)
        update(&mut c, 0x13, 0, 0x06);
        assert!(c.playback().muted);
        update(&mut c, 0x13, 0x06, 0);
        // es8156_stop (L54-68)
        seq(&mut c, &[(0x14, 0x00), (0x19, 0x02), (0x21, 0x1F), (0x22, 0x02), (0x25, 0x21), (0x25, 0xA1), (0x18, 0x01),
                      (0x09, 0x02), (0x09, 0x01), (0x08, 0x00)]);
        assert!(!c.playback().on);
        // es8156_start (L70-83)
        seq(&mut c, &[(0x08, 0x3F), (0x09, 0x00), (0x18, 0x00), (0x25, 0x20), (0x22, 0x00), (0x21, 0x3C), (0x19, 0x20), (0x14, 179)]);
        assert!(c.playback().live());
    }

    #[test]
    fn esphome_init_and_channel_cross() {
        // ESPHome es8156.cpp (e7756d91) ES8156_INIT (L12-55), set_volume(1.0) (L62-69)
        let mut c = Es8156::new();
        seq(&mut c, &[(0x02, 0x04), (0x20, 0x2A), (0x21, 0x3C), (0x22, 0x00), (0x24, 0x07), (0x23, 0x00), (0x0A, 0x01),
                      (0x0B, 0x01), (0x11, 0x00), (0x19, 0x20), (0x0D, 0x14), (0x09, 0x00), (0x18, 0x00), (0x08, 0x3F),
                      (0x00, 0x02), (0x00, 0x03), (0x25, 0x20), (0x14, 255)]);
        assert_eq!(c.playback().gain_db, [32.0, 32.0]);
        wr(&mut c, 0x18, 0x20);                                           // R to both
        assert_eq!(c.playback().route, [Src::Right, Src::Right]);
        assert_eq!(address(false), 0x08);
    }
}
