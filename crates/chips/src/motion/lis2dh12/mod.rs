//! ST LIS2DH12 three-axis accelerometer (I2C 0x18 / 0x19), with the register-compatible
//! LIS3DH and Silan SC7A20 as variants. From esp-iot-solution, Linux and Mixly (pinned in the
//! READMEs):
//!
//! - WHO_AM_I 0Fh: 33h on the LIS2DH12 and LIS3DH, 11h on the SC7A20, which Linux drives as a
//!   LIS2DH ([st_accel_core.c L113-L122], [L1244-L1253]); STATUS_REG_AUX 07h (TDA b2),
//!   OUT_TEMP 0Ch/0Dh, TEMP_CFG 1Fh (C0h enables), CTRL_REG1 20h (ODR 7:4, LPen b3, Z/Y/X
//!   enables), CTRL_REG2..6 21h..25h, CTRL_REG4 23h (BDU b7, FS 5:4, HR b3), STATUS_REG 27h
//!   (ZYXDA b3), OUT_X_L 28h..2Dh ([lis2dh12.h L139-L316]).
//! - Bit 7 of the register address asks for auto-increment ([lis2dh12.h L140],
//!   [lis2dh12.c L232-L241]); Linux sets it too (multi_read_bit).
//! - Data are left-justified 16-bit words: 12 bits in high-resolution mode at 1 / 2 / 4 / 12 mg
//!   per step for ±2 / 4 / 8 / 16 g ([lis2dh12.h L566-L570]), temperature ((word >> 6) / 4 +
//!   25 °C, relative). Mixly reads the SC7A20 as 12 bits at 1024 / 512 / 256 / 128 steps per g
//!   ([sc7a20.py L19-L48]).
//! - ODR codes 1..9 = 1 / 10 / 25 / 50 / 100 / 200 / 400 / 1620 / 1344 Hz, 0 power-down
//!   ([lis2dh12.h L58-L69]).
//!
//! Guesses: normal mode has 10 bits and low-power mode 8 (the lower bits read 0); a new sample
//! sets ZYXDA at the ODR and reading OUT_X_L clears it; the temperature reads as the host's
//! motion temperature; FIFO, interrupts, click and activity detection are not modelled.
//!
//! [st_accel_core.c L113-L122]: https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/iio/accel/st_accel_core.c#L113-L122
//! [L1244-L1253]: https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/iio/accel/st_accel_core.c#L1244-L1253
//! [lis2dh12.h L139-L316]: https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/sensors/imu/lis2dh12/include/lis2dh12.h#L139-L316
//! [lis2dh12.h L140]: https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/sensors/imu/lis2dh12/include/lis2dh12.h#L140
//! [lis2dh12.h L566-L570]: https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/sensors/imu/lis2dh12/include/lis2dh12.h#L566-L570
//! [lis2dh12.h L58-L69]: https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/sensors/imu/lis2dh12/include/lis2dh12.h#L58-L69
//! [lis2dh12.c L232-L241]: https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/sensors/imu/lis2dh12/lis2dh12.c#L232-L241
//! [sc7a20.py L19-L48]: https://github.com/mixly/Mixly_Arduino/blob/af671a5c115076833956c56b04acbfd58424205c/boards/default/micropython/build/lib/sc7a20.py#L19-L48
use crate::{Motion, MotionSensor, RegPtr};
use esp_periph::i2c::I2cDevice;

#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub enum Variant { Lis2dh12, Lis3dh, Sc7a20 }

#[derive(emu_snap::Snap)]
pub struct Lis2dh12 {
    pub variant: Variant,
    pub regs: [u8; 0x40],
    p: RegPtr,
    increment: bool,
    pub motion: Motion,
    now: u64,
    epoch: u64,
    read_at: u64,
}

impl Lis2dh12 {
    pub fn new(variant: Variant) -> Self {
        let mut regs = [0u8; 0x40];
        regs[0x20] = 0x07;                         // power-down, axes enabled
        Lis2dh12 { variant, regs, p: RegPtr::default(), increment: false, motion: Motion::default(), now: 0, epoch: 0, read_at: 0 }
    }
    fn odr_hz(&self) -> f64 {
        let lp = self.regs[0x20] & 0x08 != 0;
        match self.regs[0x20] >> 4 { 1 => 1.0, 2 => 10.0, 3 => 25.0, 4 => 50.0, 5 => 100.0, 6 => 200.0, 7 => 400.0, 8 => 1620.0, 9 => if lp { 5376.0 } else { 1344.0 }, _ => 0.0 }
    }
    fn samples(&self) -> u64 { (self.now.saturating_sub(self.epoch) as f64 * self.odr_hz() / 1e9) as u64 }
    /// Bits of resolution: 12 high-resolution, 8 low-power, 10 normal.
    fn bits(&self) -> u32 { if self.regs[0x23] & 0x08 != 0 { 12 } else if self.regs[0x20] & 0x08 != 0 { 8 } else { 10 } }
    fn axis(&self, i: usize) -> i16 {
        if self.odr_hz() == 0.0 || self.regs[0x20] & (1 << i) == 0 { return 0; }
        let fs = ((self.regs[0x23] >> 4) & 3) as usize;
        let mg_per_12bit = if self.variant == Variant::Sc7a20 { [1000.0 / 1024.0, 1000.0 / 512.0, 1000.0 / 256.0, 1000.0 / 128.0][fs] } else { [1.0, 2.0, 4.0, 12.0][fs] };
        let steps = (self.motion.accel_g[i] as f64 * 1000.0 / mg_per_12bit).round().clamp(-2048.0, 2047.0) as i32;
        let word = (steps << 4) as i16;
        let drop = 16 - self.bits();
        ((word as i32 >> drop) << drop) as i16
    }
    fn reg(&mut self, r: u8) -> u8 {
        match r {
            0x07 => if self.regs[0x1f] & 0xc0 == 0xc0 { 0x04 } else { 0 },
            0x0c | 0x0d => { let t = ((((self.motion.temperature - 25.0) * 4.0).round() as i32) << 6) as i16; t.to_le_bytes()[(r - 0x0c) as usize] }
            0x0f => if self.variant == Variant::Sc7a20 { 0x11 } else { 0x33 },
            0x27 => if self.samples() > self.read_at { 0x0f } else { 0 },
            0x28..=0x2d => { if r == 0x28 { self.read_at = self.samples(); } let i = (r - 0x28) as usize; self.axis(i / 2).to_le_bytes()[i % 2] }
            _ => self.regs[(r & 0x3f) as usize],
        }
    }
    fn set_reg(&mut self, r: u8, v: u8) {
        match r {
            0x1e..=0x26 | 0x2e..=0x3f => {
                if r == 0x20 { self.epoch = self.now; self.read_at = 0; }
                self.regs[r as usize] = v;
            }
            _ => {}
        }
    }
}

impl I2cDevice for Lis2dh12 {
    fn start(&mut self, read: bool) -> bool { self.p.start(read); true }
    fn write(&mut self, b: u8) -> bool {
        match self.p.write(b) {
            None => { self.increment = b & 0x80 != 0; self.p.ptr = b & 0x7f; }
            Some(r) => { self.set_reg(r, b); if self.increment { self.p.ptr = r.wrapping_add(1) & 0x7f; } }
        }
        true
    }
    fn read(&mut self) -> u8 { let r = self.p.ptr; let v = self.reg(r); if self.increment { self.p.ptr = r.wrapping_add(1) & 0x7f; } v }
}

impl MotionSensor for Lis2dh12 {
    fn set_motion(&mut self, m: Motion) { self.motion = m; }
    fn motion(&self) -> Motion { self.motion }
    fn advance(&mut self, now: u64) { self.now = now; }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn wr(c: &mut Lis2dh12, r: u8, d: &[u8]) { c.start(false); c.write(r); for &b in d { c.write(b); } c.stop(); }
    fn rd(c: &mut Lis2dh12, r: u8, n: usize) -> Vec<u8> { c.start(false); c.write(r); c.start(true); let v = (0..n).map(|_| c.read()).collect(); c.stop(); v }

    #[test]
    fn esp_iot_solution_config_and_high_resolution_read() {
        let mut c = Lis2dh12::new(Variant::Lis2dh12);
        assert_eq!(rd(&mut c, 0x0f, 1), [0x33], "lis2dh12_get_deviceid");
        // lis2dh12_set_config: TEMP_CFG on, then CTRL_REG1..6 in one auto-increment burst
        wr(&mut c, 0x1f, &[0xc0]);
        wr(&mut c, 0x20 | 0x80, &[0x57, 0x00, 0x00, 0x88, 0x00, 0x00]);   // 100 Hz XYZ; BDU, ±2 g, HR
        assert_eq!(rd(&mut c, 0x20 | 0x80, 6), [0x57, 0, 0, 0x88, 0, 0]);
        c.set_motion(Motion { accel_g: [0.5, -0.25, 1.0], ..Motion::default() });
        c.advance(20_000_000);
        assert_eq!(rd(&mut c, 0x27, 1)[0] & 0x08, 0x08, "ZYXDA");
        // lis2dh12_get_raw_acce + LIS2DH12_FROM_FS_2g_HR_TO_mg
        let b = rd(&mut c, 0x28 | 0x80, 6);
        let mg: Vec<f32> = (0..3).map(|i| (i16::from_le_bytes([b[2 * i], b[2 * i + 1]]) >> 4) as f32).collect();
        assert_eq!(mg, [500.0, -250.0, 1000.0]);
        wr(&mut c, 0x23, &[0xb8]);                                           // ±16 g
        let b = rd(&mut c, 0x28 | 0x80, 2);
        assert_eq!(((i16::from_le_bytes([b[0], b[1]]) >> 4) as f32 * 12.0).round(), 504.0, "12 mg steps");
        assert_eq!(rd(&mut c, 0x07, 1)[0] & 0x04, 0x04, "TDA");
    }

    #[test]
    fn mixly_sc7a20_single_byte_reads() {
        let mut c = Lis2dh12::new(Variant::Sc7a20);
        assert_eq!(rd(&mut c, 0x0f, 1), [0x11]);
        wr(&mut c, 0x20, &[0x77]);
        wr(&mut c, 0x21, &[0x00]);
        wr(&mut c, 0x22, &[0x00]);
        wr(&mut c, 0x23, &[0x00 | (2 << 4)]);                                 // ±8 g, normal mode
        c.set_motion(Motion { accel_g: [0.0, 0.0, -1.0], ..Motion::default() });
        c.advance(10_000_000);
        let lo = rd(&mut c, 0x2c, 1)[0]; let hi = rd(&mut c, 0x2d, 1)[0];
        let z = ((hi as i8 as i32) << 8 | lo as i32) >> 4;
        assert_eq!(z as f32 / 256.0, -1.0, "Mixly getdata at ±8 g");
        assert_eq!(rd(&mut c, 0x28, 3), [rd(&mut c, 0x28, 1)[0]; 3], "no auto-increment without bit 7");
    }
}
