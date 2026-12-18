//! Goodix GT9895, a Berlin-series touch controller (I2C 0x5D or 0x14), with 32-bit big-endian
//! register addresses.
//!
//! From the reference drivers (pinned in the README):
//! - 0x010014: the firmware version block, 28 bytes: ROM PID (6), ROM VID (3), a reserved
//!   byte, patch PID (8, "9895" for this part), patch VID (4), a reserved byte, sensor ID, two
//!   reserved bytes, then a 16-bit little-endian sum of the bytes before it (SensorLib
//!   `TouchDrvGT9895.cpp` `getChipPID` L133-L183, linux `goodix_berlin_core.c` L63-L73);
//! - 0x010308: the event: an 8-byte header (status: bit 7 touch, bit 6 request; the point
//!   count in bits 3:0 of byte 2; a 16-bit sum of bytes 0-5 in bytes 6-7), then 8 bytes per
//!   point (ID << 4 | type, a reserved byte, X, Y, width little-endian) and a 16-bit sum of
//!   the points; the host clears the status by writing 0 to 0x010308 (SensorLib
//!   `getTouchPoints` L60-L108, `clearStatus` L185-L189, linux L139-L155, L479);
//! - 0x010174: commands; SensorLib's sleep writes 00 00 04 84 88 00 (L37-L48).
//!
//! Guesses (listed in the README): the IDs other than "9895", a fixed address (the board picks
//! 0x5D or 0x14; the strap is not modelled), finger type 0, width 0x10, an event per 10 ms scan
//! while touched and one at a lift with no points, a new event only after a clear, a 1 ms
//! falling INT pulse per event, and the sleep command stopping events until reset.
use super::{Fingers, Irq};
use esp_periph::i2c::I2cDevice;

pub const ADDRESS: u8 = 0x5d;
const FW: u32 = 0x010014;
const EVENT: u32 = 0x010308;
const CMD: u32 = 0x010174;
const SCAN_NS: u64 = 10_000_000;

#[derive(emu_snap::Snap)]
pub struct Gt9895 {
    fingers: Fingers<10>,
    event: Option<Vec<u8>>,
    pending: bool,
    addr: u32,
    n: u8,
    data: Vec<u8>,
    irq: Irq,
    next_scan: u64,
    pub in_reset: bool,
    pub asleep: bool,
}

impl Default for Gt9895 { fn default() -> Self { Self::new() } }

fn sum16(b: &[u8]) -> [u8; 2] { b.iter().fold(0u16, |a, &x| a.wrapping_add(x as u16)).to_le_bytes() }

impl Gt9895 {
    pub fn new() -> Self {
        Gt9895 { fingers: Fingers::default(), event: None, pending: false, addr: 0, n: 0, data: Vec::new(), irq: Irq::default(), next_scan: 0, in_reset: false, asleep: false }
    }
    fn fw_block() -> Vec<u8> {
        let mut b = Vec::with_capacity(28);
        b.extend_from_slice(b"BERLIN");
        b.extend_from_slice(&[0x6a, 0xd6, 0xf3, 0x00]);
        b.extend_from_slice(b"9895\0\0\0\0");
        b.extend_from_slice(&[0x76, 0xd6, 0xf3, 0x4f, 0x00, 0xff, 0x00, 0x00]);
        let s = sum16(&b);
        b.extend_from_slice(&s);
        b
    }
    fn make_event(&mut self) {
        if self.event.is_some() || self.asleep || self.in_reset { self.pending = true; return; }
        let pts = self.fingers.touches();
        let mut h = vec![0x80, 0x00, pts.len() as u8, 0, 0, 0];
        let s = sum16(&h);
        h.extend_from_slice(&s);
        let mut p = Vec::new();
        for (id, x, y) in pts {
            p.extend_from_slice(&[(id as u8) << 4, 0x00, x as u8, (x >> 8) as u8, y as u8, (y >> 8) as u8, 0x10, 0x00]);
        }
        let s = sum16(&p);
        p.extend_from_slice(&s);
        h.extend(p);
        self.event = Some(h);
        self.pending = false;
        self.irq.pulse(1_000_000);
    }
    fn get(&self, a: u32) -> u8 {
        if (FW..FW + 28).contains(&a) { return Self::fw_block()[(a - FW) as usize]; }
        if (EVENT..EVENT + 0x100).contains(&a) {
            return self.event.as_ref().and_then(|e| e.get((a - EVENT) as usize).copied()).unwrap_or(0);
        }
        0
    }

    pub fn touch(&mut self, id: usize, x: u16, y: u16, down: bool) {
        if self.in_reset || !self.fingers.set(id, x, y, down) || !self.fingers.changed { return; }
        self.fingers.changed = false;
        self.make_event();
    }
    pub fn set_reset(&mut self, asserted: bool) {
        if self.in_reset && !asserted { let now = self.irq.now; *self = Gt9895::new(); self.irq.now = now; }
        self.in_reset = asserted;
    }
    pub fn int_low(&self) -> bool { !self.in_reset && self.irq.low() }
    pub fn advance(&mut self, now: u64) {
        self.irq.now = now;
        if now >= self.next_scan {
            self.next_scan = now + SCAN_NS;
            if self.fingers.any() || self.pending { self.make_event(); }
        }
    }
}

impl I2cDevice for Gt9895 {
    fn start(&mut self, read: bool) -> bool { if !read { self.n = 0; self.data.clear(); } !self.in_reset }
    fn write(&mut self, b: u8) -> bool {
        if self.n < 4 { self.addr = if self.n == 0 { b as u32 } else { self.addr << 8 | b as u32 }; self.n += 1; }
        else { self.data.push(b); }
        true
    }
    fn read(&mut self) -> u8 { let v = self.get(self.addr); self.addr = self.addr.wrapping_add(1); v }
    fn stop(&mut self) {
        if self.n == 4 && !self.data.is_empty() {
            if self.addr == EVENT && self.data[0] == 0 { self.event = None; if self.pending { self.make_event(); } }
            if self.addr == CMD && self.data.get(3) == Some(&0x84) { self.asleep = true; self.event = None; }
        }
        self.data.clear();
    }
}

impl crate::TouchPanel for Gt9895 {
    fn touch(&mut self, id: usize, x: u16, y: u16, down: bool) { Gt9895::touch(self, id, x, y, down); }
    fn int_low(&self) -> bool { Gt9895::int_low(self) }
    fn set_reset(&mut self, asserted: bool) { Gt9895::set_reset(self, asserted); }
    fn touches(&self) -> Vec<(usize, u16, u16)> { self.fingers.touches() }
    fn advance(&mut self, now_ns: u64) { Gt9895::advance(self, now_ns); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::touch::test_bus::{read, write};
    fn rd(t: &mut Gt9895, a: u32, n: usize) -> Vec<u8> { read(t, &a.to_be_bytes(), n).unwrap() }
    /// SensorLib calculateChecksum, CHECKSUM_MODE_U8_LE: 0 when good
    fn bad(d: &[u8]) -> bool { let s = d[..d.len() - 2].iter().fold(0u32, |a, &b| a + b as u32); (s & 0xffff) != (d[d.len() - 2] as u32 + ((d[d.len() - 1] as u32) << 8)) }

    #[test]
    fn sensorlib_pid_and_points() {
        let mut t = Gt9895::new();
        t.set_reset(true); t.set_reset(false);
        let fw = rd(&mut t, FW, 28);
        assert!(!bad(&fw));
        assert_eq!(&fw[10..14], b"9895", "patch PID");
        assert_eq!(rd(&mut t, EVENT, 8)[0], 0, "nothing");
        t.touch(0, 360, 1200, true); t.touch(4, 700, 10, true);
        // getTouchPoints L60-L108: header, then the rest from EVENT + 8, checksums, clear
        let mut buf = rd(&mut t, EVENT, 8);
        assert!(buf[0] & 0x80 != 0);
        let n = (buf[2] & 0x0f) as usize;
        write(&mut t, &[0x00, 0x01, 0x03, 0x08, 0x00]);
        assert_eq!(n, 1, "the first event, before the second finger");
        t.touch(4, 700, 10, true);
        buf = rd(&mut t, EVENT, 8);
        let n = (buf[2] & 0x0f) as usize;
        assert_eq!(n, 2);
        buf.extend(rd(&mut t, EVENT + 8, n * 8 + 2));
        write(&mut t, &[0x00, 0x01, 0x03, 0x08, 0x00]);
        assert!(!bad(&buf[..8]) && !bad(&buf[8..8 + n * 8 + 2]));
        let pts: Vec<_> = (0..n).map(|i| { let o = 8 + i * 8; ((buf[o] >> 4) & 0x0f, u16::from_le_bytes([buf[o + 2], buf[o + 3]]), u16::from_le_bytes([buf[o + 4], buf[o + 5]])) }).collect();
        assert_eq!(pts, vec![(0, 360, 1200), (4, 700, 10)]);
        // sleep L37-L48
        write(&mut t, &[0x00, 0x01, 0x01, 0x74, 0x00, 0x00, 0x04, 0x84, 0x88, 0x00]);
        t.advance(10_000_000);
        assert_eq!(rd(&mut t, EVENT, 8)[0], 0, "asleep: no events");
    }
}
