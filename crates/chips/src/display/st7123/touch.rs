//! The touch half of Sitronix's ST7123 TDDI (I2C 0x55; the ST7121 answers the same way and tells
//! itself apart by its firmware version): registers by 16-bit, big-endian address, read from
//! where the address phase leaves the pointer.
//!
//! From Sitronix's "ST7123 TDDI Interface Protocol" V01.11 (pinned in the README), §6:
//! - 0000h firmware version; 0001h status, device status in bits 3:0 (0 normal, 1 init) and the
//!   error code in 7:4; 0002h device control (bit 0 reset, bit 1 power down);
//! - 0005h..0008h the X and Y resolution (high bytes in bits 5:0), 0009h the most touches,
//!   000Ch..000Fh the firmware revision;
//! - the reporting table from 0010h: advanced touch info (bit 3 "with coord."), 0012h gestures,
//!   0013h keys, then from 0014h seven bytes a point: valid in bit 7 of X high, X high in bits
//!   5:0, X low, Y high, Y low, area, intensity, reserved;
//! - INT goes low when the table holds new data; with "with coord." set it returns high once the
//!   host has read the last byte of the last supported point (§6.6), otherwise on a read of
//!   0010h..0013h. Only then does the controller "update next data if they're ready": a table the
//!   host has not finished reading is never overwritten, so a scan that falls while INT is low
//!   (a finger lifting while the host reads) is reported once the host has read the table, with
//!   INT falling again.
//!
//! The firmware versions are those xiaozhi's Tab5 code tells the panels apart by (3 the ST7123,
//! 1 the ST7121: `m5stack_tab5.cc` `DetectSt712xPanel`). Guesses (listed in the README): the
//! revision bytes (zero but the last, 1), ten points, a fresh table every 10 ms while a finger is
//! down and one when it lifts, the area and intensity of a touch (8 and 64), and that the chip is
//! ready (status normal) as soon as its reset ends.
use super::{Fingers, Irq, Reg16};
use esp_periph::i2c::I2cDevice;

pub const ADDRESS: u8 = 0x55;
const MAX_TOUCHES: usize = 10;
const TABLE: u16 = 0x0010;
const POINTS: u16 = 0x0014;
const STRIDE: u16 = 7;
const SCAN_NS: u64 = 10_000_000;

/// Which of the two chips: the firmware version register tells them apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub enum Variant { St7123, St7121 }
impl Variant {
    pub fn firmware_version(self) -> u8 { match self { Variant::St7123 => 3, Variant::St7121 => 1 } }
}

#[derive(emu_snap::Snap)]
pub struct St7123 {
    pub variant: Variant,
    pub width: u16,
    pub height: u16,
    fingers: Fingers<MAX_TOUCHES>,
    /// the reporting table as the host reads it, frozen at each scan
    report: [u8; (POINTS - TABLE) as usize + MAX_TOUCHES * STRIDE as usize],
    reg: Reg16,
    irq: Irq,
    next_scan: u64,
    lifted: bool,
    /// a scan has new data for the table, which the host has not yet let the chip put there
    ready: bool,
    pub in_reset: bool,
    pub powered_down: bool,
}

impl St7123 {
    pub fn new(variant: Variant, width: u16, height: u16) -> Self {
        St7123 { variant, width, height, fingers: Fingers::default(), report: [0; (POINTS - TABLE) as usize + MAX_TOUCHES * STRIDE as usize],
                 reg: Reg16::default(), irq: Irq::default(), next_scan: 0, lifted: false, ready: false, in_reset: false, powered_down: false }
    }
    /// The table of the fingers down now; INT falls.
    fn scan(&mut self) {
        self.report = [0; (POINTS - TABLE) as usize + MAX_TOUCHES * STRIDE as usize];
        self.report[0] = 1 << 3; // with coord.
        for (i, f) in self.fingers.down() {
            let p = (POINTS - TABLE) as usize + i * STRIDE as usize;
            self.report[p..p + 6].copy_from_slice(&[0x80 | (f.x >> 8) as u8 & 0x3f, f.x as u8, (f.y >> 8) as u8 & 0x3f, f.y as u8, 8, 64]);
        }
        self.irq.hold = true;
    }
    fn get(&mut self, a: u16) -> u8 {
        let last = POINTS + MAX_TOUCHES as u16 * STRIDE - 1;
        match a {
            0x0000 => self.variant.firmware_version(),
            0x0001 => 0,
            0x0002 => self.powered_down as u8 * 2,
            0x0005 => (self.width >> 8) as u8 & 0x3f,
            0x0006 => self.width as u8,
            0x0007 => (self.height >> 8) as u8 & 0x3f,
            0x0008 => self.height as u8,
            0x0009 => MAX_TOUCHES as u8,
            0x000f => 1,
            TABLE.. if a <= last => {
                if a == last { self.irq.hold = false; }
                self.report[(a - TABLE) as usize]
            }
            _ => 0,
        }
    }
    pub fn touch(&mut self, id: usize, x: u16, y: u16, down: bool) {
        if !self.fingers.set(id, x, y, down) || !self.fingers.changed { return; }
        self.fingers.changed = false;
        if !down { self.lifted = true; }
    }
    pub fn set_reset(&mut self, asserted: bool) {
        if asserted { self.irq.clear(); self.powered_down = false; self.ready = false; self.report = [0; (POINTS - TABLE) as usize + MAX_TOUCHES * STRIDE as usize]; }
        self.in_reset = asserted;
    }
    pub fn int_low(&self) -> bool { !self.in_reset && self.irq.low() }
    pub fn advance(&mut self, now: u64) {
        self.irq.now = now;
        if self.in_reset || self.powered_down { return; }
        if now >= self.next_scan {
            self.next_scan = now + SCAN_NS;
            if self.fingers.any() || self.lifted { self.ready = true; }
        }
        // the table changes only once the host has read the last one (INT high again)
        if self.ready && !self.irq.hold { self.ready = false; self.lifted = false; self.scan();}
    }
}

impl I2cDevice for St7123 {
    fn start(&mut self, read: bool) -> bool { self.reg.start(read); !self.in_reset }
    fn write(&mut self, b: u8) -> bool {
        if let Some(r) = self.reg.write(b) {
            // device control: bit 0 resets the controller, bit 1 powers it down
            if r == 0x0002 { self.powered_down = b & 2 != 0; if b & 1 != 0 { self.set_reset(true); self.set_reset(false); } }
        }
        true
    }
    fn read(&mut self) -> u8 { let a = self.reg.next(); self.get(a) }
}

impl crate::TouchPanel for St7123 {
    fn touch(&mut self, id: usize, x: u16, y: u16, down: bool) { St7123::touch(self, id, x, y, down); }
    fn int_low(&self) -> bool { St7123::int_low(self) }
    fn set_reset(&mut self, asserted: bool) { St7123::set_reset(self, asserted); }
    fn touches(&self) -> Vec<(usize, u16, u16)> { self.fingers.touches() }
    fn advance(&mut self, now_ns: u64) { St7123::advance(self, now_ns); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::touch::test_bus::read;

    /// esp-iot-solution's `read_fw_info` and `read_data`, ESPHome's status poll, xiaozhi's probe
    #[test]
    fn drivers_read_the_version_the_resolution_and_a_touch() {
        let mut t = St7123::new(Variant::St7123, 720, 1280);
        assert_eq!(read(&mut t, &[0x00, 0x00], 1).unwrap(), [3]);
        assert_eq!(read(&mut t, &[0x00, 0x01], 1).unwrap()[0] & 0x0f, 0);
        assert_eq!(read(&mut t, &[0x00, 0x05], 5).unwrap(), [0x02, 0xd0, 0x05, 0x00, 10]);
        t.touch(0, 300, 1000, true);
        t.advance(1);
        assert!(t.int_low());
        assert_eq!(read(&mut t, &[0x00, 0x10], 1).unwrap()[0] & 0x08, 0x08);
        let p = read(&mut t, &[0x00, 0x14], 70).unwrap();
        assert_eq!((p[0] & 0x80, ((p[0] as u16 & 0x3f) << 8) | p[1] as u16, ((p[2] as u16 & 0x3f) << 8) | p[3] as u16), (0x80, 300, 1000));
        assert_eq!(p[7] & 0x80, 0);
        // the last byte of the last point read: INT returns high
        assert!(!t.int_low());
        t.touch(0, 0, 0, false);
        t.advance(SCAN_NS + 1);
        assert!(t.int_low());
        assert_eq!(read(&mut t, &[0x00, 0x14], 70).unwrap()[0] & 0x80, 0);
        assert_eq!(St7123::new(Variant::St7121, 720, 1280).get(0), 1);
    }

    /// The finger lifts while the host is still reading the last table (INT low): the chip keeps
    /// that table whole, and reports the lift once the host has read it, INT falling again.
    #[test]
    fn a_lift_during_a_read_is_reported_after_it() {
        let mut t = St7123::new(Variant::St7123, 720, 1280);
        t.touch(0, 300, 1000, true);
        t.advance(1);
        assert!(t.int_low());
        assert_eq!(read(&mut t, &[0x00, 0x10], 8).unwrap()[4] & 0x80, 0x80, "the host reads the first point");
        t.touch(0, 0, 0, false);
        t.advance(SCAN_NS + 1);
        assert_eq!(read(&mut t, &[0x00, 0x18], 66).unwrap()[0], 8, "the rest of the same table");
        assert!(!t.int_low(), "read to the end: INT high");
        t.advance(SCAN_NS + 2);
        assert!(t.int_low(), "the lift, reported now");
        assert_eq!(read(&mut t, &[0x00, 0x10], 74).unwrap()[4] & 0x80, 0);
        assert!(!t.int_low());
        t.advance(3 * SCAN_NS);
        assert!(!t.int_low(), "no finger, nothing more");
    }
}
