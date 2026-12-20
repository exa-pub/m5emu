//! Chipsemi CHSC5816 capacitive touch controller (I2C 0x2E), one finger, 32-bit big-endian
//! register addresses into the chip's RAM.
//!
//! From SensorLib's `TouchDrvCHSC5816` (pinned in the README):
//! - 0x20000018 boot state: the host clears it with 12 zero bytes and polls until it reads
//!   "CHSC" (`initImpl` L77-L106);
//! - 0x2000002C the point event, read as 8 bytes: byte 1 the point count, then X low, Y low,
//!   pressure, Y high << 4 | X high, ID << 4 | event (`getTouchPoints` L45-L66);
//! - 0x20000000 the command buffer; SensorLib's sleep writes 16 bytes starting F8 16 05
//!   (`sleep` L35-L43).
//!
//! Guesses (listed in the README): the boot state reads "CHSC" again at once after the clear,
//! byte 0 of the event and the event code of a pressed finger (0 here; SensorLib passes it
//! through), the pressure (0x20), a lift reading a count of 0, a 1 ms INT pulse per 10 ms scan
//! while touched and one at each change, and the sleep command stopping reports and
//! acknowledges until reset.
use super::{Fingers, Irq};
use esp_periph::i2c::I2cDevice;

pub const ADDRESS: u8 = 0x2e;
const BOOT_STATE: u32 = 0x2000_0018;
const POINT_EVENT: u32 = 0x2000_002c;
const CMD_BUFF: u32 = 0x2000_0000;
const SCAN_NS: u64 = 10_000_000;

#[derive(emu_snap::Snap)]
pub struct Chsc5816 {
    fingers: Fingers<1>,
    boot: [u8; 4],
    addr: u32,
    n: u8,
    data: Vec<u8>,
    irq: Irq,
    next_scan: u64,
    pub in_reset: bool,
    pub asleep: bool,
}

impl Default for Chsc5816 { fn default() -> Self { Self::new() } }

impl Chsc5816 {
    pub fn new() -> Self {
        Chsc5816 { fingers: Fingers::default(), boot: *b"CHSC", addr: 0, n: 0, data: Vec::new(), irq: Irq::default(), next_scan: 0, in_reset: false, asleep: false }
    }
    fn get(&self, a: u32) -> u8 {
        let f = self.fingers.f[0];
        match a {
            BOOT_STATE..=0x2000_001b => self.boot[(a - BOOT_STATE) as usize],
            POINT_EVENT..=0x2000_0033 => {
                let ev = [0x00, f.down as u8, f.x as u8, f.y as u8, if f.down { 0x20 } else { 0 }, ((f.y >> 8) as u8 & 0x0f) << 4 | ((f.x >> 8) as u8 & 0x0f), 0x00, 0x00];
                ev[(a - POINT_EVENT) as usize]
            }
            _ => 0,
        }
    }
    pub fn touch(&mut self, id: usize, x: u16, y: u16, down: bool) {
        if self.in_reset || self.asleep || !self.fingers.set(id, x, y, down) || !self.fingers.changed { return; }
        self.fingers.changed = false;
        self.irq.pulse(1_000_000);
    }
    pub fn set_reset(&mut self, asserted: bool) {
        if self.in_reset && !asserted { let now = self.irq.now; *self = Chsc5816::new(); self.irq.now = now; }
        self.in_reset = asserted;
    }
    pub fn int_low(&self) -> bool { !self.in_reset && !self.asleep && self.irq.low() }
    pub fn advance(&mut self, now: u64) {
        self.irq.now = now;
        if now >= self.next_scan { self.next_scan = now + SCAN_NS; if self.fingers.any() { self.irq.pulse(1_000_000); } }
    }
}

impl I2cDevice for Chsc5816 {
    fn start(&mut self, read: bool) -> bool { if !read { self.n = 0; self.data.clear(); } !self.in_reset && !self.asleep }
    fn write(&mut self, b: u8) -> bool {
        if self.n < 4 { self.addr = if self.n == 0 { b as u32 } else { self.addr << 8 | b as u32 }; self.n += 1; } else { self.data.push(b); }
        true
    }
    fn read(&mut self) -> u8 { let v = self.get(self.addr); self.addr = self.addr.wrapping_add(1); v }
    fn stop(&mut self) {
        if self.n == 4 && !self.data.is_empty() {
            // the host clears the boot state; the chip's firmware writes its signature back
            if self.addr == BOOT_STATE { self.boot = *b"CHSC"; }
            if self.addr == CMD_BUFF && self.data.starts_with(&[0xf8, 0x16, 0x05]) { self.asleep = true; }
        }
        self.data.clear();
    }
}

impl crate::TouchPanel for Chsc5816 {
    fn touch(&mut self, id: usize, x: u16, y: u16, down: bool) { Chsc5816::touch(self, id, x, y, down); }
    fn int_low(&self) -> bool { Chsc5816::int_low(self) }
    fn set_reset(&mut self, asserted: bool) { Chsc5816::set_reset(self, asserted); }
    fn touches(&self) -> Vec<(usize, u16, u16)> { self.fingers.touches() }
    fn advance(&mut self, now_ns: u64) { Chsc5816::advance(self, now_ns); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::touch::test_bus::{read, write};

    #[test]
    fn sensorlib_boot_handshake_points_and_sleep() {
        let mut t = Chsc5816::new();
        // initImpl L77-L106: clear the boot state (address + 12 zeros), read 4 until "CHSC"
        let mut clear = BOOT_STATE.to_be_bytes().to_vec(); clear.extend([0u8; 12]);
        assert!(write(&mut t, &clear));
        assert_eq!(read(&mut t, &BOOT_STATE.to_be_bytes(), 4).unwrap(), b"CHSC");
        // getTouchPoints L45-L66
        assert_eq!(read(&mut t, &POINT_EVENT.to_be_bytes(), 8).unwrap()[1], 0);
        t.touch(0, 0x1a5, 0x2f0, true);
        assert!(t.int_low());
        let b = read(&mut t, &POINT_EVENT.to_be_bytes(), 8).unwrap();
        assert_eq!((b[1], b[2] as u16 | ((b[5] as u16 & 0x0f) << 8), b[3] as u16 | (((b[5] as u16 >> 4) & 0x0f) << 8), b[6] >> 4), (1, 0x1a5, 0x2f0, 0));
        t.touch(0, 0, 0, false);
        assert_eq!(read(&mut t, &POINT_EVENT.to_be_bytes(), 8).unwrap()[1], 0);
        // sleep L35-L43
        write(&mut t, &[0x20, 0, 0, 0, 0xf8, 0x16, 0x05, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x03, 0xe9]);
        assert!(read(&mut t, &BOOT_STATE.to_be_bytes(), 4).is_none());
    }
}
