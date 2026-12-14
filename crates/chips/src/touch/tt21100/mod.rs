//! Parade TT21100 capacitive touch controller (I2C 0x24). Reads have no register pointer: every
//! read transaction starts at the beginning of the current report, whose first two bytes are
//! its length, little-endian.
//!
//! From the reference drivers (pinned in the README):
//! - a touch report: length, report ID, 16-bit time stamp, the record count in bits 4:0 of
//!   byte 5, then 10-byte records from byte 7: touch type in bits 2:0 (0 = finger), touch ID in
//!   bits 4:0 of the next byte with event and tip above it, X and Y little-endian, pressure,
//!   major axis, orientation; a length of 14 is a button report (esp-bsp
//!   `esp_lcd_touch_tt21100.c` L158-L266, LovyanGFX `Touch_TT21xxx.inl` L59-L77);
//! - with nothing to report the length reads non-zero with a zero high byte (LovyanGFX's probe,
//!   L31-L37, takes that as "present");
//! - the host may read the length and the report in one transaction (LovyanGFX) or the length
//!   first and the whole report again in a second one (esp-bsp);
//! - power save: a write to the 16-bit register 0x0500 (0x01 0x08 enters, 0x00 0x08 leaves,
//!   esp-bsp L330-L345).
//!
//! Guesses (listed in the README): the empty report is the length 2 alone; a report is used up
//! once a single read transaction has covered all of it, and the next scan (10 ms) brings a new
//! one while a finger is down; a lift is one report with no records; INT is held low while a
//! report waits (LovyanGFX reads only while INT is low); the report ID 0x01; the time stamp
//! counts 100 µs (the button report's comment in esp-bsp says so); power save stops reports.
use super::{Fingers, Irq};
use esp_periph::i2c::I2cDevice;

pub const ADDRESS: u8 = 0x24;
const SCAN_NS: u64 = 10_000_000;
const MAX: usize = 10;

pub struct Tt21100 {
    fingers: Fingers<MAX>,
    /// the report waiting to be read, if any
    pending: Option<Vec<u8>>,
    /// the bytes read in the current transaction
    pos: usize,
    /// bytes written in the current transaction
    written: Vec<u8>,
    irq: Irq,
    next_scan: u64,
    counter: u8,
    pub in_reset: bool,
    pub power_save: bool,
}

impl Default for Tt21100 { fn default() -> Self { Self::new() } }

impl Tt21100 {
    pub fn new() -> Self {
        Tt21100 { fingers: Fingers::default(), pending: None, pos: 0, written: Vec::new(), irq: Irq::default(), next_scan: 0, counter: 0, in_reset: false, power_save: false }
    }
    fn make_report(&mut self) {
        if self.power_save { return; }
        let recs: Vec<(usize, u16, u16)> = self.fingers.touches();
        let len = 7 + 10 * recs.len();
        let ts = (self.irq.now / 100_000) as u16;
        self.counter = self.counter.wrapping_add(1);
        let mut r = vec![len as u8, (len >> 8) as u8, 0x01, ts as u8, (ts >> 8) as u8, recs.len() as u8 & 0x1f, (self.counter & 3) << 6];
        for (id, x, y) in recs {
            // type 0 (finger); ID, event 0, tip 1
            r.extend_from_slice(&[0x00, (id as u8 & 0x1f) | 0x80, x as u8, (x >> 8) as u8, y as u8, (y >> 8) as u8, 0x40, 0x08, 0x00, 0x00]);
        }
        self.pending = Some(r);
        self.irq.hold = true;
    }
    fn current(&self) -> Vec<u8> { self.pending.clone().unwrap_or_else(|| vec![0x02, 0x00]) }

    pub fn touch(&mut self, id: usize, x: u16, y: u16, down: bool) {
        if self.in_reset || !self.fingers.set(id, x, y, down) || !self.fingers.changed { return; }
        self.fingers.changed = false;
        self.make_report();
    }
    pub fn set_reset(&mut self, asserted: bool) {
        if self.in_reset && !asserted { let now = self.irq.now; *self = Tt21100::new(); self.irq.now = now; }
        self.in_reset = asserted;
    }
    pub fn int_low(&self) -> bool { !self.in_reset && self.irq.low() }
    pub fn advance(&mut self, now: u64) {
        self.irq.now = now;
        if now >= self.next_scan {
            self.next_scan = now + SCAN_NS;
            if self.pending.is_none() && self.fingers.any() { self.make_report(); }
        }
    }
}

impl I2cDevice for Tt21100 {
    fn start(&mut self, read: bool) -> bool { self.pos = 0; if !read { self.written.clear(); } !self.in_reset }
    fn write(&mut self, b: u8) -> bool { self.written.push(b); true }
    fn read(&mut self) -> u8 {
        let r = self.current();
        let v = r.get(self.pos).copied().unwrap_or(0);
        self.pos += 1;
        v
    }
    fn stop(&mut self) {
        if let Some(r) = &self.pending {
            if self.pos >= r.len() { self.pending = None; self.irq.hold = false; }
        }
        self.pos = 0;
        if self.written.len() >= 4 && self.written[..2] == [0x05, 0x00] {
            self.power_save = self.written[2] & 1 != 0;
            if self.power_save { self.pending = None; self.irq.hold = false; }
        }
        self.written.clear();
    }
}

impl crate::TouchPanel for Tt21100 {
    fn touch(&mut self, id: usize, x: u16, y: u16, down: bool) { Tt21100::touch(self, id, x, y, down); }
    fn int_low(&self) -> bool { Tt21100::int_low(self) }
    fn set_reset(&mut self, asserted: bool) { Tt21100::set_reset(self, asserted); }
    fn touches(&self) -> Vec<(usize, u16, u16)> { self.fingers.touches() }
    fn advance(&mut self, now_ns: u64) { Tt21100::advance(self, now_ns); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::touch::test_bus::{read_only, write};

    /// esp-bsp read_data L207-L258: the length in one transaction, the report in another
    fn esp_bsp_read(t: &mut Tt21100) -> Vec<(u16, u16)> {
        let l = read_only(t, 2).unwrap();
        let len = u16::from_le_bytes([l[0], l[1]]) as usize;
        if len == 0 || len >= 7 + 5 * 10 { return vec![]; }
        let d = read_only(t, len).unwrap();
        if len < 7 || len == 14 { return vec![]; }
        let n = (d[5] & 0x1f) as usize;
        (0..n).filter(|i| d[7 + i * 10] & 7 == 0).map(|i| { let r = &d[7 + i * 10..]; (u16::from_le_bytes([r[2], r[3]]), u16::from_le_bytes([r[4], r[5]])) }).collect()
    }

    #[test]
    fn esp_bsp_initial_read_and_touches() {
        let mut t = Tt21100::new();
        t.set_reset(true); t.set_reset(false);
        assert_eq!(esp_bsp_read(&mut t), vec![], "the initial read after reset (L113)");
        t.touch(0, 200, 120, true);
        assert!(t.int_low());
        assert_eq!(esp_bsp_read(&mut t), vec![(200, 120)]);
        assert!(!t.int_low(), "read out");
        t.advance(20_000_000);
        assert!(t.int_low(), "the next scan reports the held finger");
        t.touch(1, 30, 40, true);
        assert_eq!(esp_bsp_read(&mut t), vec![(200, 120), (30, 40)]);
        t.touch(0, 0, 0, false); t.touch(1, 0, 0, false);
        assert_eq!(esp_bsp_read(&mut t), vec![], "a report with no records for the lift");
        assert!(!t.int_low());
    }

    #[test]
    fn lovyangfx_probe_and_single_transaction() {
        // Touch_TT21xxx.inl _check_init L31-L37 and getTouchRaw L50-L77
        let mut t = Tt21100::new();
        let p = read_only(&mut t, 2).unwrap();
        assert!(p[0] != 0 && p[1] == 0);
        t.touch(0, 0x1234 & 0x3ff, 0x155, true);
        assert!(t.start(true));
        let len = u16::from_le_bytes([t.read(), t.read()]) as usize - 2;
        let rd: Vec<u8> = (0..len).map(|_| t.read()).collect();
        t.stop();
        assert_eq!(rd[3] & 3, 1);
        let d = &rd[6..];
        assert_eq!((d[0] & 1, d[1] as u16 + ((d[2] as u16) << 8), d[3] as u16 + ((d[4] as u16) << 8)), (0, 0x234, 0x155));
        assert!(!t.int_low());
    }

    #[test]
    fn power_save_stops_reports() {
        let mut t = Tt21100::new();
        assert!(write(&mut t, &[0x05, 0x00, 0x01, 0x08]));
        t.touch(0, 1, 1, true);
        assert!(!t.int_low());
        write(&mut t, &[0x05, 0x00, 0x00, 0x08]);
        t.advance(10_000_000);
        assert!(t.int_low());
    }
}
