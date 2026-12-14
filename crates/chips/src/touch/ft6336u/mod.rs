//! FT6336U capacitive touch controller (I2C 0x38), from FocalTech's register document: two
//! touch points, each with an event (down / up / contact), an id and 12-bit coordinates, behind
//! the usual register pointer. The INT line is low while a report is waiting or a finger is on
//! the glass (polling mode, G_MODE = 0) — the board mirrors `int_low()` onto the pin.
use crate::RegPtr;
use esp_periph::i2c::I2cDevice;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Point { pub down: bool, pub x: u16, pub y: u16, /// 0 = press down, 1 = lift up, 2 = contact
                   event: u8, reported: bool }

pub struct Ft6336u {
    pub regs: [u8; 256],
    p: RegPtr,
    pub points: [Point; 2],
    /// the chip is held in reset (its RSTN pin is low): no answer on the bus
    pub in_reset: bool,
    /// a lift-up report has not been read yet
    up_pending: bool,
    pub reads: u64,
}

impl Default for Ft6336u { fn default() -> Self { Self::new() } }

impl Ft6336u {
    pub fn new() -> Self {
        let mut t = Ft6336u { regs: [0; 256], p: RegPtr::default(), points: [Point::default(); 2], in_reset: false, up_pending: false, reads: 0 };
        t.load_defaults();
        t
    }
    fn load_defaults(&mut self) {
        self.regs = [0; 256];
        for &(r, v) in &[(0x80u8, 0x16u8), (0x85, 0xa0), (0x86, 0x01), (0x87, 0x0a), (0x88, 0x06), (0x89, 0x28), (0x91, 0x01), (0x92, 0x03), (0x93, 0x00),
                         (0xa1, 0x30), (0xa2, 0x01), (0xa3, 0x64), (0xa4, 0x00), (0xa5, 0x00), (0xa6, 0x05), (0xa8, 0x11), (0xaf, 0x01), (0xbc, 0x01)] {
            self.regs[r as usize] = v;
        }
    }
    /// RSTN: a low level stops the chip, the rising edge restarts it with default registers.
    pub fn set_reset(&mut self, asserted: bool) {
        if self.in_reset && !asserted { self.load_defaults(); self.points = [Point::default(); 2]; self.up_pending = false; }
        self.in_reset = asserted;
    }

    /// A finger's state from the host: `id` 0 or 1, panel coordinates.
    pub fn touch(&mut self, id: usize, x: u16, y: u16, down: bool) {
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
        let mut order: Vec<usize> = (0..2).filter(|&i| self.points[i].down).collect();
        order.extend((0..2).filter(|&i| !self.points[i].down && self.points[i].event == 1 && !self.points[i].reported));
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
            0x02 => self.touching() as u8,
            0x03..=0x08 => self.point_reg(0, r - 0x03),
            0x09..=0x0e => {
                let v = self.point_reg(1, r - 0x09);
                // the end of a full report: events become "contact", a lift-up is consumed
                if r == 0x0e { self.report_read(); }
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
        if self.p.ptr > 0x03 && self.p.ptr <= 0x0e { self.report_read(); }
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
}

impl crate::TouchPanel for Ft6336u {
    fn touch(&mut self, id: usize, x: u16, y: u16, down: bool) { Ft6336u::touch(self, id, x, y, down); }
    fn int_low(&self) -> bool { Ft6336u::int_low(self) }
    fn set_reset(&mut self, asserted: bool) { Ft6336u::set_reset(self, asserted); }
    fn touches(&self) -> Vec<(usize, u16, u16)> { self.points.iter().enumerate().filter(|(_, p)| p.down).map(|(i, p)| (i, p.x, p.y)).collect() }
}
