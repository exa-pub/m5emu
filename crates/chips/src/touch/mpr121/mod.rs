//! NXP MPR121 capacitive key sensor: twelve electrodes, I2C 0x5A..0x5D (by its ADDR pin), the
//! usual register pointer. Not a panel: the host presses electrodes (`set_electrode`), and the
//! chip reports them as touch status bits and as a drop of their filtered data.
//!
//! From the reference drivers (pinned in the README):
//! - touch status 0x00/0x01 (bits 11:0, little-endian), filtered data from 0x04 (10 bits,
//!   little-endian, two bytes per electrode), baselines from 0x1E (the upper 8 of 10 bits),
//!   thresholds from 0x41 (touch, release, two bytes per electrode), debounce 0x5B, CONFIG1
//!   0x5C, CONFIG2 0x5D, ECR 0x5E, auto-configuration 0x7B..0x7F, GPIO 0x73..0x7A, soft reset by
//!   writing 0x63 to 0x80 (Adafruit `Adafruit_MPR121.h` L38-L76, `begin` L65-L102);
//! - after a reset CONFIG2 reads 0x24 (Adafruit's presence check) and CONFIG1 0x10 (its
//!   comment "default, 16uA charge current");
//! - ECR: bits 3:0 the number of electrodes that run, 5:4 proximity, 7:6 calibration lock; most
//!   registers can be written only in stop mode, ECR and the GPIO registers 0x73..0x7A always
//!   (Adafruit `writeRegister` L247-L268);
//! - the IRQ line is what linux's driver waits on before it reads the status
//!   (`mpr121_touchkey.c` L88-L104).
//!
//! Guesses (listed in the README): the filtered value of an untouched electrode (672) and the
//! drop a touch makes (three touch thresholds, at least 12), baselines that follow the
//! untouched value, "stop mode" meaning ECR bits 5:0 all zero, IRQ low from a change of the
//! status until the host reads 0x00 or 0x01, other registers resetting to 0, and no proximity,
//! out-of-range or GPIO function.
use crate::RegPtr;
use esp_periph::i2c::I2cDevice;

pub const ADDRESS: u8 = 0x5a;
const ELECTRODES: usize = 12;
const UNTOUCHED: u16 = 672;

#[derive(emu_snap::Snap)]
pub struct Mpr121 {
    pub regs: [u8; 0x81],
    p: RegPtr,
    /// electrodes the host presses
    pub pressed: [bool; ELECTRODES],
    irq: bool,
}

impl Default for Mpr121 { fn default() -> Self { Self::new() } }

impl Mpr121 {
    pub fn new() -> Self { let mut m = Mpr121 { regs: [0; 0x81], p: RegPtr::default(), pressed: [false; ELECTRODES], irq: false }; m.reset(); m }
    fn reset(&mut self) {
        self.regs = [0; 0x81];
        self.regs[0x5c] = 0x10;
        self.regs[0x5d] = 0x24;
        self.irq = false;
    }
    fn running(&self) -> usize { (self.regs[0x5e] & 0x0f).min(ELECTRODES as u8) as usize }
    fn stopped(&self) -> bool { self.regs[0x5e] & 0x3f == 0 }
    pub fn status(&self) -> u16 { (0..self.running()).filter(|&i| self.pressed[i]).fold(0, |a, i| a | 1 << i) }
    fn filtered(&self, i: usize) -> u16 {
        if i >= self.running() { return 0; }
        let th = self.regs[0x41 + 2 * i] as u16;
        if self.pressed[i] { UNTOUCHED - (3 * th).max(12) } else { UNTOUCHED }
    }
    /// The host touches or releases electrode `i`.
    pub fn set_electrode(&mut self, i: usize, touched: bool) {
        if i >= ELECTRODES || self.pressed[i] == touched { return; }
        let before = self.status();
        self.pressed[i] = touched;
        if self.status() != before { self.irq = true; }
    }
    /// IRQ (open drain, active low).
    pub fn int_low(&self) -> bool { self.irq }
    fn reg(&mut self, r: u8) -> u8 {
        match r {
            0x00 | 0x01 => { self.irq = false; (self.status() >> (8 * r)) as u8 }
            0x04..=0x1d => { let v = self.filtered(((r - 0x04) / 2) as usize); if r % 2 == 0 { v as u8 } else { (v >> 8) as u8 } }
            0x1e..=0x29 => if ((r - 0x1e) as usize) < self.running() { (UNTOUCHED >> 2) as u8 } else { 0 },
            _ => self.regs.get(r as usize).copied().unwrap_or(0),
        }
    }
}

impl I2cDevice for Mpr121 {
    fn start(&mut self, read: bool) -> bool { self.p.start(read); true }
    fn write(&mut self, b: u8) -> bool {
        if let Some(r) = self.p.write(b) {
            match r {
                0x80 => if b == 0x63 { self.reset(); },
                0x5e | 0x73..=0x7a => self.regs[r as usize] = b,
                0x00..=0x2a => {}   // status, data and baselines are the chip's (guess for the baselines)
                _ if (r as usize) < self.regs.len() && self.stopped() => self.regs[r as usize] = b,
                _ => {}
            }
            self.p.ptr = self.p.ptr.wrapping_add(1);
        }
        true
    }
    fn read(&mut self) -> u8 { let v = self.reg(self.p.ptr); self.p.ptr = self.p.ptr.wrapping_add(1); v }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::touch::test_bus::{read, write};
    fn rd(m: &mut Mpr121, r: u8, n: usize) -> Vec<u8> { read(m, &[r], n).unwrap() }
    /// Adafruit writeRegister L247-L268: save ECR, stop, write, restore
    fn wr(m: &mut Mpr121, r: u8, v: u8) {
        let ecr = rd(m, 0x5e, 1)[0];
        let stop = !(r == 0x5e || (0x73..=0x7a).contains(&r));
        if stop { write(m, &[0x5e, 0x00]); }
        write(m, &[r, v]);
        if stop { write(m, &[0x5e, ecr]); }
    }

    #[test]
    fn adafruit_begin_and_touched() {
        // Adafruit_MPR121::begin L65-L102
        let mut m = Mpr121::new();
        wr(&mut m, 0x80, 0x63);
        wr(&mut m, 0x5e, 0x00);
        assert_eq!(rd(&mut m, 0x5d, 1), [0x24], "the presence check");
        for i in 0..12 { wr(&mut m, 0x41 + 2 * i, 12); wr(&mut m, 0x42 + 2 * i, 6); }
        for (r, v) in [(0x2b, 1), (0x2c, 1), (0x2d, 0x0e), (0x2e, 0), (0x2f, 1), (0x30, 5), (0x31, 1), (0x32, 0), (0x33, 0), (0x34, 0), (0x35, 0), (0x5b, 0), (0x5c, 0x10), (0x5d, 0x20), (0x7b, 0x0b), (0x7d, 200), (0x7f, 180), (0x7e, 130)] { wr(&mut m, r, v); }
        wr(&mut m, 0x5e, 0x80 + 12);
        assert_eq!(rd(&mut m, 0x5d, 1), [0x20]);
        // touched() L207-L210, filteredData L183-L187, baselineData L195-L200
        m.set_electrode(3, true); m.set_electrode(11, true);
        assert!(m.int_low());
        let t = rd(&mut m, 0x00, 2);
        assert_eq!(u16::from_le_bytes([t[0], t[1]]) & 0x0fff, 1 << 3 | 1 << 11);
        assert!(!m.int_low(), "reading the status releases IRQ");
        let f = rd(&mut m, 0x04 + 2 * 3, 2);
        let base = (rd(&mut m, 0x1e + 3, 1)[0] as u16) << 2;
        assert!(base - u16::from_le_bytes([f[0], f[1]]) > 12, "the drop exceeds the touch threshold");
    }

    #[test]
    fn registers_are_locked_while_running() {
        let mut m = Mpr121::new();
        write(&mut m, &[0x5e, 0x0c]);
        write(&mut m, &[0x41, 0x20]);
        assert_eq!(rd(&mut m, 0x41, 1), [0x00], "not in stop mode: ignored");
        write(&mut m, &[0x5e, 0x00]);
        write(&mut m, &[0x41, 0x20]);
        assert_eq!(rd(&mut m, 0x41, 1), [0x20]);
        write(&mut m, &[0x5e, 0x02]);
        m.set_electrode(5, true);
        assert_eq!(rd(&mut m, 0x00, 2), [0, 0], "electrode 5 does not run with two enabled");
    }
}
