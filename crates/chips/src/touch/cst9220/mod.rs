//! Hynitron's HYN-series touch controllers with 16-bit register addresses and a command page
//! (I2C 0x5A): CST9220 and CST9217 (two fingers), CST226SE and CST328 (five fingers), one model
//! with a `Variant` for the chip type.
//!
//! From the reference drivers (pinned in the README):
//! - a write of a 16-bit address alone is a command: 0xD101 debug-info mode, 0xD105 sleep,
//!   0xD109 normal mode, 0xD11E the protocol probe; after one, register 0x0002 reads the
//!   command's low byte in its second byte (SensorLib `TouchDrvCST92xx.cpp` `setMode`
//!   L389-L520, esp-iot-solution `esp_lcd_touch_cst9220.c` L22-L45, L518-L569);
//! - identity, readable in debug-info mode: 0xD1FC check code (little-endian, 0xCACA in the
//!   upper half), 0xD1F8 resolution (X, Y little-endian), 0xD204 project ID then chip type,
//!   0xD208 firmware version (not 0xA5A5A5A5) and checksum, 0xD224 a copy of the chip type's
//!   high byte and the 0xCACA marker, 0xD228 the image check code (SensorLib `getAttribute`
//!   L302-L385, `TouchDrvCST226.cpp` `initImpl`, esp-iot-solution `cst9220_read_identity`
//!   L572-L648, LovyanGFX `Touch_CST9217::_check_init`);
//! - the report at 0xD000: point 0 in bytes 0-4 (ID << 4 | status, X >> 4, Y >> 4, the low
//!   nibbles of X and Y, pressure), the point count in byte 5, 0xAB in byte 6, further points
//!   5 bytes each from byte 7; status 6 is "pressed". A lift keeps the coordinates and the count
//!   and clears the status (esp-iot-solution L314-L327); the host acknowledges a report by
//!   writing 0xAB to 0xD000 (SensorLib L55-L61, LovyanGFX `_ack_read`). The CST226SE driver
//!   reads the same report after the one-byte address 0x00 and acknowledges with the bytes
//!   0x00 0xAB (SensorLib `TouchDrvCST226.cpp` L49-L83).
//!
//! Guesses (listed in the README): the identity values other than the chip type, the project
//! ID 0x6854 (esp-iot-solution's "HYN212" protocol, which acknowledges every report), the
//! pressure value (kept below 0x10: SensorLib's CST92xx driver takes the upper nibble of byte 4
//! for a gesture), the CST226SE's release report (count byte 0x80, which SensorLib skips), a
//! report that reads zeros once a release was acknowledged, one 1 ms INT pulse per 10 ms scan
//! while touched and one at the lift, identity registers readable in every mode, and that a
//! sleeping chip does not acknowledge its address until reset (LovyanGFX: "deep sleep ends only
//! with a reset pulse").
use super::{Fingers, Irq, Reg16};
use esp_periph::i2c::I2cDevice;

#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub enum Variant { Cst9220, Cst9217, Cst226se, Cst328 }
impl Variant {
    pub fn chip_type(self) -> u16 { match self { Variant::Cst9220 => 0x9220, Variant::Cst9217 => 0x9217, Variant::Cst226se => 0x00a8, Variant::Cst328 => 0x0048 } }
    pub fn max_points(self) -> usize { match self { Variant::Cst9220 | Variant::Cst9217 => 2, _ => 5 } }
    fn five(self) -> bool { self.max_points() == 5 }
}

pub const ADDRESS: u8 = 0x5a;
const REPORT: u16 = 0xd000;
const ACK: u8 = 0xab;
const PROJECT_ID: u16 = 0x6854;
const PRESSED: u8 = 0x06;
const PRESSURE: u8 = 0x06;
const SCAN_NS: u64 = 10_000_000;
const PULSE_NS: u64 = 1_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
enum Report { Idle, Touch, Released }

#[derive(emu_snap::Snap)]
pub struct Hynitron {
    pub variant: Variant,
    pub width: u16,
    pub height: u16,
    p: Reg16,
    /// data bytes written in this write transaction
    data: usize,
    reading: bool,
    /// the low byte of the last command, read back at 0x0002
    pub mode: u8,
    fingers: Fingers<5>,
    /// the fingers of the last report, for the release record
    shown: Vec<(usize, u16, u16)>,
    report: Report,
    /// the host has read it: an acknowledgment of the report before it does not clear it
    seen: bool,
    /// the report as the read under way found it: one made meanwhile does not get into it
    latched: Vec<u8>,
    irq: Irq,
    next_scan: u64,
    pub in_reset: bool,
    pub asleep: bool,
}

impl Hynitron {
    pub fn new(variant: Variant, width: u16, height: u16) -> Self {
        Hynitron { variant, width, height, p: Reg16::default(), data: 0, reading: false, mode: 0x09, fingers: Fingers::default(), shown: Vec::new(),
                   report: Report::Idle, seen: false, latched: Vec::new(), irq: Irq::default(), next_scan: 0, in_reset: false, asleep: false }
    }
    fn restart(&mut self) {
        let now = self.irq.now;
        *self = Hynitron { irq: Irq { now, ..Irq::default() }, ..Hynitron::new(self.variant, self.width, self.height) };
    }

    pub fn touch(&mut self, id: usize, x: u16, y: u16, down: bool) {
        if self.in_reset || self.asleep || id >= self.variant.max_points() { return; }
        self.fingers.set(id, x.min(self.width.saturating_sub(1)), y.min(self.height.saturating_sub(1)), down);
        if !self.fingers.changed { return; }
        self.fingers.changed = false;
        self.seen = false;
        if self.fingers.any() { self.report = Report::Touch; self.shown = self.fingers.touches(); }
        else if self.report == Report::Touch { self.report = Report::Released; }
        self.irq.pulse(PULSE_NS);
    }
    pub fn set_reset(&mut self, asserted: bool) {
        if self.in_reset && !asserted { self.restart(); }
        self.in_reset = asserted;
    }
    pub fn int_low(&self) -> bool { !self.in_reset && !self.asleep && self.irq.low() }
    pub fn advance(&mut self, now: u64) {
        self.irq.now = now;
        if now >= self.next_scan {
            self.next_scan = now + SCAN_NS;
            if self.fingers.any() && !self.asleep { self.irq.pulse(PULSE_NS); }
        }
    }

    fn report_bytes(&self) -> Vec<u8> {
        let mut r = vec![0u8; 7 + 5 * (self.variant.max_points() - 1)];
        if self.report == Report::Idle { return r; }
        let released = self.report == Report::Released;
        for (k, &(id, x, y)) in self.shown.iter().enumerate() {
            let o = if k == 0 { 0 } else { 7 + 5 * (k - 1) };
            let status = if released { 0 } else { PRESSED };
            r[o] = (id as u8) << 4 | status;
            r[o + 1] = (x >> 4) as u8;
            r[o + 2] = (y >> 4) as u8;
            r[o + 3] = ((x & 0x0f) << 4) as u8 | (y & 0x0f) as u8;
            r[o + 4] = PRESSURE;
        }
        r[5] = if released && self.variant.five() { 0x80 } else { self.shown.len() as u8 };
        r[6] = ACK;
        r
    }
    fn info(&self, r: u16) -> u8 {
        let le16 = |v: u16, i: u16| (v >> (8 * i)) as u8;
        let chip = self.variant.chip_type();
        match r {
            0x0002..=0x0003 => [0x00, self.mode][(r - 2) as usize],
            0xd1f8..=0xd1fb => { let (v, i) = if r < 0xd1fa { (self.width, r - 0xd1f8) } else { (self.height, r - 0xd1fa) }; le16(v, i) }
            0xd1fc..=0xd1ff => [0x00, 0x00, 0xca, 0xca][(r - 0xd1fc) as usize],
            0xd204..=0xd207 => { let i = r - 0xd204; if i < 2 { le16(PROJECT_ID, i) } else { le16(chip, i - 2) } }
            0xd208..=0xd20f => [0x00, 0x00, 0x01, 0x00, 0x5a, 0x5a, 0x00, 0x00][(r - 0xd208) as usize],
            0xd224..=0xd227 => [chip as u8, (chip >> 8) as u8, 0xca, 0xca][(r - 0xd224) as usize],
            0xd228..=0xd22b => [0x5a, 0x5a, 0x00, 0x00][(r - 0xd228) as usize],
            _ => 0,
        }
    }
    fn acknowledge(&mut self) { if self.report == Report::Released && self.seen { self.report = Report::Idle; self.shown.clear(); } }
    fn command(&mut self, cmd: u16) {
        match cmd {
            0x00ab => self.acknowledge(),     // the CST226SE driver's acknowledge: 0x00 0xAB
            0xd105 => { self.mode = 0x05; self.asleep = true; }
            0xd100..=0xd1ff => self.mode = cmd as u8,
            _ => {}
        }
    }
}

impl I2cDevice for Hynitron {
    fn start(&mut self, read: bool) -> bool {
        if self.in_reset || self.asleep { return false; }
        self.reading = read;
        if read { self.latched = self.report_bytes(); }
        if !read { self.p.start(false); self.data = 0; }
        true
    }
    fn write(&mut self, b: u8) -> bool {
        if let Some(r) = self.p.write(b) {
            self.data += 1;
            if r == REPORT && b == ACK { self.acknowledge(); }
        }
        true
    }
    fn read(&mut self) -> u8 {
        // the CST226SE drivers address the report with one byte: 0x00 for all of it (SensorLib),
        // or each byte by its offset (LilyGO's factory test reads 0x05, 0x01, 0x03, ... one by one)
        let one_byte = self.p.address_bytes() == 1;
        let r = self.p.next();
        let rep = if one_byte { Some((r >> 8) + (r & 0xff)) } else if (REPORT..REPORT + 0x40).contains(&r) { Some(r - REPORT) } else { None };
        match rep {
            Some(i) => { if self.latched == self.report_bytes() { self.seen = true; } self.latched.get(i as usize).copied().unwrap_or(0) }
            None => self.info(r),
        }
    }
    fn stop(&mut self) {
        // a write of an address alone, not followed by a read, is a command
        if !self.reading && self.p.address_bytes() == 2 && self.data == 0 { self.command(self.p.ptr); }
    }
}

impl crate::TouchPanel for Hynitron {
    fn touch(&mut self, id: usize, x: u16, y: u16, down: bool) { Hynitron::touch(self, id, x, y, down); }
    fn int_low(&self) -> bool { Hynitron::int_low(self) }
    fn set_reset(&mut self, asserted: bool) { Hynitron::set_reset(self, asserted); }
    fn touches(&self) -> Vec<(usize, u16, u16)> { self.fingers.touches() }
    fn advance(&mut self, now_ns: u64) { Hynitron::advance(self, now_ns); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::touch::test_bus::{read, read_only, write};
    fn rd(t: &mut Hynitron, r: u16, n: usize) -> Vec<u8> { read(t, &r.to_be_bytes(), n).unwrap() }
    fn cmd(t: &mut Hynitron, c: u16) -> bool { write(t, &c.to_be_bytes()) }
    fn le16(b: &[u8]) -> u16 { u16::from_le_bytes([b[0], b[1]]) }
    fn le32(b: &[u8]) -> u32 { u32::from_le_bytes([b[0], b[1], b[2], b[3]]) }

    #[test]
    fn esp_iot_solution_cst9220_identity_and_reports() {
        let mut t = Hynitron::new(Variant::Cst9220, 466, 466);
        t.set_reset(true); t.set_reset(false);
        // cst9220_probe_command_mode L547-L562: D11E, then 0x0002 reads 0x1E in its second byte
        assert!(cmd(&mut t, 0xd11e));
        assert_eq!(rd(&mut t, 0x0002, 2)[1], 0x1e);
        // read_identity L572-L640: normal mode, debug-info page, the image check code
        assert!(cmd(&mut t, 0xd109) && cmd(&mut t, 0xd101));
        let part = rd(&mut t, 0xd204, 8);
        let chip = rd(&mut t, 0xd224, 4);
        assert!(part[3] == chip[1] && le16(&chip[2..]) == 0xcaca);
        let res = rd(&mut t, 0xd1f8, 4);
        assert_eq!((le16(&res), le16(&res[2..])), (466, 466));
        let id = rd(&mut t, 0xd204, 4);
        assert_eq!(le16(&id[2..]), 0x9220);
        assert_eq!(le16(&id), 0x6854, "HYN212 protocol: reports are acknowledged");
        // cst9220_read_report L660-L711: write the address, stop, read; acknowledge
        assert!(cmd(&mut t, 0xd000));
        assert!(read_only(&mut t, 15).unwrap()[..7].iter().all(|&b| b == 0), "an empty header: no touch");
        t.touch(1, 300, 77, true);
        cmd(&mut t, 0xd000);
        let r = read_only(&mut t, 15).unwrap();
        write(&mut t, &[0xd0, 0x00, 0xab]);
        assert_eq!((r[6], r[5] & 0x7f), (0xab, 1));
        assert_eq!(((r[0] & 0x0f) >> 1, r[0] >> 4), (3, 1), "pressed, track 1");
        assert_eq!(((r[1] as u16) << 4 | (r[3] >> 4) as u16, (r[2] as u16) << 4 | (r[3] & 0x0f) as u16), (300, 77));
        t.touch(1, 0, 0, false);
        cmd(&mut t, 0xd000);
        let r = read_only(&mut t, 15).unwrap();
        assert_eq!((r[5], r[0] & 0x0f, r[1]), (1, 0, (300 >> 4) as u8), "a lift keeps count and position, clears the status");
        write(&mut t, &[0xd0, 0x00, 0xab]);
        cmd(&mut t, 0xd000);
        assert_eq!(read_only(&mut t, 15).unwrap()[0], 0, "after the acknowledge: empty");
    }

    #[test]
    fn sensorlib_cst92xx_attributes_and_two_fingers() {
        // TouchDrvCST92xx.cpp getAttribute L302-L385 (D101, D1FC, D1F8, D204, D208)
        let mut t = Hynitron::new(Variant::Cst9217, 466, 466);
        write(&mut t, &[0xd1, 0x01]);
        assert_eq!(le32(&rd(&mut t, 0xd1fc, 4)) & 0xffff_0000, 0xcaca_0000);
        let id = rd(&mut t, 0xd204, 4);
        assert_eq!(((id[3] as u16) << 8) | id[2] as u16, 0x9217);
        assert_ne!(le32(&rd(&mut t, 0xd208, 8)), 0xa5a5_a5a5);
        // getTouchPoints L38-L102
        t.touch(0, 10, 20, true); t.touch(1, 400, 300, true);
        let b = rd(&mut t, REPORT, 2 * 5 + 5);
        write(&mut t, &[0xd0, 0x00, 0xab]);
        assert!(!(b[0] == 0xab || b[6] != 0xab || b[0] == 0) && b[4] & 0xf0 == 0);
        assert_eq!(b[5] & 0x7f, 2);
        for (i, want) in [(0usize, (0u8, 10u16, 20u16)), (1, (1, 400, 300))] {
            let p = &b[i * 5 + if i == 0 { 0 } else { 2 }..];
            assert_eq!(p[0] & 0x0f, 0x06);
            assert_eq!((p[0] >> 4, (p[1] as u16) << 4 | (p[3] >> 4) as u16, (p[2] as u16) << 4 | (p[3] & 0x0f) as u16), want);
        }
        // setMode L389-L520: D11E twice, 0x0002, the mode command, 0x0002 again
        cmd(&mut t, 0xd11e); cmd(&mut t, 0xd11e);
        assert_eq!(rd(&mut t, 0x0002, 4)[1], 0x1e);
        cmd(&mut t, 0xd10d);
        assert_eq!(rd(&mut t, 0x0002, 2)[1], 0x0d);
        // LovyanGFX sleep: D101, D105; only a reset brings it back
        cmd(&mut t, 0xd105);
        assert!(read(&mut t, &[0xd0, 0x00], 1).is_none());
        t.set_reset(true); t.set_reset(false);
        assert_eq!(rd(&mut t, 0xd204, 4)[3], 0x92);
    }

    /// The lift comes between the host's read and its acknowledgment: it stays to be read.
    #[test]
    fn a_lift_between_a_read_and_its_acknowledgment_is_reported() {
        let mut t = Hynitron::new(Variant::Cst9217, 466, 466);
        t.touch(0, 100, 130, true);
        assert_eq!(read(&mut t, &[0xd0, 0x00], 7).unwrap()[0] & 0x0f, PRESSED);
        t.touch(0, 100, 130, false);
        assert!(write(&mut t, &[0xd0, 0x00, ACK]));
        let r = read(&mut t, &[0xd0, 0x00], 7).unwrap();
        assert_eq!((r[0] & 0x0f, r[6]), (0, ACK), "the release record");
        assert!(write(&mut t, &[0xd0, 0x00, ACK]));
        assert_ne!(read(&mut t, &[0xd0, 0x00], 7).unwrap()[6], ACK, "then nothing");
    }

    #[test]
    fn sensorlib_cst226se_one_byte_report_address() {
        // TouchDrvCST226.cpp initImpl: D101, D1FC, D1F8, D204 (chip type 0xA8), D208, then D109;
        // getTouchPoints reads 28 bytes after the single address byte 0x00 (L49-L83)
        let mut t = Hynitron::new(Variant::Cst226se, 222, 480);
        write(&mut t, &[0xd1, 0x01]);
        assert_eq!(&rd(&mut t, 0xd1fc, 4)[2..], [0xca, 0xca]);
        let id = rd(&mut t, 0xd204, 4);
        assert_eq!(((id[3] as u16) << 8) | id[2] as u16, 0xa8);
        write(&mut t, &[0xd1, 0x09]);
        for i in 0..3 { t.touch(i, 20 + 50 * i as u16, 400 - 30 * i as u16, true); }
        let b = read(&mut t, &[0x00], 28).unwrap();
        assert!(b[6] == 0xab && b[0] != 0xab && b[0] != 0 && b[5] != 0x80);
        let n = (b[5] & 0x7f) as usize;
        assert_eq!(n, 3);
        let mut index = 0;
        for i in 0..n {
            let x = (b[index + 1] as u16) << 4 | ((b[index + 3] >> 4) & 0x0f) as u16;
            let y = (b[index + 2] as u16) << 4 | (b[index + 3] & 0x0f) as u16;
            assert_eq!(((b[index] & 0xf0) >> 4, x, y), (i as u8, 20 + 50 * i as u16, 400 - 30 * i as u16));
            index = if i == 0 { index + 7 } else { index + 5 };
        }
        for i in 0..3 { t.touch(i, 0, 0, false); }
        assert_eq!(read(&mut t, &[0x00], 28).unwrap()[5], 0x80, "the release report SensorLib skips");
        write(&mut t, &[0x00, 0xab]);
        assert_eq!(read(&mut t, &[0x00], 28).unwrap()[0], 0);
    }

    /// A one-byte address selects the byte of the report at that offset.
    #[test]
    fn a_one_byte_address_reads_the_report_byte_at_that_offset() {
        let mut t = Hynitron::new(Variant::Cst226se, 222, 480);
        t.touch(0, 60, 380, true);
        let whole = read(&mut t, &[0x00], 7).unwrap();
        for k in [5u8, 1, 3, 2] { assert_eq!(read(&mut t, &[k], 1).unwrap()[0], whole[k as usize], "byte {k}"); }
        assert_eq!(whole[5], 1);
    }
}
