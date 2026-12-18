//! BMI270 six-axis IMU (I2C 0x68), from the Bosch datasheet: the register file, the
//! configuration-blob upload every driver has to perform before the chip reports `init_ok`,
//! and accelerometer / gyroscope / temperature data scaled by the ranges firmware selected.
//! No FIFO, no feature engine results (step counter, gestures): the feature pages are plain
//! memory.
//!
//! The auxiliary I2C interface reaches a chip a board attaches (`attach_aux`, the BMM150 of a
//! CoreS3): AUX_DEV_ID 4Bh holds its address in bits 7:1, AUX_IF_CONF 4Ch selects manual mode
//! (b7) and the burst lengths (1:0 manual, 3:2 data mode; 1 / 2 / 6 / 8 bytes), a write of
//! AUX_RD_ADDR 4Dh in manual mode reads that many bytes into AUX data 04h..0Bh, a write of
//! AUX_WR_ADDR 4Eh writes AUX_WR_DATA 4Fh; in data mode with AUX enabled (PWR_CTRL b0, IF_CONF
//! 6Bh b5) the data are read from AUX_RD_ADDR. This is how M5Unified drives it
//! ([BMI270_Class.inl L78-L118](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/imu/BMI270_Class.inl#L78-L118)).
//! Guesses: the 2- and 6-byte burst codes; transfers complete at once (aux_busy never set);
//! data mode reads the auxiliary chip when 04h is read rather than at the AUX ODR. Without an
//! attached chip, as on a Core2 v1.3, the auxiliary data read 0.
//! Reserved registers read as 0; the datasheet does not say what they return (a guess). This
//! is what an MPU6886 driver sees when it reads WHO_AM_I (0x75) from a BMI270 at the same address.
use crate::RegPtr;
use esp_periph::i2c::I2cDevice;

pub use crate::Motion;

#[derive(emu_snap::Snap)]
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
    /// the chip on the auxiliary interface and its 7-bit address
    aux: Option<(u8, Box<dyn I2cDevice>)>,
    aux_data: [u8; 8],
}

impl Default for Bmi270 { fn default() -> Self { Self::new() } }

impl Bmi270 {
    pub fn new() -> Self {
        let mut b = Bmi270 { regs: [0; 128], features: [[0; 16]; 8], p: RegPtr::default(), motion: Motion::default(), config_bytes: 0, now: 0, resets: 0, aux: None, aux_data: [0; 8] };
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
    /// Put a chip at 7-bit address `addr` on the auxiliary interface.
    pub fn attach_aux(&mut self, addr: u8, chip: Box<dyn I2cDevice>) { self.aux = Some((addr, chip)); }
    fn aux_target(&mut self) -> Option<&mut Box<dyn I2cDevice>> {
        let want = self.regs[0x4b] >> 1;
        match &mut self.aux { Some((a, c)) if *a == want && self.regs[0x6b] & 0x20 != 0 => Some(c), _ => None }
    }
    fn aux_burst(code: u8) -> usize { [1, 2, 6, 8][(code & 3) as usize] }
    fn aux_read(&mut self, reg: u8, n: usize) {
        let mut out = [0u8; 8];
        if let Some(c) = self.aux_target() {
            if c.start(false) { c.write(reg); }
            if c.start(true) { for b in out.iter_mut().take(n) { *b = c.read(); } }
            c.stop();
        }
        self.aux_data[..n].copy_from_slice(&out[..n]);
    }
    fn aux_write(&mut self, reg: u8, v: u8) {
        if let Some(c) = self.aux_target() { if c.start(false) { c.write(reg); c.write(v); } c.stop(); }
    }
    fn aux_auto(&self) -> bool { self.regs[0x4c] & 0x80 == 0 && self.regs[0x7d] & 0x01 != 0 && self.aux.is_some() }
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
            0x03 => 0x10 | (if self.acc_enabled() { 0x80 } else { 0 }) | (if self.gyr_enabled() { 0x40 } else { 0 }) | (if self.aux_auto() { 0x20 } else { 0 }),
            0x04..=0x0b => self.aux_data[(r - 0x04) as usize],
            0x0c..=0x11 => { let i = (r - 0x0c) as usize; self.acc_raw(i / 2).to_le_bytes()[i % 2] }
            0x12..=0x17 => { let i = (r - 0x12) as usize; self.gyr_raw(i / 2).to_le_bytes()[i % 2] }
            0x18..=0x1a => { let t = (self.now as u128 * 256 / 10_000_000) as u32; (t >> (8 * (r - 0x18) as u32)) as u8 }   // 39.0625 µs ticks
            0x1d => (if self.acc_enabled() { 0x80 } else { 0 }) | (if self.gyr_enabled() { 0x40 } else { 0 }) | (if self.aux_auto() { 0x20 } else { 0 }),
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
            0x4d => { self.regs[0x4d] = v; if self.regs[0x4c] & 0x80 != 0 { let n = Self::aux_burst(self.regs[0x4c]); self.aux_read(v, n); } }
            0x4e => { self.regs[0x4e] = v; let d = self.regs[0x4f]; self.aux_write(v, d); }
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
        if r & 0x7f == 0x04 && self.aux_auto() { let (a, n) = (self.regs[0x4d], Self::aux_burst(self.regs[0x4c] >> 2)); self.aux_read(a, n); }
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

#[cfg(test)]
mod aux_tests {
    use super::*;
    use crate::motion::bmm150::Bmm150;
    use crate::motion::Magnetometer;
    use std::sync::{Arc, Mutex};
    fn wr(c: &mut Bmi270, r: u8, v: u8) { c.start(false); I2cDevice::write(c, r); I2cDevice::write(c, v); }
    fn rd(c: &mut Bmi270, r: u8, n: usize) -> Vec<u8> { c.start(false); I2cDevice::write(c, r); c.start(true); (0..n).map(|_| I2cDevice::read(c)).collect() }

    #[test]
    fn m5unified_reaches_the_bmm150_through_the_aux_interface() {
        let mag = Arc::new(Mutex::new(Bmm150::new()));
        mag.lock().unwrap().set_field([30.0, -15.0, -45.0]);
        let mut c = Bmi270::new();
        c.attach_aux(0x10, Box::new(crate::OnBus { chip: mag.clone(), pins: None }));
        // auxSetupMode(0x10): IF_CONF aux on, PWR_CTRL without aux, manual mode, the address
        wr(&mut c, 0x6b, 0x20); wr(&mut c, 0x7d, 0x0e); wr(&mut c, 0x4c, 0x80); wr(&mut c, 0x4b, 0x10 << 1);
        // auxWriteRegister8(0x4B, 0x83): data, then the register
        wr(&mut c, 0x4f, 0x83); wr(&mut c, 0x4e, 0x4b);
        // auxReadRegister8(0x40): manual burst 1, AUX_RD_ADDR, read AUX_X_LSB
        wr(&mut c, 0x4c, 0x80); wr(&mut c, 0x4d, 0x40);
        assert_eq!(rd(&mut c, 0x04, 1), [0x32], "BMM150 chip id through the BMI270");
        wr(&mut c, 0x4f, 0x38); wr(&mut c, 0x4e, 0x4c);
        // data mode: burst 8 from 42h, aux enabled
        wr(&mut c, 0x4c, 0x4f); wr(&mut c, 0x4d, 0x42); wr(&mut c, 0x4c, 0x0f); wr(&mut c, 0x7d, 0x0f);
        mag.lock().unwrap().advance(50_000_000);
        assert_eq!(rd(&mut c, 0x1d, 1)[0] & 0x20, 0x20, "aux data ready");
        let b = rd(&mut c, 0x04, 6);
        let x = (i16::from_le_bytes([b[0], b[1]]) >> 2) as f32 * 4912.0 / 32760.0;
        assert!((x - 30.0).abs() < 0.5, "M5Unified getImuRawData: {x} µT");
    }
}

impl crate::MotionSensor for Bmi270 {
    fn set_motion(&mut self, m: Motion) { self.motion = m; }
    fn motion(&self) -> Motion { self.motion }
    fn advance(&mut self, now: u64) { self.now = now; }
}
