//! TAS5805M stereo class-D amplifier with a DSP (Texas Instruments): an I2S/TDM input, two BTL
//! or one PBTL speaker output, a PDN pin, booked and paged registers, I2C at 0b01011xx
//! (0x2C-0x2F, chosen by the resistor on ADR; datasheet SLASEH5D §7.5.2).
//!
//! From the datasheet (§7.6 "Register maps", book 0 page 0, with the reset values listed
//! there): register 0 of every page selects the page and register 0x7F of page 0 the book;
//! RESET_CTRL (0x01) bit 0 resets the control registers and reads back 0; DEVICE_CTRL_1
//! (0x02) bit 2 selects PBTL; DEVICE_CTRL_2 (0x03) holds CTRL_STATE (bits 1:0: deep sleep,
//! sleep, Hi-Z, play), MUTE (bit 3) and DIS_DSP (bit 4, the DSP held in reset, set at reset);
//! SAP_CTRL1 (0x33) the format (bits 5:4: I2S, TDM/DSP, RTJ, LTJ) and word length (bits 1:0:
//! 16, 20, 24, 32); SAP_CTRL3 (0x35) the data path of each DAC (zero, own, other channel);
//! DIG_VOL (0x4C) +24 dB at 0 to -103 dB at 0xFE in 0.5 dB steps, 0 dB at 0x30, mute at 0xFF;
//! AGAIN (0x54) 0 to -15.5 dB in 0.5 dB steps; POWER_STATE (0x68) reports the state;
//! FAULT_CLEAR (0x78) bit 7 clears analog faults and reads back 0.
//!
//! The playback path is on in play with the DSP out of reset; PDN low holds the chip in
//! shutdown with its registers reset. Guesses (listed in the README): the state changes at
//! once (no deep-sleep exit sequence, no clock checks); PBTL plays the left path; the DSP is
//! a straight pass-through, so the coefficient books (0x8C and the rest: mixer, equaliser,
//! limiter) are stored but do not shape the sound; the faults never set; register access
//! auto-increments within a page.
use super::{AudioChip, Framing, Paged, Path, Port, Src};
use esp_periph::i2c::I2cDevice;

/// I2C address for the ADR resistor setting 0-3 (4.7k, 15k, 47k, 120k to DVDD in the table).
pub fn address(adr: u8) -> u8 { 0x2C | (adr & 3) }

/// Reset values of book 0 page 0 (page, register, value), datasheet §7.6.1.
const DEFAULTS: &[(u8, u8, u8)] = &[
    (0, 0x03, 0x10), (0, 0x33, 0x02), (0, 0x35, 0x11), (0, 0x4C, 0x30), (0, 0x4E, 0x33), (0, 0x4F, 0x30),
    (0, 0x50, 0x07), (0, 0x5D, 0xF8), (0, 0x6D, 0x50), (0, 0x6E, 0x11), (0, 0x6F, 0x24), (0, 0x75, 0xF8),
];

#[derive(emu_snap::Snap)]
pub struct Tas5805m { regs: Paged, pdn_low: bool }

impl Default for Tas5805m { fn default() -> Self { Self::new() } }

impl Tas5805m {
    pub fn new() -> Self { Tas5805m { regs: Paged::new(DEFAULTS, true), pdn_low: false } }
    /// Register `r` of `page` in the current book.
    pub fn reg(&self, page: u8, r: u8) -> u8 { self.read_reg(page, r) }
    pub fn book(&self) -> u8 { self.regs.book }

    fn control_page(&self) -> bool { self.regs.book == 0 && self.regs.page == 0 }
    /// POWER_STATE: 0 deep sleep, 1 sleep, 2 Hi-Z, 3 play.
    pub fn power_state(&self) -> u8 { if self.pdn_low { 0 } else { self.regs.get(0, 0x03) & 3 } }

    fn read_reg(&self, page: u8, r: u8) -> u8 {
        if self.regs.book == 0 && page == 0 {
            match r {
                0x01 | 0x78 => return 0,                                    // write-clear bits
                0x68 => return self.power_state(),
                _ => {}
            }
        }
        self.regs.get(page, r)
    }
    fn set(&mut self, r: u8, v: u8) {
        if self.pdn_low { return; }
        if self.control_page() {
            match r {
                0x01 => { if v & 0x01 != 0 { let (b, p) = (self.regs.book, self.regs.page); self.regs.reset(); self.regs.book = b; self.regs.page = p; } return; }
                0x37..=0x39 | 0x68..=0x73 => return,                      // monitors and faults: read only
                0x78 => return,
                _ => {}
            }
        }
        self.regs.set(r, v);
    }
}

impl AudioChip for Tas5805m {
    fn playback(&self) -> Path {
        let r = &self.regs;
        let c2 = r.get(0, 0x03);
        let on = self.power_state() == 3 && c2 & 0x10 == 0;
        let f = r.get(0, 0x33);
        let framing = match f >> 4 & 3 { 0 => Framing::I2s, 1 => Framing::DspA, 2 => Framing::RightJustified, _ => Framing::LeftJustified };
        let port = Port { framing, bits: [16, 20, 24, 32][(f & 3) as usize], master: false };
        let d = r.get(0, 0x35);
        let pick = |code: u8, own: Src, other: Src| match code { 1 => own, 2 => other, _ => Src::Zero };
        let mut route = [pick(d >> 4 & 3, Src::Left, Src::Right), pick(d & 3, Src::Right, Src::Left)];
        if r.bit(0, 0x02, 2) { route[1] = Src::Zero; }                    // PBTL: one output
        let vol = r.get(0, 0x4C);
        if vol == 0xFF { route = [Src::Zero; 2]; }
        let db = (0x30 as f32 - vol as f32) * 0.5 - (r.get(0, 0x54) & 0x1F) as f32 * 0.5;
        Path { on, muted: c2 & 0x08 != 0, gain_db: [db, db], route, port }
    }
    /// The PDN pin: low shuts the chip down and resets its registers.
    fn set_reset(&mut self, asserted: bool) {
        if asserted { self.regs.reset(); }
        self.pdn_low = asserted;
    }
}

impl I2cDevice for Tas5805m {
    fn start(&mut self, read: bool) -> bool { self.regs.p.start(read); !self.pdn_low }
    fn write(&mut self, b: u8) -> bool {
        if self.pdn_low { return false; }
        if let Some(a) = self.regs.p.write(b) { self.set(a, b); self.regs.next(); }
        true
    }
    fn read(&mut self) -> u8 { let v = self.read_reg(self.regs.page, self.regs.p.ptr); self.regs.next(); v }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::test_bus::{rd, update, wr};

    fn seq(c: &mut Tas5805m, s: &[(u8, u8)]) { for &(r, v) in s { wr(c, r, v); } }

    #[test]
    fn esp_codec_dev_register_table_plays() {
        let mut c = Tas5805m::new();
        c.set_reset(true);                                                 // tas5805m_reset (tas5805m.c L119-128)
        assert!(!c.start(false), "no acknowledge while PDN is low");
        c.set_reset(false);
        // tas5805m_registers (esp-adf dc76461e tas5805m_reg_cfg.h L30-80, L1710-1719): the
        // header and the tail; the DSP coefficient books in between are left out here
        seq(&mut c, &[(0x00, 0x00), (0x7F, 0x00), (0x03, 0x02), (0x01, 0x11), (0x00, 0x00), (0x7F, 0x00), (0x03, 0x02),
                      (0x00, 0x00), (0x7F, 0x00), (0x03, 0x00), (0x00, 0x00), (0x7F, 0x00), (0x46, 0x11), (0x00, 0x00),
                      (0x7F, 0x00), (0x03, 0x02), (0x00, 0x00), (0x7F, 0x00), (0x78, 0x80), (0x00, 0x00), (0x7F, 0x00),
                      (0x61, 0x0B), (0x60, 0x01), (0x7D, 0x11), (0x7E, 0xFF), (0x00, 0x01), (0x51, 0x05), (0x00, 0x00),
                      (0x02, 0x10)]);
        assert_eq!(rd(&mut c, 0x68), 2, "Hi-Z");
        seq(&mut c, &[(0x00, 0x00), (0x7F, 0x8C), (0x00, 0x29), (0x18, 0x00), (0x00, 0x00)]);
        assert_eq!(c.book(), 0x8C);
        assert_eq!(rd(&mut c, 0x7F), 0x8C, "page 0 register 0x7F reads the book");
        seq(&mut c, &[(0x00, 0x00), (0x7F, 0x00), (0x30, 0x00), (0x4C, 0x30), (0x03, 0x03), (0x00, 0x00), (0x7F, 0x00), (0x78, 0x80)]);
        assert_eq!(rd(&mut c, 0x68), 3, "play");
        let p = c.playback();
        assert!(p.live());
        assert_eq!(p.port, Port { framing: Framing::I2s, bits: 24, master: false });
        assert_eq!(p.route, [Src::Left, Src::Right]);
        assert_eq!(p.gain_db, [0.0, 0.0]);
        // tas5805m_set_volume(-20 dB) (L151-164) and tas5805m_set_mute(true) (L179-197)
        wr(&mut c, 0x4C, 0x30 + 40);
        assert_eq!(c.playback().gain_db, [-20.0, -20.0]);
        update(&mut c, 0x03, 0, 0x08);
        assert!(c.playback().muted);
    }

    #[test]
    fn esphome_init_pbtl_and_deep_sleep() {
        // ESPHome tas58xx.cpp (e7756d91) TAS58xx::init_ (L99-142), model_tas5805m.cpp startup
        // sequence (L10-20), PBTL, analog gain -3 dB, volume 0 dB, play, unmuted
        let mut c = Tas5805m::new();
        seq(&mut c, &[(0x00, 0x00), (0x7F, 0x00), (0x00, 0x00), (0x03, 0x02), (0x01, 0x11), (0x03, 0x02)]);
        seq(&mut c, &[(0x03, 0x00), (0x46, 0x01), (0x03, 0x02), (0x7D, 0x11), (0x7E, 0xFF), (0x00, 0x01), (0x51, 0x05),
                      (0x00, 0x00), (0x53, 0x60)]);
        seq(&mut c, &[(0x02, 0x04), (0x54, 6), (0x4C, 0x30), (0x03, 0x03), (0x78, 0x80)]);
        let p = c.playback();
        assert!(p.live());
        assert_eq!(p.route, [Src::Left, Src::Zero]);
        assert_eq!(p.gain_db, [-3.0, -3.0]);
        wr(&mut c, 0x03, 0x00);                                            // deactivate: deep sleep
        assert_eq!(rd(&mut c, 0x68), 0);
        assert!(!c.playback().on);
        assert_eq!(rd(&mut c, 0x03), 0x00);
        wr(&mut c, 0x01, 0x01);                                            // RST_CONTROL_REG
        assert_eq!([rd(&mut c, 0x03), rd(&mut c, 0x01), rd(&mut c, 0x54)], [0x10, 0, 0]);
        assert_eq!(address(1), 0x2D);
    }
}
