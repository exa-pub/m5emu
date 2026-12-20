//! ICM-42607-P six-axis IMU (TDK InvenSense, I2C 0x68 with AD0 low, 0x69 high), the part on the
//! ESP32-S3-BOX-3; a member of the ICM-42670 family, which shares its register map.
//!
//! From the reference drivers (pinned in the README):
//! - WHO_AM_I at 0x75 reads 0x60 (the ICM-42670-P reads 0x67) (esp-bsp `icm42670.c` L24-L28,
//!   linux `inv_icm42607.h` L368-L370);
//! - user bank 0: SIGNAL_PATH_RESET 0x02 (bit 4 soft reset), INT_CONFIG 0x06, temperature at
//!   0x09, accelerometer X/Y/Z from 0x0B, gyroscope X/Y/Z from 0x11, all 16-bit big-endian
//!   (linux L178-L216); PWR_MGMT0 0x1F (gyro mode bits 3:2, accel mode bits 1:0), GYRO_CONFIG0
//!   0x20 and ACCEL_CONFIG0 0x21 with the full scale in bits 6:5 (0 = ±2000 dps / ±16 g, each
//!   step halving it) and the rate in bits 3:0 (esp-bsp `icm42670.c` L138-L172, `icm42670.h`
//!   L47-L95); INTF_CONFIG0 0x35 (linux L321-L327);
//! - the MREG banks behind BLK_SEL_W 0x79, MADDR_W 0x7A, M_W 0x7B, BLK_SEL_R 0x7C, MADDR_R 0x7D,
//!   M_R 0x7E, the bank selected by 0x00, 0x28 or 0x50 (esp-bsp `icm42670.h` L31-L36,
//!   `icm42670.c` L432-L485);
//! - temperature °C = raw / 128 + 25 (linux `inv_icm42607_temp.c` L84);
//! - a sensor that is off reads -32768 (linux `INV_ICM42607_DATA_INVALID`, L217).
//!
//! Guesses (listed in the README; no datasheet copy is linked): the reset values of
//! GYRO_CONFIG0 and ACCEL_CONFIG0 (0x06: full range, 800 Hz) and INTF_CONFIG0 (0x30); data is
//! always big-endian (the endian bit is kept but not applied); the temperature sensor runs
//! while either sensor does; registers auto-increment on reads and writes; the FIFO, the APEX
//! motion engine and the interrupts are not modelled (FIFO counts read 0).
use crate::{Motion, RegPtr};
use esp_periph::i2c::I2cDevice;

pub const ADDRESS: u8 = 0x68;
pub const WHO_AM_I: u8 = 0x60;
const INVALID: i16 = -32768;

#[derive(emu_snap::Snap)]
pub struct Icm42607 {
    pub regs: [u8; 128],
    /// MREG1..MREG3, 256 bytes each
    mreg: [[u8; 256]; 3],
    p: RegPtr,
    pub motion: Motion,
}

impl Default for Icm42607 { fn default() -> Self { Self::new() } }

fn bank(sel: u8) -> Option<usize> { match sel { 0x00 => Some(0), 0x28 => Some(1), 0x50 => Some(2), _ => None } }

impl Icm42607 {
    pub fn new() -> Self { let mut m = Icm42607 { regs: [0; 128], mreg: [[0; 256]; 3], p: RegPtr::default(), motion: Motion::default() }; m.reset(); m }
    fn reset(&mut self) {
        self.regs = [0; 128];
        self.mreg = [[0; 256]; 3];
        self.regs[0x00] = 0x08;      // MCLK_RDY
        self.regs[0x20] = 0x06;      // GYRO_CONFIG0
        self.regs[0x21] = 0x06;      // ACCEL_CONFIG0
        self.regs[0x35] = 0x30;      // INTF_CONFIG0: big-endian data and FIFO count
    }
    fn accel_on(&self) -> bool { self.regs[0x1f] & 0x03 != 0 }
    fn gyro_on(&self) -> bool { self.regs[0x1f] & 0x0c != 0 }
    /// 16-bit word `i`: 0 temperature, 1..=3 accelerometer, 4..=6 gyroscope.
    fn word(&self, i: usize) -> i16 {
        let full = |v: f32, range: f32| (v / range * 32768.0).round().clamp(-32768.0, 32767.0) as i16;
        match i {
            0 if self.accel_on() || self.gyro_on() => ((self.motion.temperature - 25.0) * 128.0).round().clamp(-32768.0, 32767.0) as i16,
            1..=3 if self.accel_on() => full(self.motion.accel_g[i - 1], (16u32 >> ((self.regs[0x21] >> 5) & 3)) as f32),
            4..=6 if self.gyro_on() => full(self.motion.gyro_dps[i - 4], (2000u32 >> ((self.regs[0x20] >> 5) & 3)) as f32),
            _ => INVALID,
        }
    }
    fn reg(&self, r: u8) -> u8 {
        let r = r & 0x7f;
        match r {
            0x09..=0x16 => { let i = (r - 0x09) as usize; self.word(i / 2).to_be_bytes()[i % 2] }
            0x75 => WHO_AM_I,
            0x7e => bank(self.regs[0x7c]).map_or(0, |b| self.mreg[b][self.regs[0x7d] as usize]),
            _ => self.regs[r as usize],
        }
    }
    fn set_reg(&mut self, r: u8, v: u8) {
        let r = r & 0x7f;
        match r {
            0x02 if v & 0x10 != 0 => self.reset(),
            0x02 => {}                                                       // FIFO flush: no FIFO
            0x09..=0x16 | 0x75 | 0x7e => {}
            0x7b => if let Some(b) = bank(self.regs[0x79]) { self.mreg[b][self.regs[0x7a] as usize] = v; },
            _ => self.regs[r as usize] = v,
        }
    }
}

impl I2cDevice for Icm42607 {
    fn start(&mut self, read: bool) -> bool { self.p.start(read); true }
    fn write(&mut self, b: u8) -> bool { if let Some(r) = self.p.write(b) { self.set_reg(r, b); self.p.ptr = self.p.ptr.wrapping_add(1); } true }
    fn read(&mut self) -> u8 { let v = self.reg(self.p.ptr); self.p.ptr = self.p.ptr.wrapping_add(1); v }
}

impl crate::MotionSensor for Icm42607 {
    fn set_motion(&mut self, m: Motion) { self.motion = m; }
    fn motion(&self) -> Motion { self.motion }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wr(m: &mut Icm42607, reg: u8, data: &[u8]) { m.start(false); m.write(reg); for &b in data { m.write(b); } m.stop(); }
    fn rd(m: &mut Icm42607, reg: u8, n: usize) -> Vec<u8> { m.start(false); m.write(reg); m.start(true); let v = (0..n).map(|_| m.read()).collect(); m.stop(); v }

    /// esp-bsp `icm42670_create` / `icm42670_config` / `acce_set_pwr` / `gyro_set_pwr` /
    /// `get_acce_value` as the BOX-3 BSP calls them (±2 g, ±250 dps, low-noise mode).
    #[test]
    fn esp_bsp_init_and_read() {
        let mut m = Icm42607::new();
        assert_eq!(rd(&mut m, 0x75, 1), [0x60]);
        assert_eq!(rd(&mut m, 0x0b, 2), INVALID.to_be_bytes(), "off: invalid data");
        wr(&mut m, 0x20, &[(3 << 5) | 9, (3 << 5) | 9]);                 // GYRO_CONFIG0, ACCEL_CONFIG0
        let p = rd(&mut m, 0x1f, 1)[0]; wr(&mut m, 0x1f, &[p | 3]);       // accel low noise
        let p = rd(&mut m, 0x1f, 1)[0]; wr(&mut m, 0x1f, &[p | (3 << 2)]); // gyro low noise
        m.motion = Motion { accel_g: [0.5, 0.0, 1.0], gyro_dps: [125.0, 0.0, -250.0], temperature: 26.0 };
        let a = rd(&mut m, 0x0b, 6);
        assert_eq!(i16::from_be_bytes([a[0], a[1]]), 8192);
        assert_eq!(i16::from_be_bytes([a[4], a[5]]), 16384);
        let g = rd(&mut m, 0x11, 6);
        assert_eq!(i16::from_be_bytes([g[0], g[1]]), 16384);
        assert_eq!(i16::from_be_bytes([g[4], g[5]]), -32768);
        assert_eq!(rd(&mut m, 0x09, 2), 128i16.to_be_bytes(), "1 °C above 25");
    }

    #[test]
    fn mreg_banks_and_soft_reset() {
        let mut m = Icm42607::new();
        for (bank, sel) in [(1, 0x00), (2, 0x28), (3, 0x50)] {
            wr(&mut m, 0x79, &[sel]); wr(&mut m, 0x7a, &[0x4b]); wr(&mut m, 0x7b, &[bank]);
        }
        wr(&mut m, 0x7c, &[0x28]); wr(&mut m, 0x7d, &[0x4b]);
        assert_eq!(rd(&mut m, 0x7e, 1), [2]);
        wr(&mut m, 0x21, &[0x60]);
        wr(&mut m, 0x02, &[0x10]);
        assert_eq!(rd(&mut m, 0x21, 1), [0x06]);
        wr(&mut m, 0x7c, &[0x50]); wr(&mut m, 0x7d, &[0x4b]);
        assert_eq!(rd(&mut m, 0x7e, 1), [0], "soft reset clears the banks");
    }
}
