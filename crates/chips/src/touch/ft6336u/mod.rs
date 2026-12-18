//! FT6336U capacitive touch controller (I2C 0x38), from FocalTech's register document: two
//! touch points, each with an event (down / up / contact), an id and 12-bit coordinates, behind
//! the usual register pointer. The INT line is low while a report is waiting or a finger is on
//! the glass (polling mode, G_MODE = 0) — the board mirrors `int_low()` onto the pin. A lift-up
//! keeps it low until the host has read the report, or has read TD_STATUS (02h) and found no
//! finger: esp-bsp's driver stops there when the count is zero (`esp_lcd_touch_ft5x06.c`
//! `read_data`), and brookesia apps that read only on an interrupt would otherwise never see the
//! line rise again (a guess: the chip lets INT go when its scan finds the glass empty).
//!
//! The other FocalTech parts the drivers treat alike (esp-bsp `esp_lcd_touch_ft5x06`, SensorLib
//! `TouchDrvFT6X36`, LovyanGFX `Touch_FT5x06`) are a `Variant`: the chip ID at 0xA3 (CIPHER) and
//! the number of point records differ. SensorLib's IDs (`TouchDrvFT6X36.hpp` L215-L220): FT6336U
//! 0x64, FT6206 0x06, FT6236 0x36, FT5336 0x14, FT3267 0x33, FT3068 0xA0; vendor ID 0x11. The
//! FT5x06 map has five records, 0x03..0x1E (esp-bsp `esp_lcd_touch_ft5x06.c` L24-L48).
//! Guesses: the FT3168 and FT6146 chip IDs (no driver checked has them), two records for the
//! FT3168, FT6146 and the FT6x06/FT6x36 parts, and the FT6336U's register defaults for all.
use crate::RegPtr;
use esp_periph::i2c::I2cDevice;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, emu_snap::Snap)]
pub struct Point { pub down: bool, pub x: u16, pub y: u16, /// 0 = press down, 1 = lift up, 2 = contact
                   event: u8, reported: bool }

/// The FocalTech parts that share this register map.
#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub enum Variant { Ft6336u, Ft6206, Ft6236, Ft5336, Ft5x06, Ft3267, Ft3068, Ft3168, Ft6146 }
impl Variant {
    pub fn chip_id(self) -> u8 {
        match self {
            Variant::Ft6336u => 0x64, Variant::Ft6206 => 0x06, Variant::Ft6236 => 0x36, Variant::Ft5336 | Variant::Ft5x06 => 0x14,
            Variant::Ft3267 => 0x33, Variant::Ft3068 => 0xa0,
            Variant::Ft3168 => 0x03,   // guess
            Variant::Ft6146 => 0x46,   // guess
        }
    }
    /// Point records in the report.
    pub fn max_points(self) -> usize { match self { Variant::Ft5336 | Variant::Ft5x06 => 5, _ => 2 } }
}

pub const ADDRESS: u8 = 0x38;
const MAX: usize = 5;

#[derive(emu_snap::Snap)]
pub struct Ft6336u {
    pub variant: Variant,
    pub regs: [u8; 256],
    p: RegPtr,
    pub points: [Point; MAX],
    /// the chip is held in reset (its RSTN pin is low): no answer on the bus
    pub in_reset: bool,
    /// a lift-up report has not been read yet
    up_pending: bool,
    pub reads: u64,
}

impl Default for Ft6336u { fn default() -> Self { Self::new() } }

impl Ft6336u {
    pub fn new() -> Self { Self::with_variant(Variant::Ft6336u) }
    pub fn with_variant(variant: Variant) -> Self {
        let mut t = Ft6336u { variant, regs: [0; 256], p: RegPtr::default(), points: [Point::default(); MAX], in_reset: false, up_pending: false, reads: 0 };
        t.load_defaults();
        t
    }
    fn load_defaults(&mut self) {
        self.regs = [0; 256];
        for &(r, v) in &[(0x80u8, 0x16u8), (0x85, 0xa0), (0x86, 0x01), (0x87, 0x0a), (0x88, 0x06), (0x89, 0x28), (0x91, 0x01), (0x92, 0x03), (0x93, 0x00),
                         (0xa1, 0x30), (0xa2, 0x01), (0xa3, 0x64), (0xa4, 0x00), (0xa5, 0x00), (0xa6, 0x05), (0xa8, 0x11), (0xaf, 0x01), (0xbc, 0x01)] {
            self.regs[r as usize] = v;
        }
        self.regs[0xa3] = self.variant.chip_id();
    }
    fn n(&self) -> usize { self.variant.max_points() }
    /// The last register of the last point record.
    fn report_end(&self) -> u8 { 0x02 + 6 * self.n() as u8 }
    /// RSTN: a low level stops the chip, the rising edge restarts it with default registers.
    pub fn set_reset(&mut self, asserted: bool) {
        if self.in_reset && !asserted { self.load_defaults(); self.points = [Point::default(); MAX]; self.up_pending = false; }
        self.in_reset = asserted;
    }

    /// A finger's state from the host: `id` below the variant's point count, panel coordinates.
    pub fn touch(&mut self, id: usize, x: u16, y: u16, down: bool) {
        if id >= self.n() { return; }
        let Some(p) = self.points.get_mut(id) else { return };
        if down {
            p.event = if p.down { 2 } else { 0 };
            p.x = x; p.y = y; p.down = true; p.reported = false;
        } else if p.down {
            p.down = false; p.event = 1; p.reported = false;
            self.up_pending = true;
        }
    }
    pub fn touching(&self) -> usize { self.points.iter().filter(|p| p.down).count() }
    /// The INT pin: low while a finger is down or a lift-up has not been collected.
    pub fn int_low(&self) -> bool { !self.in_reset && (self.touching() > 0 || self.up_pending) }

    fn point_reg(&self, slot: usize, k: u8) -> u8 {
        // slots are filled in id order with the fingers that are down, then a just-lifted one
        let n = self.n();
        let mut order: Vec<usize> = (0..n).filter(|&i| self.points[i].down).collect();
        order.extend((0..n).filter(|&i| !self.points[i].down && self.points[i].event == 1 && !self.points[i].reported));
        let Some(&i) = order.get(slot) else { return 0xff };   // an empty slot reads all ones
        let p = &self.points[i];
        match k {
            0 => (p.event << 6) | ((p.x >> 8) as u8 & 0x0f),
            1 => p.x as u8,
            2 => ((i as u8) << 4) | ((p.y >> 8) as u8 & 0x0f),
            3 => p.y as u8,
            4 => if p.down { 0x40 } else { 0 },       // weight
            _ => if p.down { 0x10 } else { 0 },       // area
        }
    }
    fn reg(&mut self, r: u8) -> u8 {
        match r {
            0x02 => { if self.touching() == 0 { self.up_pending = false; } self.touching() as u8 }
            0x03..=0x20 if r <= self.report_end() => {
                let v = self.point_reg(((r - 0x03) / 6) as usize, (r - 0x03) % 6);
                // the end of a full report: events become "contact", a lift-up is consumed
                if r == self.report_end() { self.report_read(); }
                v
            }
            _ => self.regs[r as usize],
        }
    }
    fn report_read(&mut self) {
        for p in &mut self.points { if p.down { p.event = 2; } p.reported = true; }
        self.up_pending = false;
    }
}

impl I2cDevice for Ft6336u {
    fn start(&mut self, read: bool) -> bool { self.p.start(read); !self.in_reset }
    fn write(&mut self, b: u8) -> bool {
        if let Some(r) = self.p.write(b) { if r >= 0x80 { self.regs[r as usize] = b; } self.p.ptr = self.p.ptr.wrapping_add(1); }
        true
    }
    fn read(&mut self) -> u8 { self.reads += 1; let v = self.reg(self.p.ptr); self.p.ptr = self.p.ptr.wrapping_add(1); v }
    fn stop(&mut self) {
        // a driver that only reads the first point (0x02..0x06) still acknowledges the report
        if self.p.ptr > 0x03 && self.p.ptr <= self.report_end() { self.report_read(); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rd(t: &mut Ft6336u, r: u8, n: usize) -> Vec<u8> { t.start(false); I2cDevice::write(t, r); t.start(true); let v = (0..n).map(|_| I2cDevice::read(t)).collect(); t.stop(); v }

    #[test]
    fn a_touch_reports_down_then_contact_then_up() {
        let mut t = Ft6336u::new();
        assert_eq!(rd(&mut t, 0xa3, 1), [0x64]);
        assert!(!t.int_low());
        t.touch(0, 300, 250, true);
        assert!(t.int_low());
        let r = rd(&mut t, 0x02, 5);
        assert_eq!(r, [1, 0x01, 0x2c, 0x00, 0xfa], "one point, press-down event, x = 300, id 0, y = 250");
        t.touch(0, 301, 250, true);
        assert_eq!(rd(&mut t, 0x02, 5)[1] >> 6, 2, "contact");
        t.touch(0, 0, 0, false);
        assert!(t.int_low(), "the lift-up is still to be read");
        let r = rd(&mut t, 0x02, 5);
        assert_eq!((r[0], r[1] >> 6), (0, 1), "no points, lift-up event");
        assert!(!t.int_low());
    }

    #[test]
    fn reading_an_empty_td_status_releases_int_after_a_lift_up() {
        let mut t = Ft6336u::new();
        t.touch(0, 300, 250, true);
        rd(&mut t, 0x02, 5);
        t.touch(0, 0, 0, false);
        assert!(t.int_low());
        assert_eq!(rd(&mut t, 0x02, 1), [0], "the driver reads the count and stops");
        assert!(!t.int_low(), "INT rises, so the next touch makes an edge");
        t.touch(0, 10, 10, true);
        assert!(t.int_low());
    }

    #[test]
    fn two_fingers_fill_both_slots_and_reset_silences_the_chip() {
        let mut t = Ft6336u::new();
        t.touch(0, 10, 20, true); t.touch(1, 200, 270, true);
        let r = rd(&mut t, 0x02, 13);
        assert_eq!(r[0], 2);
        assert_eq!((r[7] & 0x0f, r[8], r[9] >> 4, r[10]), (0, 200, 1, 14), "second slot: x = 200, id 1, y = 270");
        t.set_reset(true);
        assert!(!t.start(true) && !t.int_low());
        t.set_reset(false);
        assert_eq!(t.touching(), 0);
    }

    #[test]
    fn esp_bsp_ft5x06_init_and_five_points() {
        // esp_lcd_touch_ft5x06.c touch_ft5x06_init L289-L322 writes thresholds and periods;
        // read_data L185-L208 reads the count at 0x02, then 6 bytes per point from 0x03
        let mut t = Ft6336u::with_variant(Variant::Ft5x06);
        for (r, v) in [(0x80u8, 70u8), (0x81, 60), (0x82, 16), (0x83, 60), (0x84, 10), (0x85, 20), (0x87, 2), (0x88, 12), (0x89, 40)] {
            t.start(false); I2cDevice::write(&mut t, r); I2cDevice::write(&mut t, v); t.stop();
        }
        assert_eq!(rd(&mut t, 0x88, 1), [12]);
        for i in 0..5 { t.touch(i, 100 + i as u16, 200 + i as u16, true); }
        let n = rd(&mut t, 0x02, 1)[0] as usize;
        assert_eq!(n, 5);
        let d = rd(&mut t, 0x03, 6 * n);
        for i in 0..5 {
            let p = &d[i * 6..];
            assert_eq!(((p[2] & 0xf0) >> 4, ((p[0] as u16 & 0x0f) << 8) + p[1] as u16, ((p[2] as u16 & 0x0f) << 8) + p[3] as u16),
                       (i as u8, 100 + i as u16, 200 + i as u16));
        }
    }

    #[test]
    fn sensorlib_accepts_the_ids_it_knows() {
        // TouchDrvFT6X36.cpp initImpl L170-L193: vendor ID at 0xA8, chip ID at 0xA3
        for v in [Variant::Ft6336u, Variant::Ft6206, Variant::Ft6236, Variant::Ft5336, Variant::Ft3267, Variant::Ft3068] {
            let mut t = Ft6336u::with_variant(v);
            assert!([0x11, 0xcd, 0x51].contains(&rd(&mut t, 0xa8, 1)[0]));
            assert!([0x33, 0xa0, 0x14, 0x06, 0x36, 0x64].contains(&rd(&mut t, 0xa3, 1)[0]), "{v:?}");
        }
        let mut t = Ft6336u::with_variant(Variant::Ft6146);
        t.touch(2, 1, 1, true);
        assert_eq!(t.touching(), 0, "a two-point part has no third finger");
    }
}

impl crate::TouchPanel for Ft6336u {
    fn touch(&mut self, id: usize, x: u16, y: u16, down: bool) { Ft6336u::touch(self, id, x, y, down); }
    fn int_low(&self) -> bool { Ft6336u::int_low(self) }
    fn set_reset(&mut self, asserted: bool) { Ft6336u::set_reset(self, asserted); }
    fn touches(&self) -> Vec<(usize, u16, u16)> { self.points.iter().enumerate().filter(|(_, p)| p.down).map(|(i, p)| (i, p.x, p.y)).collect() }
}
