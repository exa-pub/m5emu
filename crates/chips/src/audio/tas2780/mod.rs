//! TAS2780 mono class-D smart amplifier (Texas Instruments): a TDM/I2S input, current and
//! voltage sense, a limiter and brown-out protection, the SDZ shutdown pin, paged registers,
//! I2C at 0x38-0x3F as the resistor on ADDR selects (datasheet SLOSE75B Table 8-2, 8-bit
//! 0x70-0x7E).
//!
//! From the datasheet (§8.9 "Register maps", with every reset value listed there): register 0
//! selects the page and 0x7F the book; SW_RESET (0x01) bit 0 is a self-clearing software
//! reset; MODE_CTRL (0x02) MODE bits 2:0 (active, active with mute, software shutdown at
//! reset, diagnostics); CHNL_0 (0x03) AMP_LEVEL bits 5:1 (11 to 21 dBV in 0.5 dB steps at 48
//! kHz, 0x14 at reset); DC_BLK1 (0x05) resets to 0x41, the value ESPHome checks for the chip's
//! presence; TDM_CFG0 (0x08) FRAME_START bit 0, TDM_CFG1 (0x09) RX_OFFSET bits 5:1; TDM_CFG2
//! (0x0A) RX_SCFG bits 5:4 (the slot equal to the address offset, left, right, (L+R)/2),
//! RX_WLEN bits 3:2 (16, 20, 24, 32), RX_SLEN bits 1:0; DVC (0x1A) 0 dB at 0 to -100 dB at
//! 0xC8 in 0.5 dB steps, mute above. SDZ low is a hardware shutdown.
//!
//! Guesses (listed in the README): the gain is AMP_LEVEL relative to its reset value plus DVC
//! (a full-scale sample at 21 dBV counts as 0 dB); the port counts as I2S with FRAME_START 1
//! and RX_OFFSET 1, left-justified with both 0, TDM otherwise, and the address-offset slot
//! maps to the left (0) and right (1) slot of a frame; the limiter, brown-out protection,
//! noise gate, sensing, diagnostics and interrupts are stored but not modelled (the latched
//! interrupt registers read 0); register access auto-increments within a page.
use super::{AudioChip, Framing, Paged, Path, Port, Src};
use esp_periph::i2c::I2cDevice;

/// Reset values (page, register, value), datasheet §8.9.
const DEFAULTS: &[(u8, u8, u8)] = &[
    (0x00, 0x02, 0x1A), (0x00, 0x03, 0x28), (0x00, 0x04, 0x21), (0x00, 0x05, 0x41), (0x00, 0x07, 0x20), (0x00, 0x08, 0x09),
    (0x00, 0x09, 0x02), (0x00, 0x0A, 0x0A), (0x00, 0x0B, 0x80), (0x00, 0x0C, 0x10), (0x00, 0x0D, 0x13), (0x00, 0x0E, 0x42),
    (0x00, 0x0F, 0x40), (0x00, 0x10, 0x04), (0x00, 0x11, 0x05), (0x00, 0x12, 0x06), (0x00, 0x13, 0x08), (0x00, 0x14, 0x0A),
    (0x00, 0x16, 0x12), (0x00, 0x17, 0x0C), (0x00, 0x19, 0x0D), (0x00, 0x1B, 0x62), (0x00, 0x1C, 0x32), (0x00, 0x1D, 0x40),
    (0x00, 0x1E, 0x32), (0x00, 0x1F, 0x02), (0x00, 0x20, 0x06), (0x00, 0x21, 0x2C), (0x00, 0x22, 0x4C), (0x00, 0x23, 0x20),
    (0x00, 0x24, 0x02), (0x00, 0x25, 0x06), (0x00, 0x26, 0x32), (0x00, 0x27, 0x46), (0x00, 0x28, 0x20), (0x00, 0x29, 0x02),
    (0x00, 0x2A, 0x06), (0x00, 0x2B, 0x38), (0x00, 0x2C, 0x40), (0x00, 0x2D, 0x20), (0x00, 0x2E, 0x02), (0x00, 0x2F, 0x06),
    (0x00, 0x30, 0x3E), (0x00, 0x31, 0x37), (0x00, 0x32, 0x20), (0x00, 0x33, 0xFF), (0x00, 0x34, 0xE6), (0x00, 0x35, 0xBD),
    (0x00, 0x36, 0xAD), (0x00, 0x37, 0xA8), (0x00, 0x38, 0x03), (0x00, 0x3B, 0xFC), (0x00, 0x3C, 0xBF), (0x00, 0x3D, 0xDF),
    (0x00, 0x40, 0xF6), (0x00, 0x5C, 0x19), (0x00, 0x5D, 0x80), (0x00, 0x60, 0x0D), (0x00, 0x64, 0x84), (0x00, 0x68, 0x7F),
    (0x00, 0x6A, 0x12), (0x00, 0x6B, 0x43), (0x00, 0x6E, 0x1A), (0x00, 0x70, 0x96), (0x00, 0x71, 0x02),
    (0x01, 0x17, 0xD0), (0x01, 0x19, 0x40), (0x01, 0x21, 0x08), (0x01, 0x35, 0x75), (0x01, 0x36, 0x08),
    (0x04, 0x08, 0x40), (0x04, 0x09, 0x26), (0x04, 0x0A, 0x40), (0x04, 0x0C, 0x68), (0x04, 0x10, 0x28), (0x04, 0x14, 0x56),
    (0x04, 0x15, 0x66), (0x04, 0x16, 0x66), (0x04, 0x18, 0x10), (0x04, 0x1E, 0x64), (0x04, 0x20, 0x40), (0x04, 0x21, 0xBD),
    (0x04, 0x22, 0xB8), (0x04, 0x24, 0x04), (0x04, 0x25, 0x08), (0x04, 0x26, 0x89), (0x04, 0x28, 0x39), (0x04, 0x29, 0x80),
    (0x04, 0x2C, 0x2D), (0x04, 0x2D, 0x6A), (0x04, 0x2E, 0x86), (0x04, 0x40, 0x03), (0x04, 0x41, 0x20), (0x04, 0x45, 0x20),
    (0x04, 0x48, 0x6C), (0x04, 0x49, 0xCC), (0x04, 0x4A, 0xCD), (0xFD, 0x3E, 0x45),
];

#[derive(emu_snap::Snap)]
pub struct Tas2780 { regs: Paged, offset: u8, sdz_low: bool }

impl Tas2780 {
    /// `offset`: the address the ADDR resistor selects, 0 (short to GND) to 7 (short to AVDD).
    pub fn new(offset: u8) -> Self { Tas2780 { regs: Paged::new(DEFAULTS, true), offset: offset & 7, sdz_low: false } }
    pub fn address(&self) -> u8 { 0x38 + self.offset }
    pub fn reg(&self, page: u8, r: u8) -> u8 { self.read_reg(page, r) }

    fn read_reg(&self, page: u8, r: u8) -> u8 {
        if self.regs.book == 0 && page == 0 && r == 0x01 { return 0; }    // self-clearing
        self.regs.get(page, r)
    }
    fn set(&mut self, r: u8, v: u8) {
        if self.regs.book == 0 && self.regs.page == 0 {
            match r {
                0x01 => { if v & 1 != 0 { self.regs.reset(); } return; }
                0x42..=0x51 => return,                                     // live and latched interrupts: read only
                _ => {}
            }
        }
        self.regs.set(r, v);
    }
}

impl AudioChip for Tas2780 {
    fn playback(&self) -> Path {
        let r = &self.regs;
        let mode = r.get(0, 0x02) & 7;
        let on = !self.sdz_low && matches!(mode, 0 | 1 | 3);
        let c2 = r.get(0, 0x0A);
        let src = match c2 >> 4 & 3 {
            0 => match self.offset { 0 => Src::Left, 1 => Src::Right, _ => Src::Zero },
            1 => Src::Left,
            2 => Src::Right,
            _ => Src::Mix,
        };
        let (start, offset) = (r.get(0, 0x08) & 1, r.get(0, 0x09) >> 1 & 0x1F);
        let framing = match (start, offset) { (1, 1) => Framing::I2s, (0, 0) => Framing::LeftJustified, _ => Framing::Tdm };
        let port = Port { framing, bits: [16, 20, 24, 32][(c2 >> 2 & 3) as usize], master: false };
        let dvc = r.get(0, 0x1A);
        let level = (r.get(0, 0x03) >> 1 & 0x1F).min(0x14);
        let db = (level as f32 - 0x14 as f32) * 0.5 - dvc.min(0xC8) as f32 * 0.5;
        let route = if dvc > 0xC8 { [Src::Zero; 2] } else { [src, Src::Zero] };
        Path { on, muted: mode == 1, gain_db: [db, db], route, port }
    }
    /// The SDZ pin: low is hardware shutdown, registers return to reset.
    fn set_reset(&mut self, asserted: bool) {
        if asserted { self.regs.reset(); }
        self.sdz_low = asserted;
    }
}

impl I2cDevice for Tas2780 {
    fn start(&mut self, read: bool) -> bool { self.regs.p.start(read); !self.sdz_low }
    fn write(&mut self, b: u8) -> bool {
        if self.sdz_low { return false; }
        if let Some(a) = self.regs.p.write(b) { self.set(a, b); self.regs.next(); }
        true
    }
    fn read(&mut self) -> u8 { let v = self.read_reg(self.regs.page, self.regs.p.ptr); self.regs.next(); v }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::test_bus::{rd, update, wr};

    /// ESPHome tas2780.cpp (e7756d91) TAS2780::init_ (L168-235) with PWR_MODE2, amp level
    /// 0x14, the left channel, volume 1.0; setup leaves it in software shutdown (L142-148).
    fn esphome_setup(c: &mut Tas2780) {
        wr(c, 0x00, 0x00);
        wr(c, 0x01, 0x01);
        assert_eq!(rd(c, 0x05), 0x41, "DC_BLK1 presence check (L179-187)");
        wr(c, 0x00, 0x00); wr(c, 0x0E, 0x44); wr(c, 0x0F, 0x40);
        wr(c, 0x00, 0x01); wr(c, 0x19, 0x00); wr(c, 0x17, 0xC8); wr(c, 0x21, 0x00); wr(c, 0x35, 0x74);
        wr(c, 0x00, 0xFD); wr(c, 0x0D, 0x0D); wr(c, 0x3E, 0x4A); wr(c, 0x0D, 0x00);
        wr(c, 0x00, 0x00);
        update(c, 0x03, 0xC0, 3 << 6); update(c, 0x04, 0x80, 0x80);       // set_power_mode_ (L281-286): mode 2
        wr(c, 0x71, 0x03);
        for r in [0x3B, 0x3C, 0x3D, 0x40, 0x41] { wr(c, r, 0xFF); }
        update(c, 0x5C, 0x03, 0x00);
        update(c, 0x03, 0x3E, 0x14 << 1);                                   // apply_amp_and_channel_config_ (L387-402)
        update(c, 0x0A, 0x3F, 1 << 4 | 3 << 2 | 2);
        wr(c, 0x00, 0x00); wr(c, 0x1A, 0);                                  // write_volume_ (L375-383)
        update(c, 0x02, 0x07, 0x02);                                        // write_mode_ctrl_(SFTW_SHTDWN)
    }

    #[test]
    fn esphome_setup_activate_mute_deactivate() {
        let mut c = Tas2780::new(0);
        assert_eq!(c.address(), 0x38);
        esphome_setup(&mut c);
        assert!(!c.playback().on, "software shutdown after setup");
        update(&mut c, 0x5C, 0x04, 0x04);                                   // activate (L237-245): clear latches, active
        update(&mut c, 0x02, 0x07, 0x00);
        let p = c.playback();
        assert!(p.live());
        assert_eq!(p.route, [Src::Left, Src::Zero]);
        assert_eq!(p.port, Port { framing: Framing::I2s, bits: 32, master: false });
        assert_eq!(p.gain_db, [0.0, 0.0]);
        update(&mut c, 0x02, 0x07, 0x01);                                   // set_mute_: active with mute
        assert!(c.playback().muted);
        wr(&mut c, 0x1A, 40);
        assert_eq!(c.playback().gain_db, [-20.0, -20.0]);
        update(&mut c, 0x02, 0x07, 0x02);                                   // deactivate (L247-253)
        assert!(!c.playback().on);
    }

    #[test]
    fn address_slot_and_hardware_shutdown() {
        let mut c = Tas2780::new(1);
        assert_eq!(c.address(), 0x39);
        wr(&mut c, 0x00, 0x00); wr(&mut c, 0x02, 0x00);
        assert_eq!(c.playback().route[0], Src::Right, "RX_SCFG 0: the slot of the address offset");
        c.set_reset(true);
        assert!(!c.start(false));
        c.set_reset(false);
        assert_eq!(rd(&mut c, 0x02), 0x1A);
        assert_eq!(rd(&mut c, 0x01), 0);
    }
}
