//! Hynitron CST3530 capacitive touch controller (I2C 0x1A), driven by 32-bit command words.
//!
//! From the reference drivers (pinned in the README):
//! - 0xD0070000 selects the touch report: a 16-bit little-endian checksum (0x55 plus the sum
//!   of the records), 0xFF, the key count << 4 | finger count, then 5-byte records from byte 4:
//!   X low, Y low, pressure, Y high << 4 | X high, event << 4 | ID (SensorLib
//!   `TouchDrvCST3530.cpp` `getTouchPoints` L37-L85, LovyanGFX `Touch_CSTxxx.inl`
//!   `Touch_CST3530::getTouchRaw` L92-L128). LovyanGFX reads the first 9 bytes and the rest in a
//!   second read transaction without a new command, so a read continues where the last ended;
//! - 0xD00002AB clears the report (both drivers write it after every read), 0xD00022AB sleeps;
//! - 0xD0030000 selects the information block: 0xCA 0xCA in bytes 2-3, X and Y resolution
//!   little-endian at 28 and 30 (SensorLib `initImpl` L113-L130);
//! - LovyanGFX starts it with 0xD0000400 (twice), 0xD0000000, 0xD0000C00, 0xD0000100.
//!
//! Guesses (listed in the README): the event code of a pressed finger (2; SensorLib only takes
//! non-zero events, LovyanGFX needs a non-zero event in the first record), a lift reported once
//! as a record with event 0, the report reading zeros after a clear until the next scan
//! (10 ms) while touched, a 1 ms INT pulse per report, the first bytes of the information
//! block, the pressure value, and a sleeping chip not acknowledging until reset. Bad frames
//! (which xiaozhi's CoreP4X board has to discard) are not produced.
use super::{Fingers, Irq};
use esp_periph::i2c::I2cDevice;

pub const ADDRESS: u8 = 0x1a;
/// The address the CST3530 on Waveshare's boards answers at: their ESP-IDF component's
/// `ESP_LCD_TOUCH_IO_I2C_CST3530_ADDRESS` (`waveshare/esp_lcd_touch_cst3530` v0.0.2 and v1.0.0,
/// `include/esp_lcd_touch_cst3530.h` L42), which Waveshare's factory firmware and xiaozhi both
/// address. Which of the two addresses a chip takes is its firmware's choice, not a pin.
pub const ADDRESS_ALT: u8 = 0x58;
const SCAN_NS: u64 = 10_000_000;
const PULSE_NS: u64 = 1_000_000;
const PRESSED: u8 = 2;

#[derive(emu_snap::Snap)]
pub struct Cst3530 {
    pub width: u16,
    pub height: u16,
    fingers: Fingers<5>,
    /// the report as the next read gives it: current fingers, or a lift, or nothing
    report: Option<Vec<(usize, u16, u16, u8)>>,
    /// the host asked for it: only then does its acknowledgment clear it
    seen: bool,
    cmd: u32,
    nwritten: u8,
    /// the selected block as the command found it, and the position in it; reads continue across
    /// transactions, and a report made meanwhile does not get into the one being read
    block: Vec<u8>,
    pos: usize,
    irq: Irq,
    next_scan: u64,
    pub in_reset: bool,
    pub asleep: bool,
}

impl Cst3530 {
    pub fn new(width: u16, height: u16) -> Self {
        Cst3530 { width, height, fingers: Fingers::default(), report: None, seen: false, cmd: 0, nwritten: 0, block: Vec::new(), pos: 0, irq: Irq::default(), next_scan: 0, in_reset: false, asleep: false }
    }
    fn snapshot(&mut self) {
        self.report = Some(self.fingers.touches().into_iter().map(|(i, x, y)| (i, x, y, PRESSED)).collect());
        self.seen = false;
        self.irq.pulse(PULSE_NS);
    }
    fn block(&self) -> Vec<u8> {
        match self.cmd {
            0xd007_0000 => {
                let recs = self.report.clone().unwrap_or_default();
                if recs.is_empty() && self.report.is_none() { return vec![0; 32]; }
                let mut r = vec![0, 0, 0xff, recs.len() as u8 & 0x0f];
                for (id, x, y, ev) in &recs {
                    r.extend_from_slice(&[*x as u8, *y as u8, 0x30, ((y >> 8) as u8 & 0x0f) << 4 | ((x >> 8) as u8 & 0x0f), ev << 4 | (*id as u8 & 0x0f)]);
                }
                let sum = r[4..].iter().fold(0x55u16, |a, &b| a.wrapping_add(b as u16));
                r[0] = sum as u8; r[1] = (sum >> 8) as u8;
                r
            }
            0xd003_0000 => {
                let mut r = vec![0u8; 50];
                r[2] = 0xca; r[3] = 0xca;
                r[28..30].copy_from_slice(&self.width.to_le_bytes());
                r[30..32].copy_from_slice(&self.height.to_le_bytes());
                r
            }
            _ => Vec::new(),
        }
    }
    fn command(&mut self, c: u32) {
        match c {
            0xd000_02ab => {
                // clear: a lift is gone, held fingers come back with the next scan; a report made
                // since the host read the last one waits for its own reading
                if self.seen { self.report = None; }
            }
            0xd000_22ab => self.asleep = true,
            _ => {}
        }
    }

    pub fn touch(&mut self, id: usize, x: u16, y: u16, down: bool) {
        if self.in_reset || self.asleep || !self.fingers.set(id, x, y, down) || !self.fingers.changed { return; }
        self.fingers.changed = false;
        if down { self.snapshot(); }
        else {
            let mut recs: Vec<(usize, u16, u16, u8)> = self.fingers.touches().into_iter().map(|(i, x, y)| (i, x, y, PRESSED)).collect();
            let f = self.fingers.f[id];
            recs.push((id, f.x, f.y, 0));
            self.report = Some(recs);
            self.seen = false;
            self.irq.pulse(PULSE_NS);
        }
    }
    pub fn set_reset(&mut self, asserted: bool) {
        if self.in_reset && !asserted { let now = self.irq.now; *self = Cst3530::new(self.width, self.height); self.irq.now = now; }
        self.in_reset = asserted;
    }
    pub fn int_low(&self) -> bool { !self.in_reset && !self.asleep && self.irq.low() }
    pub fn advance(&mut self, now: u64) {
        self.irq.now = now;
        if now >= self.next_scan {
            self.next_scan = now + SCAN_NS;
            if self.fingers.any() && !self.asleep && !self.in_reset { self.snapshot(); }
        }
    }
}

impl I2cDevice for Cst3530 {
    fn start(&mut self, read: bool) -> bool {
        if !read { self.nwritten = 0; }
        !self.in_reset && !self.asleep
    }
    fn write(&mut self, b: u8) -> bool {
        if self.nwritten == 0 { self.cmd = 0; }
        if self.nwritten < 4 { self.cmd = self.cmd << 8 | b as u32; }
        self.nwritten = self.nwritten.saturating_add(1);
        if self.nwritten == 4 {
            let c = self.cmd;
            self.command(c);
            (self.block, self.pos) = (self.block(), 0);
            if c == 0xd007_0000 { self.seen = true; }
        }
        true
    }
    fn read(&mut self) -> u8 { let v = self.block.get(self.pos).copied().unwrap_or(0); self.pos += 1; v }
}

impl crate::TouchPanel for Cst3530 {
    fn touch(&mut self, id: usize, x: u16, y: u16, down: bool) { Cst3530::touch(self, id, x, y, down); }
    fn int_low(&self) -> bool { Cst3530::int_low(self) }
    fn set_reset(&mut self, asserted: bool) { Cst3530::set_reset(self, asserted); }
    fn touches(&self) -> Vec<(usize, u16, u16)> { self.fingers.touches() }
    fn advance(&mut self, now_ns: u64) { Cst3530::advance(self, now_ns); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::touch::test_bus::{read, read_only, write};
    const CLEAR: [u8; 4] = [0xd0, 0x00, 0x02, 0xab];

    /// SensorLib getTouchPoints L37-L85: read 32 bytes after the read command, check, clear
    fn sensorlib(t: &mut Cst3530) -> Vec<(u8, u16, u16)> {
        let b = read(t, &[0xd0, 0x07, 0x00, 0x00], 32).unwrap();
        write(t, &CLEAR);
        if b[2] != 0xff { return vec![]; }
        let (n, keys) = ((b[3] & 0x0f) as usize, ((b[3] & 0xf0) >> 4) as usize);
        let mut v = vec![];
        for i in 0..n {
            let idx = (keys + i) * 5;
            let (id, ev) = (b[idx + 8] & 0x0f, b[idx + 8] >> 4);
            let x = b[idx + 4] as u16 + ((b[idx + 7] as u16 & 0x0f) << 8);
            let y = b[idx + 5] as u16 + ((b[idx + 7] as u16 & 0xf0) << 4);
            let sum = b[4..4 + (keys + n) * 5].iter().fold(0x55u16, |a, &c| a.wrapping_add(c as u16));
            assert_eq!(sum, u16::from_le_bytes([b[0], b[1]]), "checksum");
            if ev != 0 { v.push((id, x, y)); }
        }
        v
    }

    #[test]
    fn sensorlib_info_and_reports() {
        let mut t = Cst3530::new(1280, 720);
        // initImpl L113-L130
        let i = read(&mut t, &[0xd0, 0x03, 0x00, 0x00], 50).unwrap();
        assert_eq!((i[2], i[3]), (0xca, 0xca));
        assert_eq!((u16::from_le_bytes([i[28], i[29]]), u16::from_le_bytes([i[30], i[31]])), (1280, 720));
        assert_eq!(sensorlib(&mut t), vec![]);
        t.touch(0, 1000, 700, true); t.touch(2, 0x123, 0x2bc, true);
        assert_eq!(sensorlib(&mut t), vec![(0, 1000, 700), (2, 0x123, 0x2bc)]);
        assert_eq!(sensorlib(&mut t), vec![], "cleared, no new scan yet");
        t.advance(10_000_000);
        assert_eq!(sensorlib(&mut t).len(), 2, "the next scan");
        t.touch(0, 0, 0, false);
        assert_eq!(sensorlib(&mut t), vec![(2, 0x123, 0x2bc)], "the lifted finger has event 0");
    }

    /// The finger leaves after the host read the report and before it acknowledged it: the
    /// acknowledgment is of what it read, and the lift has a pulse of its own.
    #[test]
    fn a_lift_between_a_read_and_its_acknowledgment_is_reported() {
        let mut t = Cst3530::new(1280, 720);
        t.touch(0, 100, 130, true);
        assert!(t.int_low());
        assert_eq!(read(&mut t, &[0xd0, 0x07, 0x00, 0x00], 9).unwrap()[3], 1);
        t.touch(0, 100, 130, false);
        write(&mut t, &CLEAR);
        let mut edges = 0;
        let mut low = t.int_low();
        for ms in 1..10 { t.advance(ms * 1_000_000); edges += (t.int_low() && !low) as u32; low = t.int_low(); }
        assert_eq!(edges, 1, "a falling edge for the lift");
        let r = read(&mut t, &[0xd0, 0x07, 0x00, 0x00], 9).unwrap();
        assert_eq!((r[3], r[8] >> 4), (1, 0), "one record, event 0");
        write(&mut t, &CLEAR);
        assert_eq!(read(&mut t, &[0xd0, 0x07, 0x00, 0x00], 9).unwrap()[3], 0);
        // and one that comes in the middle of a read is not in what is read, nor cleared with it
        t.touch(0, 5, 6, true);
        read(&mut t, &[0xd0, 0x07, 0x00, 0x00], 9);
        write(&mut t, &CLEAR);
        assert!(write(&mut t, &[0xd0, 0x07, 0x00, 0x00]));
        assert_eq!(read_only(&mut t, 2).unwrap(), [0, 0]);
        t.touch(0, 5, 6, false);
        assert_eq!(read_only(&mut t, 7).unwrap(), [0; 7]);
        write(&mut t, &CLEAR);
        assert_eq!(read(&mut t, &[0xd0, 0x07, 0x00, 0x00], 9).unwrap()[3], 1);
    }

    #[test]
    fn lovyangfx_init_and_split_read() {
        // Touch_CST3530::_check_init L57-L70 and getTouchRaw L92-L128
        let mut t = Cst3530::new(720, 1280);
        for c in [[0xd0u8, 0x00, 0x04, 0x00], [0xd0, 0x00, 0x04, 0x00], [0xd0, 0x00, 0x00, 0x00], [0xd0, 0x00, 0x0c, 0x00], [0xd0, 0x00, 0x01, 0x00]] { assert!(write(&mut t, &c)); }
        t.touch(0, 5, 6, true); t.touch(1, 7, 8, true);
        let mut d = read(&mut t, &[0xd0, 0x07, 0x00, 0x00], 9).unwrap();
        let total = ((d[3] >> 4) + (d[3] & 0x0f)) as usize;
        d.extend(read_only(&mut t, (total - 1) * 5).unwrap());
        write(&mut t, &CLEAR);
        assert!(d[3] & 0x0f == 2 && d[8] >> 4 != 0);
        for i in 0..2 {
            let idx = i * 5;
            assert_eq!((d[idx + 4] as u16 | (d[idx + 7] as u16 & 0x0f) << 8, d[idx + 5] as u16 | (d[idx + 7] as u16 & 0xf0) << 4), (5 + 2 * i as u16, 6 + 2 * i as u16));
        }
        // SensorLib sleep L95-L101
        write(&mut t, &[0xd0, 0x00, 0x04, 0x00]); write(&mut t, &[0xd0, 0x00, 0x22, 0xab]);
        assert!(read(&mut t, &[0xd0, 0x07, 0x00, 0x00], 9).is_none());
    }
}
