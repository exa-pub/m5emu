//! Hynitron CST816 family of self-capacitance touch controllers (I2C 0x15): CST816S, CST816T,
//! CST816D, CST820 and CST716 share one register map and differ in the chip ID at 0xA7
//! (`Variant`). One finger, a gesture code, 8-bit registers behind the usual pointer.
//!
//! From the register declaration (Waveshare's `CST816S_register_declaration.pdf`, see the
//! README) and the datasheet (CST816S V1.4):
//! - 0x01 GestureID (0x01 up, 0x02 down, 0x03 left, 0x04 right swipe, 0x05 click, 0x0B double
//!   click, 0x0C long press), 0x02 FingerNum, 0x03..0x06 X and Y, high nibble first, 12 bits;
//! - 0xA7 ChipID, 0xA8 ProjID, 0xA9 FwVersion;
//! - 0xEC MotionMask (bit 0 enables double click), 0xED IrqPluseWidth (0.1 ms, default 10),
//!   0xEE NorScanPer (10 ms, default 1), 0xF4..0xF8 low-power scan settings (defaults 5, 48,
//!   3, 7), 0xF9 AutoSleepTime (s, default 2), 0xFA IrqCtl (bit 7 EnTest: periodic pulses, bit 6
//!   EnTouch: periodic pulses while touched, bit 5 EnChange: a pulse when the touch state
//!   changes, bit 4 EnMotion: a pulse on a gesture, bit 0 OnceWLP: one pulse for a long press),
//!   0xFB AutoReset (s, default 5), 0xFC LongPressTime (s, default 10), 0xFD IOCtl, 0xFE
//!   DisAutoSleep (default 0);
//! - the interrupt line is a low pulse ("IRQ: up/down edge optional"); RSTn low resets the
//!   whole chip; the sleep command puts it in deep sleep, which only reset ends.
//!
//! Guesses (the documents do not say; listed in the README): IrqCtl's reset value (0x60 here,
//! periodic pulses while touched and one on every change), the values of 0x00, 0xA8, 0xA9 and
//! the BPC registers, the gesture thresholds (`SWIPE_MIN`, `LONG_PRESS_NS`, `DOUBLE_CLICK_NS`),
//! when the gesture register is cleared (on the next press), that the coordinates keep the last
//! position after a lift, that bits 7:6 of 0x03 read 0, and that a chip in deep sleep does not
//! acknowledge its address. The sleep command is a write of 0x03 to 0xE5 in SensorLib and to
//! 0xA5 in LovyanGFX; both are accepted. Standby after AutoSleepTime is not modelled: the chip
//! keeps answering (LovyanGFX suspects a sleeping CST816S may not).
//!
//! Key areas: a panel whose sensor reaches beyond the glass has keys printed there, and the
//! chip's firmware (configured per panel by the maker) reports a touch on one as a finger at a
//! fixed coordinate outside the display (`with_key_points`; Nologo's Xingzhi Metal reports its
//! three keys at (20, 600), (40, 600) and (60, 600): xiaozhi `nologo/xingzhi-metal-1.54-wifi/
//! cst816x.cc`). A key is then the finger at that point, down and up.
use super::{Finger, Fingers, Irq, Stroke, Swipe};
use crate::RegPtr;
use esp_periph::i2c::I2cDevice;

/// The part, told apart by firmware through the chip ID at 0xA7 (SensorLib
/// `TouchDrvCST816.hpp` L111-L115).
#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub enum Variant { Cst816s, Cst816t, Cst816d, Cst820, Cst716 }
impl Variant {
    pub fn chip_id(self) -> u8 {
        match self { Variant::Cst816s => 0xb4, Variant::Cst816t => 0xb5, Variant::Cst816d => 0xb6, Variant::Cst820 => 0xb7, Variant::Cst716 => 0x20 }
    }
}

pub const ADDRESS: u8 = 0x15;
/// Guess: how far a finger travels before a lift reports a swipe rather than a click.
pub const SWIPE_MIN: u16 = 30;
/// Guess: how long a finger rests before the gesture register says long press.
pub const LONG_PRESS_NS: u64 = 1_000_000_000;
/// Guess: the longest gap between two clicks that make a double click.
pub const DOUBLE_CLICK_NS: u64 = 400_000_000;

pub mod gesture {
    pub const NONE: u8 = 0x00;
    pub const UP: u8 = 0x01;
    pub const DOWN: u8 = 0x02;
    pub const LEFT: u8 = 0x03;
    pub const RIGHT: u8 = 0x04;
    pub const CLICK: u8 = 0x05;
    pub const DOUBLE_CLICK: u8 = 0x0b;
    pub const LONG_PRESS: u8 = 0x0c;
}

const IRQ_EN_TEST: u8 = 0x80;
const IRQ_EN_TOUCH: u8 = 0x40;
const IRQ_EN_CHANGE: u8 = 0x20;
const IRQ_EN_MOTION: u8 = 0x10;
const IRQ_ONCE_WLP: u8 = 0x01;

#[derive(emu_snap::Snap)]
pub struct Cst816 {
    pub variant: Variant,
    pub regs: [u8; 256],
    p: RegPtr,
    fingers: Fingers<1>,
    /// the last position reported, kept after a lift
    last: Finger,
    stroke: Stroke,
    irq: Irq,
    /// the next periodic pulse while touched (EnTouch) or always (EnTest)
    next_scan: u64,
    long_pressed: bool,
    last_click: Option<u64>,
    /// RSTn is low: the chip does not answer
    pub in_reset: bool,
    /// deep sleep after the sleep command, until reset
    pub asleep: bool,
    /// the coordinates the chip reports for the key areas beyond the glass, key 0 first
    key_points: Vec<(u16, u16)>,
}

impl Cst816 {
    pub fn new(variant: Variant) -> Self {
        let mut c = Cst816 { variant, regs: [0; 256], p: RegPtr::default(), fingers: Fingers::default(), last: Finger::default(), stroke: Stroke::default(),
                             irq: Irq::default(), next_scan: 0, long_pressed: false, last_click: None, in_reset: false, asleep: false, key_points: Vec::new() };
        c.load_defaults();
        c
    }
    /// A panel with key areas beyond the glass, reported as touches at these points.
    pub fn with_key_points(mut self, points: &[(u16, u16)]) -> Self { self.key_points = points.to_vec(); self }
    fn load_defaults(&mut self) {
        let now = self.irq.now;
        self.regs = [0; 256];
        self.regs[0xa7] = self.variant.chip_id();
        self.regs[0xa9] = 0x01; // guess; SensorLib takes a CST716 only with a non-zero version
        for &(r, v) in &[(0xedu8, 10u8), (0xee, 1), (0xf4, 5), (0xf5, 48), (0xf6, 3), (0xf7, 7), (0xf9, 2), (0xfb, 5), (0xfc, 10)] { self.regs[r as usize] = v; }
        self.regs[0xfa] = IRQ_EN_TOUCH | IRQ_EN_CHANGE; // guess
        self.fingers.clear();
        self.last = Finger::default();
        self.stroke = Stroke::default();
        self.irq = Irq { now, ..Irq::default() };
        self.long_pressed = false;
        self.last_click = None;
        self.asleep = false;
    }
    fn pulse_width(&self) -> u64 { self.regs[0xed].clamp(1, 200) as u64 * 100_000 }
    fn scan_period(&self) -> u64 { self.regs[0xee].clamp(1, 30) as u64 * 10_000_000 }
    fn irq_on(&mut self, mask: u8) { if self.regs[0xfa] & mask != 0 { let w = self.pulse_width(); self.irq.pulse(w); } }
    fn set_gesture(&mut self, g: u8) {
        self.regs[0x01] = g;
        if g == gesture::LONG_PRESS && self.regs[0xfa] & IRQ_ONCE_WLP == 0 { return; }
        self.irq_on(IRQ_EN_MOTION);
    }

    /// The host's finger (only id 0 exists).
    pub fn touch(&mut self, id: usize, x: u16, y: u16, down: bool) {
        if self.in_reset || self.asleep { return; }
        let was = self.fingers.f[0].down;
        if !self.fingers.set(id, x, y, down) { return; }
        let now = self.irq.now;
        match (was, down) {
            (false, true) => {
                self.regs[0x01] = gesture::NONE;
                self.stroke.press(x, y, now);
                self.long_pressed = false;
                self.next_scan = now + self.scan_period();
                self.irq_on(IRQ_EN_CHANGE);
            }
            (true, true) => self.stroke.moved(x, y),
            (true, false) => {
                let g = match self.stroke.swipe(SWIPE_MIN) {
                    Some(Swipe::Up) => gesture::UP, Some(Swipe::Down) => gesture::DOWN,
                    Some(Swipe::Left) => gesture::LEFT, Some(Swipe::Right) => gesture::RIGHT,
                    None if self.long_pressed => gesture::LONG_PRESS,
                    None => {
                        let double = self.regs[0xec] & 1 != 0 && self.last_click.is_some_and(|t| now.saturating_sub(t) <= DOUBLE_CLICK_NS);
                        self.last_click = if double { None } else { Some(now) };
                        if double { gesture::DOUBLE_CLICK } else { gesture::CLICK }
                    }
                };
                self.stroke.active = false;
                // the lift and the gesture it makes are one report
                if g == gesture::LONG_PRESS { self.irq_on(IRQ_EN_CHANGE); } else { self.regs[0x01] = g; self.irq_on(IRQ_EN_CHANGE | IRQ_EN_MOTION); }
            }
            (false, false) => {}
        }
        if down { self.last = self.fingers.f[0]; }
    }

    pub fn set_reset(&mut self, asserted: bool) {
        if self.in_reset && !asserted { self.load_defaults(); }
        self.in_reset = asserted;
    }
    pub fn int_low(&self) -> bool { !self.in_reset && self.irq.low() }

    pub fn advance(&mut self, now: u64) {
        self.irq.now = now;
        if self.in_reset || self.asleep { return; }
        let touching = self.fingers.any();
        if touching && !self.long_pressed && self.stroke.swipe(SWIPE_MIN).is_none() && self.stroke.held_ns(now) >= LONG_PRESS_NS {
            self.long_pressed = true;
            self.set_gesture(gesture::LONG_PRESS);
        }
        let periodic = (touching && self.regs[0xfa] & IRQ_EN_TOUCH != 0) || self.regs[0xfa] & IRQ_EN_TEST != 0;
        if !periodic { self.next_scan = now + self.scan_period(); return; }
        if now >= self.next_scan {
            let w = self.pulse_width();
            self.irq.pulse(w);
            self.next_scan = now + self.scan_period();
        }
    }

    fn reg(&self, r: u8) -> u8 {
        let f = self.last;
        match r {
            0x02 => self.fingers.count() as u8,
            0x03 => (f.x >> 8) as u8 & 0x0f,
            0x04 => f.x as u8,
            0x05 => (f.y >> 8) as u8 & 0x0f,
            0x06 => f.y as u8,
            _ => self.regs[r as usize],
        }
    }
}

impl I2cDevice for Cst816 {
    fn start(&mut self, read: bool) -> bool { self.p.start(read); !self.in_reset && !self.asleep }
    fn write(&mut self, b: u8) -> bool {
        if let Some(r) = self.p.write(b) {
            match r {
                0xa5 | 0xe5 if b == 0x03 => self.asleep = true,
                0x01..=0x06 | 0xa7..=0xa9 => {}   // the report and the identity are read-only
                _ => self.regs[r as usize] = b,
            }
            self.p.ptr = self.p.ptr.wrapping_add(1);
        }
        true
    }
    fn read(&mut self) -> u8 { let v = self.reg(self.p.ptr); self.p.ptr = self.p.ptr.wrapping_add(1); v }
}

impl crate::TouchPanel for Cst816 {
    fn touch(&mut self, id: usize, x: u16, y: u16, down: bool) { Cst816::touch(self, id, x, y, down); }
    fn int_low(&self) -> bool { Cst816::int_low(self) }
    fn set_reset(&mut self, asserted: bool) { Cst816::set_reset(self, asserted); }
    fn touches(&self) -> Vec<(usize, u16, u16)> { self.fingers.touches() }
    fn advance(&mut self, now_ns: u64) { Cst816::advance(self, now_ns); }
    fn key(&mut self, n: usize, down: bool) -> bool {
        let Some(&(x, y)) = self.key_points.get(n) else { return false };
        Cst816::touch(self, 0, x, y, down);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::touch::test_bus::{read, write};
    const MS: u64 = 1_000_000;

    fn reset(t: &mut Cst816) { t.set_reset(true); t.set_reset(false); }

    #[test]
    fn esp_bsp_probe_and_read() {
        // esp_lcd_touch_cst816s.c: reset (L180-L191), read the ID at 0xA7 (L195-L201), then
        // read_data reads 5 bytes from 0x02: num, x_h:4, x_l, y_h:4, y_l (L106-L127)
        let mut t = Cst816::new(Variant::Cst816s);
        reset(&mut t);
        assert_eq!(read(&mut t, &[0xa7], 1).unwrap(), [0xb4]);
        assert_eq!(read(&mut t, &[0x02], 5).unwrap()[0], 0, "no finger");
        t.touch(0, 0x123, 0x0e7, true);
        let d = read(&mut t, &[0x02], 5).unwrap();
        assert_eq!(d[0], 1);
        assert_eq!(((d[1] as u16 & 0x0f) << 8 | d[2] as u16, (d[3] as u16 & 0x0f) << 8 | d[4] as u16), (0x123, 0x0e7));
    }

    #[test]
    fn a_key_area_reports_its_fixed_point() {
        // xiaozhi nologo/xingzhi-metal-1.54-wifi cst816x.cc: reads the ID at 0xA7, then 6 bytes
        // from 0x02 and takes (20, 600), (40, 600), (60, 600) for its three keys
        let mut t = Cst816::new(Variant::Cst816d).with_key_points(&[(20, 600), (40, 600), (60, 600)]);
        assert_eq!(read(&mut t, &[0xa7], 1).unwrap(), [0xb6]);
        assert!(crate::TouchPanel::key(&mut t, 1, true));
        let d = read(&mut t, &[0x02], 6).unwrap();
        assert_eq!((d[0] & 0x0f, (d[1] as u16 & 0x0f) << 8 | d[2] as u16, (d[3] as u16 & 0x0f) << 8 | d[4] as u16), (1, 40, 600));
        assert!(crate::TouchPanel::key(&mut t, 1, false));
        assert_eq!(read(&mut t, &[0x02], 1).unwrap()[0] & 0x0f, 0);
        assert!(!crate::TouchPanel::key(&mut t, 3, true), "no fourth key");
    }

    #[test]
    fn sensorlib_accepts_every_variant() {
        // TouchDrvCST816.cpp initImpl L132-L153: ID at 0xA7, version at 0xA9; a CST716 also needs
        // a non-zero version. getTouchPoints reads 13 bytes from 0x00 and decodes [2..6] (L43-L58).
        for v in [Variant::Cst816s, Variant::Cst816t, Variant::Cst816d, Variant::Cst820, Variant::Cst716] {
            let mut t = Cst816::new(v);
            let id = read(&mut t, &[0xa7], 1).unwrap()[0];
            let ver = read(&mut t, &[0xa9], 1).unwrap()[0];
            assert!([0xb4, 0xb5, 0xb6, 0xb7].contains(&id) || (id == 0x20 && ver != 0), "{v:?}");
            t.touch(0, 200, 17, true);
            let b = read(&mut t, &[0x00], 13).unwrap();
            assert!(b[2] != 0 && b[2] != 0xff && b[2] & 0x0f == 1);
            assert_eq!(((b[3] as u16 & 0x0f) << 8 | b[4] as u16, (b[5] as u16 & 0x0f) << 8 | b[6] as u16), (200, 17));
        }
    }

    #[test]
    fn lovyangfx_init_and_continued_read() {
        // Touch_CSTxxx.inl _check_init L154-L168: write 0x00 = 0, read 3 bytes from 0xA7, IrqCtl
        // 0x20 (pulse on change only), pulse width 20 = 2 ms; _read_data L200-L226 reads FingerNum
        // and then the rest of the point within the same transaction.
        let mut t = Cst816::new(Variant::Cst816t);
        assert!(write(&mut t, &[0x00, 0x00]));
        assert_eq!(read(&mut t, &[0xa7], 3).unwrap()[0], 0xb5);
        write(&mut t, &[0xfa, 0x20]);
        write(&mut t, &[0xed, 20]);
        t.advance(10 * MS);
        t.touch(0, 50, 60, true);
        assert!(t.int_low(), "a change pulses INT");
        t.advance(12 * MS);
        assert!(!t.int_low(), "after 2 ms the pulse is over");
        t.advance(40 * MS);
        assert!(!t.int_low(), "no periodic pulses with EnTouch off");
        let d = read(&mut t, &[0x02], 5).unwrap();
        assert_eq!((d[0], d[2], d[4]), (1, 50, 60));
    }

    #[test]
    fn linux_reads_gesture_and_position_from_0x01() {
        // hynitron-cst816x.c L118-L121: 6 bytes from 0x01: gesture, active, be16 x, be16 y
        let mut t = Cst816::new(Variant::Cst816s);
        t.advance(0);
        t.touch(0, 100, 200, true);
        t.advance(50 * MS);
        t.touch(0, 100, 120, true);
        t.touch(0, 100, 120, false);
        let d = read(&mut t, &[0x01], 6).unwrap();
        assert_eq!(d[0], gesture::UP, "a finger moving up the screen");
        assert_eq!(d[1], 0, "lifted");
        assert_eq!((u16::from_be_bytes([d[2], d[3]]) & 0xfff, u16::from_be_bytes([d[4], d[5]]) & 0xfff), (100, 120));
    }

    #[test]
    fn clicks_double_clicks_and_long_presses() {
        let mut t = Cst816::new(Variant::Cst820);
        t.advance(0);
        t.touch(0, 10, 10, true); t.touch(0, 10, 10, false);
        assert_eq!(read(&mut t, &[0x01], 1).unwrap()[0], gesture::CLICK);
        write(&mut t, &[0xec, 0x01]); // EnDClick
        t.advance(500 * MS);
        t.touch(0, 10, 10, true); t.touch(0, 10, 10, false);
        t.advance(600 * MS);
        t.touch(0, 10, 10, true); t.touch(0, 10, 10, false);
        assert_eq!(read(&mut t, &[0x01], 1).unwrap()[0], gesture::DOUBLE_CLICK);
        t.touch(0, 10, 10, true);
        t.advance(2_000 * MS);
        assert_eq!(read(&mut t, &[0x01], 1).unwrap()[0], gesture::LONG_PRESS, "while still held");
        t.touch(0, 10, 10, false);
        assert_eq!(read(&mut t, &[0x01], 1).unwrap()[0], gesture::LONG_PRESS);
    }

    #[test]
    fn periodic_pulses_while_touched_and_deep_sleep_until_reset() {
        let mut t = Cst816::new(Variant::Cst816d);
        t.advance(0);
        t.touch(0, 1, 1, true);
        let mut edges = 0;
        let mut was = t.int_low();
        for ms in 1..=100 { t.advance(ms * MS); let now = t.int_low(); if now && !was { edges += 1; } was = now; }
        assert!((9..=11).contains(&edges), "a pulse per 10 ms scan, got {edges}");
        t.touch(0, 1, 1, false);
        write(&mut t, &[0xe5, 0x03]);
        assert!(read(&mut t, &[0xa7], 1).is_none(), "deep sleep: no acknowledge");
        reset(&mut t);
        assert_eq!(read(&mut t, &[0xa7], 1).unwrap(), [0xb6]);
    }
}
