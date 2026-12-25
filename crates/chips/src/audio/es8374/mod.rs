//! ES8374 audio codec (Everest Semiconductor) with an on-chip class-D speaker driver: an ADC
//! behind a microphone PGA, a DAC into a mono line out and the speaker, an I2S port, I2C
//! control at 0x10.
//!
//! No datasheet was available; what the registers do comes from the reference driver and its
//! comments ([esp_codec_dev es8374.c](https://github.com/espressif/esp-adf/blob/dc76461e6e24b021d3d33f51281ed0b5206f7a9b/components/esp_codec_dev/device/es8374/es8374.c),
//! esp-adf dc76461e): reg 0x00 = 0x80 "IC START", 0x3F/0x03 reset start and stop, 0x7F
//! "IC Reset and STOP" (L411-445, L643); 0x0F bit 7 master mode (L415-419); 0x10 (ADC) and
//! 0x11 (DAC) serial ports, format in bits 1:0 and word length in 4:2 with the common
//! esp_codec_dev codes (L74-96, L344-364), 0x10 and 0x21 bits 7:6 the ADC and input power
//! down (L504-509, L533-538); 0x15 bit 5 DAC power down (L499-501); 0x1C bit 7 the DAC into
//! the speaker mixer, 0x1D bit 4 speaker mute, 0x1E bit 7 class D on (L366-378, L482-483);
//! 0x22 the microphone PGA, 3 dB per step (L98-109); 0x25 (ADC) and 0x38 (DAC) volume as
//! attenuation, 0 dB at 0 down to -96 dB at 0xC0 (L21-31, L392-403); 0x36 bit 5 DAC mute
//! (L45-55).
//!
//! Guesses (listed in the README): every register resets to 0 and there is no chip ID; the
//! DAC drives the speaker from the left slot and the ADC fills both slots; the path is on as
//! long as reg 0x00 bit 7 is set (the driver's disable writes 0x7F and its enable does not
//! write 0x80 again, so a second enable stays silent here); the mono line out (0x1A), the
//! PLL, the ALC and the D2SE PGA (0x21 bit 2) are stored but not modelled; register access
//! auto-increments.
use super::{AudioChip, Framing, Mic, Path, Port, Regs, Src};
use esp_periph::i2c::I2cDevice;

pub const ADDRESS: u8 = 0x10;

#[derive(emu_snap::Snap)]
pub struct Es8374 { regs: Regs }

impl Default for Es8374 { fn default() -> Self { Self::new() } }

impl Es8374 {
    pub fn new() -> Self { Es8374 { regs: Regs::new(&[]) } }
    pub fn reg(&self, a: u8) -> u8 { self.regs.get(a) }

    fn port(&self, a: u8) -> Port {
        let v = self.regs.get(a);
        let framing = match v & 3 { 0 => Framing::I2s, 1 => Framing::LeftJustified, 2 => Framing::RightJustified, _ => Framing::DspA };
        let bits = match (v >> 2) & 7 { 1 => 20, 2 => 18, 3 => 16, 4 => 32, _ => 24 };
        Port { framing, bits, master: self.regs.bit(0x0F, 7) }
    }
    fn running(&self) -> bool { self.regs.bit(0x00, 7) && self.regs.get(0x01) != 0 }
}

impl AudioChip for Es8374 {
    fn playback(&self) -> Path {
        let r = &self.regs;
        let on = self.running() && !r.bit(0x15, 5) && r.bit(0x1E, 7) && r.bit(0x1C, 7);
        let db = -(r.get(0x38) as f32) * 0.5;
        Path { on, muted: r.bit(0x36, 5) || r.bit(0x1D, 4), gain_db: [db, db], route: [Src::Left, Src::Zero], port: self.port(0x11) }
    }
    fn capture(&self) -> Path {
        let r = &self.regs;
        let on = self.running() && r.get(0x10) & 0xC0 == 0 && r.get(0x21) & 0xC0 == 0;
        let db = (r.get(0x22) & 0x0F) as f32 * 3.0 - r.get(0x25) as f32 * 0.5;
        Path { on, muted: false, gain_db: [db, db], route: [Src::Left, Src::Left], port: self.port(0x10) }
    }
    /// **Guess**: the datasheet's field for the full-scale input is empty (p. 7).
    fn microphone(&self) -> Mic { Mic::on_adc(0.0) }
    fn set_reset(&mut self, asserted: bool) { if asserted { self.regs.reset(); } }
}

impl I2cDevice for Es8374 {
    fn start(&mut self, read: bool) -> bool { self.regs.p.start(read); true }
    fn write(&mut self, b: u8) -> bool {
        if let Some(a) = self.regs.p.write(b) { self.regs.r[a as usize] = b; self.regs.p.ptr = a.wrapping_add(1); }
        true
    }
    fn read(&mut self) -> u8 { let a = self.regs.p.ptr; self.regs.p.ptr = a.wrapping_add(1); self.regs.get(a) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::test_bus::{rd, update, wr};

    fn seq(c: &mut Es8374, s: &[(u8, u8)]) { for &(r, v) in s { wr(c, r, v); } }

    /// es8374_stop (L472-512) in WORK_MODE_BOTH.
    fn stop(c: &mut Es8374) {
        update(c, 0x36, 0x20, 0x20);
        let v = rd(c, 0x1A) | 0x08; wr(c, 0x1A, v); wr(c, 0x1A, v & 0xDF);
        seq(c, &[(0x1D, 0x12), (0x1E, 0x20)]);
        update(c, 0x15, 0, 0x20);
        update(c, 0x10, 0, 0xC0);
        update(c, 0x21, 0, 0xC0);
    }

    #[test]
    fn esp_codec_dev_open_and_enable() {
        let mut c = Es8374::new();
        // es8374_open (L608-632): stop, es8374_init_reg (L405-470), mic gain 15 dB, D2SE, format
        stop(&mut c);
        seq(&mut c, &[(0x00, 0x3F), (0x00, 0x03), (0x01, 0x7F)]);
        update(&mut c, 0x0F, 0x80, 0);
        seq(&mut c, &[(0x6F, 0xA0), (0x72, 0x41), (0x09, 0x01), (0x0C, 0x22), (0x0D, 0x2E), (0x0E, 0xC6), (0x0A, 0x3A),
                      (0x0B, 0x07), (0x09, 0x41), (0x24, 0x08), (0x36, 0x00), (0x12, 0x30), (0x13, 0x20), (0x21, 0x50),
                      (0x22, 0xFF), (0x21, 0x14), (0x22, 0x55), (0x08, 0x21), (0x00, 0x80), (0x14, 0x8A), (0x15, 0x40),
                      (0x1A, 0xA0), (0x1B, 0x19), (0x1C, 0x90), (0x1D, 0x01), (0x1F, 0x00), (0x1E, 0x20), (0x28, 0x00),
                      (0x25, 0x00), (0x38, 0x00), (0x37, 0x30), (0x6D, 0x60), (0x71, 0x05), (0x73, 0x70)]);
        wr(&mut c, 0x1D, 0x02);                                           // es8374_config_dac_output (L366-378)
        update(&mut c, 0x1C, 0, 0x80);
        seq(&mut c, &[(0x1D, 0x02), (0x1F, 0x00), (0x1E, 0xA0)]);
        update(&mut c, 0x21, 0x30, 0x14);                                 // es8374_config_adc_input
        wr(&mut c, 0x38, 0xC0);                                           // DAC volume -96 dB
        wr(&mut c, 0x37, 0x00);
        wr(&mut c, 0x22, 5 | 5 << 4);                                     // _set_mic_gain(15)
        update(&mut c, 0x21, 0x04, 0x04);                                 // es8374_set_d2se_pga
        update(&mut c, 0x10, 0x03, 0); update(&mut c, 0x11, 0x03, 0);    // es8374_config_fmt(I2S)
        assert!(!c.capture().on, "input powered down by the stop at open");
        // es8374_enable(true): es8374_start (L514-562)
        update(&mut c, 0x21, 0xC0, 0); update(&mut c, 0x10, 0xC0, 0);
        let v = rd(&mut c, 0x1A) | 0x08; wr(&mut c, 0x1A, v); wr(&mut c, 0x1A, v & 0xDF);
        seq(&mut c, &[(0x1D, 0x12), (0x1E, 0x20)]);
        update(&mut c, 0x15, 0x20, 0);
        let v = rd(&mut c, 0x1A) | 0x20; wr(&mut c, 0x1A, v); wr(&mut c, 0x1A, v & 0xF7);
        seq(&mut c, &[(0x1D, 0x02), (0x1E, 0xA0)]);
        update(&mut c, 0x36, 0x20, 0);
        // es8374_set_vol(-10 dB)
        wr(&mut c, 0x38, 20);
        let p = c.playback();
        assert!(p.live());
        assert_eq!(p.gain_db[0], -10.0);
        assert_eq!(p.port.framing, Framing::I2s);
        let m = c.capture();
        assert!(m.live());
        assert_eq!(m.gain_db[0], 15.0);
        // es8374_enable(false) (L661-687)
        stop(&mut c);
        wr(&mut c, 0x00, 0x7F);
        assert!(!c.playback().on && !c.capture().on);
    }
}
