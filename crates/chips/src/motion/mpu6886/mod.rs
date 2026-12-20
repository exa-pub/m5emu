//! MPU6886 six-axis IMU (I2C 0x68), the part on the Core2 before v1.3: register file,
//! big-endian accelerometer / temperature / gyroscope data scaled by the configured ranges.
use crate::Motion;
use crate::RegPtr;
use esp_periph::i2c::I2cDevice;

#[derive(emu_snap::Snap)]
pub struct Mpu6886 { pub regs: [u8; 128], p: RegPtr, pub motion: Motion }

impl Default for Mpu6886 { fn default() -> Self { Self::new() } }

impl Mpu6886 {
    pub fn new() -> Self { let mut m = Mpu6886 { regs: [0; 128], p: RegPtr::default(), motion: Motion::default() }; m.load_defaults(); m }
    fn load_defaults(&mut self) {
        self.regs = [0; 128];
        self.regs[0x6b] = 0x41;      // PWR_MGMT_1: asleep, auto clock
        self.regs[0x75] = 0x19;      // WHO_AM_I
    }
    fn word(&self, i: usize) -> i16 {
        match i {
            0..=2 => { let range = (2u32 << ((self.regs[0x1c] >> 3) & 3)) as f32; (self.motion.accel_g[i] / range * 32768.0).round().clamp(-32768.0, 32767.0) as i16 }
            3 => ((self.motion.temperature - 25.0) * 326.8).round() as i16,
            _ => { let range = (250u32 << ((self.regs[0x1b] >> 3) & 3)) as f32; (self.motion.gyro_dps[i - 4] / range * 32768.0).round().clamp(-32768.0, 32767.0) as i16 }
        }
    }
    fn reg(&self, r: u8) -> u8 {
        let r = r & 0x7f;
        match r {
            0x3a => 0x01,                                                     // INT_STATUS: data ready
            0x3b..=0x48 => { let i = (r - 0x3b) as usize; self.word(i / 2).to_be_bytes()[i % 2] }
            0x72 | 0x73 => 0,                                                 // FIFO count
            _ => self.regs[r as usize],
        }
    }
    fn set_reg(&mut self, r: u8, v: u8) {
        let r = r & 0x7f;
        match r {
            0x6b if v & 0x80 != 0 => self.load_defaults(),                    // DEVICE_RESET
            0x75 | 0x3a..=0x48 => {}
            _ => self.regs[r as usize] = v,
        }
    }
}

impl I2cDevice for Mpu6886 {
    fn start(&mut self, read: bool) -> bool { self.p.start(read); true }
    fn write(&mut self, b: u8) -> bool { if let Some(r) = self.p.write(b) { self.set_reg(r, b); self.p.ptr = self.p.ptr.wrapping_add(1); } true }
    fn read(&mut self) -> u8 { let v = self.reg(self.p.ptr); self.p.ptr = self.p.ptr.wrapping_add(1); v }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn who_am_i_and_scaled_big_endian_data() {
        let mut m = Mpu6886::new();
        m.start(false); I2cDevice::write(&mut m, 0x75); m.start(true);
        assert_eq!(I2cDevice::read(&mut m), 0x19);
        m.start(false); I2cDevice::write(&mut m, 0x1c); I2cDevice::write(&mut m, 0x10);      // ±8 g
        m.motion.accel_g = [1.0, 0.0, 0.0];
        m.start(false); I2cDevice::write(&mut m, 0x3b); m.start(true);
        assert_eq!([I2cDevice::read(&mut m), I2cDevice::read(&mut m)], 4096i16.to_be_bytes());
    }
}

impl crate::MotionSensor for Mpu6886 {
    fn set_motion(&mut self, m: Motion) { self.motion = m; }
    fn motion(&self) -> Motion { self.motion }
}
