//! Stub of the QST QMA6100P 3-axis accelerometer (I2C 0x12), from the CyberAI Cyber VoCat v2.1
//! board in xiaozhi-esp32 v2.6.0 (`main/boards/cyberai/cyber-vocat-v2.1/cyber_vocat.cc` L54-L100),
//! which is its only driver at hand:
//!
//! - 00h CHIP_ID reads 90h;
//! - 01h..06h: X, Y, Z, each 14 bits left-aligned in a little-endian word (the driver divides the
//!   signed word by 4); at ±4 g, 2048 counts a g;
//! - 0Fh FSR: the range in bits 3..0 (1 = ±2 g, 2 = ±4 g, 4 = ±8 g, 8 = ±16 g, 0Fh = ±32 g);
//! - 11h PM: bit 7 MODE, set to wake it.
//!
//! Guesses (README): the power-on values (asleep, ±2 g), that the data registers hold zero while
//! asleep, the scales other than ±4 g (doubling with the range), registers auto-increment.
use super::{Motion, MotionSensor};
use crate::RegPtr;
use esp_periph::i2c::I2cDevice;

pub const ADDRESS: u8 = 0x12;

#[derive(emu_snap::Snap)]
pub struct Qma6100p { regs: [u8; 0x40], motion: Motion, p: RegPtr }
impl Default for Qma6100p { fn default() -> Self { Self::new() } }

impl Qma6100p {
    pub fn new() -> Self { let mut regs = [0u8; 0x40]; regs[0x00] = 0x90; regs[0x0f] = 0x01; Qma6100p { regs, motion: Motion::default(), p: RegPtr::default() } }
    fn awake(&self) -> bool { self.regs[0x11] & 0x80 != 0 }
    /// Counts a g of the 14-bit value.
    fn counts_per_g(&self) -> f32 {
        match self.regs[0x0f] & 0x0f { 0x02 => 2048.0, 0x04 => 1024.0, 0x08 => 512.0, 0x0f => 256.0, _ => 4096.0 }
    }
    fn reg(&self, r: u8) -> u8 {
        match r {
            0x01..=0x06 => {
                if !self.awake() { return 0; }
                let axis = ((r - 1) / 2) as usize;
                let v = (self.motion.accel_g[axis] * self.counts_per_g()).round().clamp(-8192.0, 8191.0) as i16;
                let word = (v << 2) as u16;
                word.to_le_bytes()[((r - 1) % 2) as usize]
            }
            r if (r as usize) < self.regs.len() => self.regs[r as usize],
            _ => 0,
        }
    }
}

impl MotionSensor for Qma6100p {
    fn set_motion(&mut self, m: Motion) { self.motion = m; }
    fn motion(&self) -> Motion { self.motion }
}

impl I2cDevice for Qma6100p {
    fn start(&mut self, read: bool) -> bool { self.p.start(read); true }
    fn write(&mut self, b: u8) -> bool {
        if let Some(r) = self.p.write(b) {
            if (r as usize) < self.regs.len() && !matches!(r, 0x00..=0x06) { self.regs[r as usize] = b; }
            self.p.ptr = r.wrapping_add(1);
        }
        true
    }
    fn read(&mut self) -> u8 { let r = self.p.ptr; self.p.ptr = r.wrapping_add(1); self.reg(r) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rd(c: &mut Qma6100p, r: u8, n: usize) -> Vec<u8> { c.start(false); c.write(r); c.start(true); let v = (0..n).map(|_| c.read()).collect(); c.stop(); v }
    fn wr(c: &mut Qma6100p, r: u8, v: u8) { c.start(false); c.write(r); c.write(v); c.stop(); }

    /// The Cyber VoCat v2.1's `Motion::Initialize` and `ReadAccel`.
    #[test]
    fn xiaozhi_wakes_it_and_reads_one_g() {
        let mut c = Qma6100p::new();
        assert_eq!(rd(&mut c, 0x00, 1)[0], 0x90);
        let pm = rd(&mut c, 0x11, 1)[0];
        wr(&mut c, 0x11, pm | 0x80);
        let fsr = rd(&mut c, 0x0f, 1)[0];
        wr(&mut c, 0x0f, fsr & 0xf0 | 0x02);
        let d = rd(&mut c, 0x01, 6);
        let z = i16::from_le_bytes([d[4], d[5]]) as i32 / 4 * 1000 / 2048;
        assert_eq!(z, 1000, "1 g, in mg");
        assert_eq!(i16::from_le_bytes([d[0], d[1]]), 0);
    }
}
