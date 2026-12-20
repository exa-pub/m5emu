//! Bosch BME280 temperature, pressure and humidity sensor (I2C 0x76 / 0x77), with the BMP280
//! (no humidity) as a variant, from the Linux driver (pinned in the README):
//!
//! - ID D0h = 60h / 58h, reset E0h (B6h), ctrl_hum F2h (osrs_h 2:0), status F3h (measuring b3),
//!   ctrl_meas F4h (osrs_t 7:5, osrs_p 4:2, mode 1:0: sleep / forced / normal), config F5h;
//!   pressure F7h..F9h and temperature FAh..FCh as 20-bit values in bits 23:4 of three bytes,
//!   most significant first, 80000h when skipped; humidity FDh/FEh, 8000h when skipped
//!   ([bmp280.h L217-L340]).
//! - Calibration: T1..T3, P1..P9 as 16-bit little-endian words from 88h, H1 at A1h, H2..H6
//!   packed in E1h..E7h ([bmp280-core.c L313-L398]); the integer compensation the driver applies
//!   ([L429-L560]).
//!
//! Raw values are found by searching the driver's compensation (all three are monotonic) for
//! the host's environment, so a driver reads back what the host set to within one step.
//!
//! Guesses: the calibration words (the datasheet example for T and P, typical H trims); a
//! forced measurement takes 10 ms and then the chip sleeps; normal mode always has fresh data;
//! the IIR filter and standby time are stored only.
//!
//! [bmp280.h L217-L340]: https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/iio/pressure/bmp280.h#L217-L340
//! [bmp280-core.c L313-L398]: https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/iio/pressure/bmp280-core.c#L313-L398
//! [L429-L560]: https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/iio/pressure/bmp280-core.c#L429-L560
use super::{Environment, EnvironmentSensor};
use crate::RegPtr;
use esp_periph::i2c::I2cDevice;

#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub enum Variant { Bme280, Bmp280 }

/// T1..T3, P1..P9 (T1 and P1 unsigned), then H1..H6.
#[derive(Clone, Copy, Debug, emu_snap::Snap)]
pub struct Calib { pub t: [i32; 3], pub p: [i64; 9], pub h1: i32, pub h2: i32, pub h3: i32, pub h4: i32, pub h5: i32, pub h6: i32 }
pub const CALIB: Calib = Calib {
    t: [27504, 26435, -1000],
    p: [36477, -10685, 3024, 2855, 140, -7, 15500, -14600, 6000],
    h1: 75, h2: 362, h3: 0, h4: 313, h5: 50, h6: 30,
};

impl Calib {
    /// bmp280_calc_t_fine
    pub fn t_fine(&self, adc_t: i32) -> i32 {
        let [t1, t2, t3] = self.t;
        let var1 = (((adc_t >> 3) - (t1 << 1)) * t2) >> 11;
        let var2 = (((((adc_t >> 4) - t1) * ((adc_t >> 4) - t1)) >> 12) * t3) >> 14;
        var1 + var2
    }
    /// bmp280_compensate_temp: 0.01 °C
    pub fn temp(&self, adc_t: i32) -> i32 { (self.t_fine(adc_t) * 5 + 128) >> 8 }
    /// bmp280_compensate_press: Pa × 256
    pub fn press(&self, adc_p: i32, t_fine: i32) -> u32 {
        let p = &self.p;
        let mut var1 = t_fine as i64 - 128000;
        let mut var2 = var1 * var1 * p[5];
        var2 += (var1 * p[4]) << 17;
        var2 += p[3] << 35;
        var1 = ((var1 * var1 * p[2]) >> 8) + ((var1 * p[1]) << 12);
        var1 = (((1i64 << 47) + var1) * p[0]) >> 33;
        if var1 == 0 { return 0; }
        let mut pr = (((1048576 - adc_p as i64) << 31) - var2) * 3125;
        pr /= var1;
        let var1 = (p[8] * (pr >> 13) * (pr >> 13)) >> 25;
        let var2 = (p[7] * pr) >> 19;
        (((pr + var1 + var2) >> 8) + (p[6] << 4)) as u32
    }
    /// bme280_compensate_humidity: %RH × 1024
    pub fn humidity(&self, adc_h: i32, t_fine: i32) -> u32 {
        let v = t_fine - 76800;
        let mut var = ((((adc_h << 14) - (self.h4 << 20) - (self.h5 * v)) + 16384) >> 15)
            * (((((((v * self.h6) >> 10) * (((v * self.h3) >> 11) + 32768)) >> 10) + 2097152) * self.h2 + 8192) >> 14);
        var -= ((((var >> 15) * (var >> 15)) >> 7) * self.h1) >> 4;
        (var.clamp(0, 419430400) >> 12) as u32
    }
}

/// The smallest `x` in `lo..=hi` with `f(x) >= target` for an increasing `f`.
fn search(lo: i32, hi: i32, target: i64, f: impl Fn(i32) -> i64) -> i32 {
    let (mut lo, mut hi) = (lo, hi);
    while lo < hi { let mid = lo + (hi - lo) / 2; if f(mid) >= target { hi = mid } else { lo = mid + 1 } }
    lo
}

#[derive(emu_snap::Snap)]
pub struct Bme280 {
    pub variant: Variant,
    pub env: Environment,
    pub calib: Calib,
    pub regs: [u8; 256],
    p: RegPtr,
    now: u64,
    busy_until: u64,
    /// raw P, T, H of the last measurement
    raw: (i32, i32, i32),
}
impl Default for Bme280 { fn default() -> Self { Self::new(Variant::Bme280) } }

impl Bme280 {
    pub fn new(variant: Variant) -> Self {
        let mut c = Bme280 { variant, env: Environment::default(), calib: CALIB, regs: [0; 256], p: RegPtr::default(), now: 0, busy_until: 0, raw: (0x80000, 0x80000, 0x8000) };
        c.reset();
        c
    }
    fn reset(&mut self) {
        self.regs = [0; 256];
        let k = self.calib;
        for (i, &t) in k.t.iter().enumerate() { self.regs[0x88 + 2 * i..0x8a + 2 * i].copy_from_slice(&(t as u16).to_le_bytes()); }
        for (i, &p) in k.p.iter().enumerate() { self.regs[0x8e + 2 * i..0x90 + 2 * i].copy_from_slice(&(p as u16).to_le_bytes()); }
        if self.variant == Variant::Bme280 {
            self.regs[0xa1] = k.h1 as u8;
            self.regs[0xe1..0xe3].copy_from_slice(&(k.h2 as i16).to_le_bytes());
            self.regs[0xe3] = k.h3 as u8;
            self.regs[0xe4] = (k.h4 >> 4) as u8;
            self.regs[0xe5] = (k.h4 & 0x0f) as u8 | ((k.h5 & 0x0f) << 4) as u8;
            self.regs[0xe6] = (k.h5 >> 4) as u8;
            self.regs[0xe7] = k.h6 as u8;
        }
        self.raw = (0x80000, 0x80000, 0x8000);
    }
    /// Raw readings for the environment with the oversampling settings now.
    fn measure(&mut self) {
        let k = self.calib;
        let meas = self.regs[0xf4];
        let adc_t = search(0, 0xfffff, (self.env.temperature as f64 * 100.0).round() as i64, |x| k.temp(x) as i64);
        let tf = k.t_fine(adc_t);
        let adc_p = search(0, 0xfffff, -((self.env.pressure as f64 * 100.0 * 256.0).round() as i64), |x| -(k.press(x, tf) as i64));
        let adc_h = search(0, 0xffff, (self.env.humidity as f64 * 1024.0).round() as i64, |x| k.humidity(x, tf) as i64);
        self.raw = (
            if meas & 0x1c != 0 { adc_p } else { 0x80000 },
            if meas & 0xe0 != 0 { adc_t } else { 0x80000 },
            if self.variant == Variant::Bme280 && self.regs[0xf2] & 7 != 0 { adc_h } else { 0x8000 },
        );
    }
    fn reg(&mut self, r: u8) -> u8 {
        if self.regs[0xf4] & 3 == 3 && r == 0xf7 { self.measure(); }
        let (p, t, h) = self.raw;
        let b20 = |v: i32, i: u8| [(v >> 12) as u8, (v >> 4) as u8, ((v & 0x0f) << 4) as u8][i as usize];
        match r {
            0xd0 => if self.variant == Variant::Bme280 { 0x60 } else { 0x58 },
            0xf3 => if self.now < self.busy_until { 0x08 } else { 0 },
            0xf7..=0xf9 => b20(p, r - 0xf7),
            0xfa..=0xfc => b20(t, r - 0xfa),
            0xfd | 0xfe if self.variant == Variant::Bme280 => (h as u16).to_be_bytes()[(r - 0xfd) as usize],
            0xfd | 0xfe => 0,
            _ => self.regs[r as usize],
        }
    }
    fn set_reg(&mut self, r: u8, v: u8) {
        match r {
            0xe0 => if v == 0xb6 { self.reset(); },
            0xf2 if self.variant == Variant::Bme280 => self.regs[0xf2] = v & 7,
            0xf4 => {
                self.regs[0xf4] = v;
                match v & 3 {
                    1 | 2 => { self.measure(); self.busy_until = self.now + 10_000_000; self.regs[0xf4] = v & !3; }
                    3 => self.measure(),
                    _ => {}
                }
            }
            0xf5 => self.regs[0xf5] = v,
            _ => {}
        }
    }
}

impl I2cDevice for Bme280 {
    fn start(&mut self, read: bool) -> bool { self.p.start(read); true }
    fn write(&mut self, b: u8) -> bool {
        if let Some(r) = self.p.write(b) { self.set_reg(r, b); self.p.ptr = r.wrapping_add(1); }
        true
    }
    fn read(&mut self) -> u8 { let r = self.p.ptr; self.p.ptr = r.wrapping_add(1); self.reg(r) }
}

impl EnvironmentSensor for Bme280 {
    fn set_environment(&mut self, e: Environment) { self.env = e; }
    fn environment(&self) -> Environment { self.env }
    fn advance(&mut self, now: u64) { self.now = now; }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn wr(c: &mut Bme280, r: u8, v: u8) { c.start(false); c.write(r); c.write(v); c.stop(); }
    fn rd(c: &mut Bme280, r: u8, n: usize) -> Vec<u8> { c.start(false); c.write(r); c.start(true); let v = (0..n).map(|_| c.read()).collect(); c.stop(); v }

    #[test]
    fn linux_probe_calibration_and_readings() {
        let mut c = Bme280::new(Variant::Bme280);
        c.set_environment(Environment { temperature: 21.37, humidity: 48.5, pressure: 996.4, gas: 0.0 });
        // probe: id, soft reset, calibration as bmp280_read_calib / bme280_read_calib decode it
        assert_eq!(rd(&mut c, 0xd0, 1), [0x60]);
        wr(&mut c, 0xe0, 0xb6);
        let b = rd(&mut c, 0x88, 24);
        let w = |i: usize| u16::from_le_bytes([b[2 * i], b[2 * i + 1]]) as i32;
        let t = [w(0), w(1) as i16 as i32, w(2) as i16 as i32];
        let p: Vec<i64> = (0..9).map(|i| if i == 0 { w(3) as i64 } else { w(3 + i) as i16 as i64 }).collect();
        let h1 = rd(&mut c, 0xa1, 1)[0] as i32;
        let hb = rd(&mut c, 0xe1, 7);
        let tmp1 = i16::from_be_bytes([hb[3], hb[4]]) as i32;
        let h4 = (((tmp1 >> 8) & 0xff) << 4 | (tmp1 & 0x0f)) << 20 >> 20;
        let h5 = (u16::from_le_bytes([hb[4], hb[5]]) as i16 as i32) >> 4;
        let k = Calib { t, p: p.try_into().unwrap(), h1, h2: i16::from_le_bytes([hb[0], hb[1]]) as i32, h3: hb[2] as i32, h4, h5, h6: hb[6] as i8 as i32 };
        // chip config: ctrl_hum then ctrl_meas (x1 oversampling, forced), wait, read F7h..FEh
        wr(&mut c, 0xf2, 0x01);
        wr(&mut c, 0xf4, (1 << 5) | (1 << 2) | 1);
        assert_eq!(rd(&mut c, 0xf3, 1)[0] & 0x08, 0x08, "measuring");
        c.advance(12_000_000);
        let d = rd(&mut c, 0xf7, 8);
        let be20 = |i: usize| ((d[i] as i32) << 12) | ((d[i + 1] as i32) << 4) | (d[i + 2] as i32 >> 4);
        let (adc_p, adc_t, adc_h) = (be20(0), be20(3), u16::from_be_bytes([d[6], d[7]]) as i32);
        let tf = k.t_fine(adc_t);
        assert!((k.temp(adc_t) - 2137).abs() <= 1, "{}", k.temp(adc_t));
        assert!(((k.press(adc_p, tf) as f64 / 256.0) - 99640.0).abs() < 2.0, "{}", k.press(adc_p, tf) as f64 / 256.0);
        assert!(((k.humidity(adc_h, tf) as f64 / 1024.0) - 48.5).abs() < 0.05);
    }

    #[test]
    fn the_bmp280_has_no_humidity_and_skips_what_is_off() {
        let mut c = Bme280::new(Variant::Bmp280);
        assert_eq!(rd(&mut c, 0xd0, 1), [0x58]);
        wr(&mut c, 0xf4, (1 << 5) | 3);                                        // temperature only, normal
        let d = rd(&mut c, 0xf7, 6);
        assert_eq!(&d[..3], &[0x80, 0x00, 0x00], "pressure skipped");
        assert_ne!(&d[3..], &[0x80, 0x00, 0x00]);
    }
}
