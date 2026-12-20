//! ST LSM6DS3TR-C: a 6-axis accelerometer and gyroscope on I2C (0x6A, or 0x6B with SA0 high).
//! From the datasheet (DocID030071, §9 "Register description") and the drivers that use it
//! (Seeed's reTerminal Sticky `sticky_imu.cpp`, ST's lsm6ds3tr-c-pid):
//!
//! - WHO_AM_I 0Fh reads 6Ah. CTRL1_XL 10h: ODR_XL bits 7:4 (0 = power-down), FS_XL bits 3:2
//!   (00 ±2 g, 01 ±16 g, 10 ±4 g, 11 ±8 g: 0.061, 0.488, 0.122, 0.244 mg/LSB). CTRL2_G 11h:
//!   ODR_G bits 7:4, FS_G bits 3:2 (245, 500, 1000, 2000 dps: 8.75, 17.5, 35, 70 mdps/LSB),
//!   FS_125 bit 1 (4.375 mdps/LSB). CTRL3_C 12h: SW_RESET bit 0 (self-clearing), IF_INC bit 2
//!   (address auto-increment, on after reset), BDU bit 6.
//! - STATUS_REG 1Eh: XLDA bit 0, GDA bit 1, TDA bit 2 while the sensor runs. OUT_TEMP 20h-21h:
//!   25 °C + value / 256. OUTX/Y/Z_G 22h-27h, OUTX/Y/Z_XL 28h-2Dh, little-endian.
//!
//! Guesses: a sensor in power-down reads 0; every other register reads back what was written;
//! no FIFO, interrupts or embedded functions.
use super::{Motion, MotionSensor};
use crate::RegPtr;
use esp_periph::i2c::I2cDevice;

pub const ADDRESS: u8 = 0x6a;
pub const WHO_AM_I: u8 = 0x6a;

#[derive(emu_snap::Snap)]
pub struct Lsm6ds3trC {
    regs: [u8; 0x80],
    motion: Motion,
    p: RegPtr,
}
impl Default for Lsm6ds3trC { fn default() -> Self { Self::new() } }

impl Lsm6ds3trC {
    pub fn new() -> Self { let mut c = Lsm6ds3trC { regs: [0; 0x80], motion: Motion::default(), p: RegPtr::default() }; c.reset(); c }
    fn reset(&mut self) { self.regs = [0; 0x80]; self.regs[0x12] = 0x04; }
    fn accel_on(&self) -> bool { self.regs[0x10] >> 4 != 0 }
    fn gyro_on(&self) -> bool { self.regs[0x11] >> 4 != 0 }
    fn accel_lsb_g(&self) -> f32 { [0.061, 0.488, 0.122, 0.244][(self.regs[0x10] >> 2 & 3) as usize] / 1000.0 }
    fn gyro_lsb_dps(&self) -> f32 {
        if self.regs[0x11] & 0x02 != 0 { return 0.004375; }
        [0.00875, 0.0175, 0.035, 0.070][(self.regs[0x11] >> 2 & 3) as usize]
    }
    fn word(v: f32) -> [u8; 2] { (v.round().clamp(i16::MIN as f32, i16::MAX as f32) as i16).to_le_bytes() }
    fn reg(&self, r: u8) -> u8 {
        match r {
            0x0f => WHO_AM_I,
            0x1e => (self.accel_on() as u8) | (self.gyro_on() as u8) << 1 | ((self.accel_on() || self.gyro_on()) as u8) << 2,
            0x20 | 0x21 => {
                if !(self.accel_on() || self.gyro_on()) { return 0; }
                Self::word((self.motion.temperature - 25.0) * 256.0)[(r - 0x20) as usize]
            }
            0x22..=0x27 => {
                if !self.gyro_on() { return 0; }
                let i = ((r - 0x22) / 2) as usize;
                Self::word(self.motion.gyro_dps[i] / self.gyro_lsb_dps())[((r - 0x22) % 2) as usize]
            }
            0x28..=0x2d => {
                if !self.accel_on() { return 0; }
                let i = ((r - 0x28) / 2) as usize;
                Self::word(self.motion.accel_g[i] / self.accel_lsb_g())[((r - 0x28) % 2) as usize]
            }
            _ => self.regs[(r & 0x7f) as usize],
        }
    }
    fn set(&mut self, r: u8, v: u8) {
        if r == 0x12 && v & 0x01 != 0 { self.reset(); return; }
        if (r as usize) < self.regs.len() { self.regs[r as usize] = v; }
    }
    fn step(&mut self) { if self.regs[0x12] & 0x04 != 0 { self.p.ptr = self.p.ptr.wrapping_add(1) & 0x7f; } }
}

impl MotionSensor for Lsm6ds3trC {
    fn set_motion(&mut self, m: Motion) { self.motion = m; }
    fn motion(&self) -> Motion { self.motion }
}

impl I2cDevice for Lsm6ds3trC {
    fn start(&mut self, read: bool) -> bool { self.p.start(read); true }
    fn write(&mut self, b: u8) -> bool { if let Some(r) = self.p.write(b) { self.set(r, b); self.step(); } true }
    fn read(&mut self) -> u8 { let v = self.reg(self.p.ptr); self.step(); v }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wr(c: &mut Lsm6ds3trC, r: u8, v: u8) { c.start(false); c.write(r); c.write(v); c.stop(); }
    fn rd(c: &mut Lsm6ds3trC, r: u8, n: usize) -> Vec<u8> { c.start(false); c.write(r); c.start(true); let v = (0..n).map(|_| c.read()).collect(); c.stop(); v }

    /// Seeed's sticky_imu.cpp: WHO_AM_I, CTRL3_C = 44h (BDU, IF_INC), CTRL1_XL = 40h (104 Hz,
    /// ±2 g), then six bytes from OUTX_L_XL.
    #[test]
    fn seeeds_driver_reads_one_g_on_z() {
        let mut c = Lsm6ds3trC::new();
        assert_eq!(rd(&mut c, 0x0f, 1), vec![0x6a]);
        wr(&mut c, 0x12, 0x44);
        assert_eq!(rd(&mut c, 0x28, 6), vec![0; 6], "power-down");
        wr(&mut c, 0x10, 0x40);
        let d = rd(&mut c, 0x28, 6);
        let z = i16::from_le_bytes([d[4], d[5]]) as f32 * 0.061 / 1000.0;
        assert!((z - 1.0).abs() < 0.001, "{z}");
        assert_eq!(rd(&mut c, 0x1e, 1)[0] & 1, 1);
    }

    #[test]
    fn the_gyro_scale_follows_fs_g() {
        let mut c = Lsm6ds3trC::new();
        c.set_motion(Motion { gyro_dps: [70.0, 0.0, 0.0], ..Motion::default() });
        wr(&mut c, 0x11, 0x4c);
        assert_eq!(i16::from_le_bytes(rd(&mut c, 0x22, 2).try_into().unwrap()), 1000, "2000 dps: 70 mdps/LSB");
        wr(&mut c, 0x12, 0x01);
        assert_eq!(rd(&mut c, 0x11, 1), vec![0], "software reset");
    }
}
