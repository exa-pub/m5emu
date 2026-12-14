//! BMI270 six-axis IMU (I2C 0x68), from the Bosch datasheet: the register file, the
//! configuration-blob upload every driver has to perform before the chip reports `init_ok`,
//! and accelerometer / gyroscope / temperature data scaled by the ranges firmware selected.
//! No FIFO, no feature engine results (step counter, gestures): the feature pages are plain
//! memory. The auxiliary interface has no magnetometer behind it, as on a Core2 v1.3.
//! Reserved registers read as 0; the datasheet does not say what they return (a guess). This
//! is what an MPU6886 driver sees when it reads WHO_AM_I (0x75) from a BMI270 at the same address.
use crate::RegPtr;
use esp_periph::i2c::I2cDevice;

pub use crate::Motion;

pub struct Bmi270 {
    pub regs: [u8; 128],
    features: [[u8; 16]; 8],
    p: RegPtr,
    pub motion: Motion,
    /// bytes of the configuration blob received since INIT_CTRL was cleared
    pub config_bytes: u32,
    /// emulated time, ns (for SENSORTIME)
    pub now: u64,
    pub resets: u64,
}

impl Default for Bmi270 { fn default() -> Self { Self::new() } }

impl Bmi270 {
    pub fn new() -> Self {
        let mut b = Bmi270 { regs: [0; 128], features: [[0; 16]; 8], p: RegPtr::default(), motion: Motion::default(), config_bytes: 0, now: 0, resets: 0 };
        b.load_defaults();
        b
    }
    fn load_defaults(&mut self) {
        self.regs = [0; 128];
        for &(r, v) in &[(0x00u8, 0x24u8), (0x40, 0xa8), (0x41, 0x02), (0x42, 0xa9), (0x43, 0x00), (0x44, 0x46), (0x45, 0x88), (0x48, 0x02), (0x49, 0x10),
                         (0x4b, 0x20), (0x4c, 0x83), (0x4d, 0x42), (0x4e, 0x4c), (0x4f, 0x02), (0x52, 0xff), (0x55, 0x00), (0x69, 0x00), (0x6b, 0x00),
                         (0x6c, 0xff), (0x6d, 0x00), (0x6e, 0x00), (0x70, 0x00), (0x7c, 0x03), (0x7d, 0x00)] {
            self.regs[r as usize] = v;
        }
        self.features = [[0; 16]; 8];
        self.config_bytes = 0;
    }
    fn acc_enabled(&self) -> bool { self.regs[0x7d] & 0x04 != 0 }
    fn gyr_enabled(&self) -> bool { self.regs[0x7d] & 0x02 != 0 }
    fn acc_raw(&self, axis: usize) -> i16 {
        if !self.acc_enabled() { return 0; }
        let range = (2u32 << (self.regs[0x41] & 3)) as f32;
        (self.motion.accel_g[axis] / range * 32768.0).round().clamp(-32768.0, 32767.0) as i16
    }
    fn gyr_raw(&self, axis: usize) -> i16 {
        if !self.gyr_enabled() { return 0; }
        let range = [2000.0, 1000.0, 500.0, 250.0, 125.0, 125.0, 125.0, 125.0][(self.regs[0x43] & 7) as usize];
        (self.motion.gyro_dps[axis] / range * 32768.0).round().clamp(-32768.0, 32767.0) as i16
    }
    fn reg(&self, r: u8) -> u8 {
        let r = r & 0x7f;
        match r {
            0x03 => 0x10 | (if self.acc_enabled() { 0x80 } else { 0 }) | (if self.gyr_enabled() { 0x40 } else { 0 }),
            0x04..=0x0b => 0,                                                 // AUX data: nothing on the auxiliary bus
            0x0c..=0x11 => { let i = (r - 0x0c) as usize; self.acc_raw(i / 2).to_le_bytes()[i % 2] }
            0x12..=0x17 => { let i = (r - 0x12) as usize; self.gyr_raw(i / 2).to_le_bytes()[i % 2] }
            0x18..=0x1a => { let t = (self.now as u128 * 256 / 10_000_000) as u32; (t >> (8 * (r - 0x18) as u32)) as u8 }   // 39.0625 µs ticks
            0x1d => (if self.acc_enabled() { 0x80 } else { 0 }) | (if self.gyr_enabled() { 0x40 } else { 0 }),
            0x22 | 0x23 => {
                let raw = if self.regs[0x7d] & 0x0e != 0 { ((self.motion.temperature - 23.0) * 512.0).round().clamp(-32767.0, 32767.0) as i16 } else { i16::MIN };
                raw.to_le_bytes()[(r - 0x22) as usize]
            }
            0x24..=0x26 => 0,                                                 // FIFO length / data: empty
            0x30..=0x3f => self.features[(self.regs[0x2f] & 7) as usize][(r - 0x30) as usize],
            _ => self.regs[r as usize],
        }
    }
    fn set_reg(&mut self, r: u8, v: u8) {
        let r = r & 0x7f;
        match r {
            0x00..=0x2e => {}                                                 // identification, status, data: read-only
            0x30..=0x3f => self.features[(self.regs[0x2f] & 7) as usize][(r - 0x30) as usize] = v,
            0x59 => {
                // INIT_CTRL: 0 opens the configuration upload, 1 closes it; the status follows from what arrived
                if v & 1 == 0 { self.config_bytes = 0; self.regs[0x21] = 0x00; }
                else { self.regs[0x21] = if self.config_bytes >= 256 { 0x01 } else { 0x02 }; }
                self.regs[0x59] = v & 1;
            }
            0x5e => { if self.regs[0x59] & 1 == 0 { self.config_bytes += 1; } }
            0x7e => match v {
                0xb6 => { self.load_defaults(); self.resets += 1; }           // soft reset
                0xb0 => {}                                                    // FIFO flush
                _ => {}
            },
            _ => self.regs[r as usize] = v,
        }
    }
}

impl I2cDevice for Bmi270 {
    fn start(&mut self, read: bool) -> bool { self.p.start(read); true }
    fn write(&mut self, b: u8) -> bool {
        if let Some(r) = self.p.write(b) {
            self.set_reg(r, b);
            if r & 0x7f != 0x5e { self.p.ptr = self.p.ptr.wrapping_add(1); }     // a burst into INIT_DATA stays there
        }
        true
    }
    fn read(&mut self) -> u8 {
        let r = self.p.ptr;
        let v = self.reg(r);
        if r & 0x7f != 0x26 { self.p.ptr = r.wrapping_add(1); }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn wr(c: &mut Bmi270, r: u8, data: &[u8]) { c.start(false); I2cDevice::write(c, r); for &b in data { I2cDevice::write(c, b); } }
    fn rd(c: &mut Bmi270, r: u8, n: usize) -> Vec<u8> { c.start(false); I2cDevice::write(c, r); c.start(true); (0..n).map(|_| I2cDevice::read(c)).collect() }

    #[test]
    fn the_init_sequence_a_driver_runs() {
        let mut c = Bmi270::new();
        assert_eq!(rd(&mut c, 0x00, 1), [0x24]);
        wr(&mut c, 0x7e, &[0xb6]);
        wr(&mut c, 0x7c, &[0x00]);
        wr(&mut c, 0x59, &[0x00]);
        wr(&mut c, 0x5b, &[0x00, 0x00]);
        wr(&mut c, 0x5e, &[0x55; 512]);
        assert_eq!(c.config_bytes, 512, "the burst stayed on INIT_DATA");
        wr(&mut c, 0x59, &[0x01]);
        assert_eq!(rd(&mut c, 0x21, 1)[0] & 0x0f, 0x01, "init_ok");
    }

    #[test]
    fn data_follows_the_motion_and_the_selected_ranges() {
        let mut c = Bmi270::new();
        assert_eq!(rd(&mut c, 0x0c, 6), [0; 6], "accelerometer off");
        wr(&mut c, 0x7d, &[0x0e]);
        c.motion.accel_g = [0.0, -0.5, 1.0];
        c.motion.gyro_dps = [250.0, 0.0, 0.0];
        let a = rd(&mut c, 0x0c, 12);
        assert_eq!(i16::from_le_bytes([a[2], a[3]]), -2048, "-0.5 g at ±8 g");
        assert_eq!(i16::from_le_bytes([a[4], a[5]]), 4096);
        assert_eq!(i16::from_le_bytes([a[6], a[7]]), 4096, "250 dps at ±2000 dps");
        wr(&mut c, 0x41, &[0x00]);
        assert_eq!(i16::from_le_bytes(rd(&mut c, 0x10, 2).try_into().unwrap()), 16384, "1 g at ±2 g");
        assert_eq!(rd(&mut c, 0x03, 1)[0] & 0xc0, 0xc0);
    }
}

impl crate::MotionSensor for Bmi270 {
    fn set_motion(&mut self, m: Motion) { self.motion = m; }
    fn motion(&self) -> Motion { self.motion }
    fn advance(&mut self, now: u64) { self.now = now; }
}
