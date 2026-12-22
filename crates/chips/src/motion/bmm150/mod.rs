//! Bosch BMM150 three-axis magnetometer (I2C 0x10..0x13), from Bosch's SensorAPI and M5Unified
//! (pinned in the README):
//!
//! - CHIP_ID 40h = 32h; data 42h..49h: X and Y 13 bits (LSB bits 7:3), Z 15 bits (bits 7:1),
//!   RHALL 14 bits (bits 7:2) with DRDY in bit 0 of 48h; interrupt status 4Ah; power control
//!   4Bh (bit 0 power, 82h soft reset); op mode 4Ch (ODR 5:3 = 10/2/6/8/15/20/25/30 Hz, mode 2:1
//!   = normal / forced / – / sleep); repetitions 51h/52h; trim registers 5Dh..71h
//!   ([bmm150_defs.h L148-L241], [L295-L315], [bmm150.c L921-L960], [L1199-L1242]).
//! - Drivers set the power bit first, wait 3 ms, then read the ID ([bmm150.c L570-L595]);
//!   M5Unified writes 83h to 4Bh, then 38h to 4Ch (normal, 30 Hz), and polls DRDY
//!   ([BMM150_Class.inl L27-L36], [L65-L78]).
//!
//! The host's field (µT) becomes raw counts through the inverse of Bosch's compensation with
//! this chip's trim values and RHALL equal to dig_xyz1, which makes the temperature term
//! vanish ([bmm150.c L1608-L1700]); the trims are chosen so that the raw counts are also about
//! 0.3 µT each, the scale M5Unified applies without compensation (4912 / 32760 × 2, ×10 in its
//! units; [BMM150_Class.inl L80-L84]).
//!
//! Guesses: the trim values; registers read 00h while suspended (power bit clear) except 4Bh;
//! DRDY clears when the data are read from 42h; a forced measurement completes at once and returns the
//! chip to sleep; interrupts and thresholds are not modelled.
//!
//! The self-tests as Bosch's driver runs them ([bmm150.c L1905-L2163]): bit 0 of 4Ch in sleep mode
//! clears itself when the normal test is over and leaves a pass in bit 0 of 42h, 44h and 46h;
//! with 11b or 10b in bits 7:6 a current through the coil shifts Z up or down (the driver takes
//! 180..240 µT between the two; 105 µT each way is a guess).
//!
//! [bmm150_defs.h L148-L241]: https://github.com/boschsensortec/BMM150_SensorAPI/blob/0dce0617873cda1f6d51f6b7b961fdc2641e0c7c/bmm150_defs.h#L148-L241
//! [L295-L315]: https://github.com/boschsensortec/BMM150_SensorAPI/blob/0dce0617873cda1f6d51f6b7b961fdc2641e0c7c/bmm150_defs.h#L295-L315
//! [bmm150.c L921-L960]: https://github.com/boschsensortec/BMM150_SensorAPI/blob/0dce0617873cda1f6d51f6b7b961fdc2641e0c7c/bmm150.c#L921-L960
//! [L1199-L1242]: https://github.com/boschsensortec/BMM150_SensorAPI/blob/0dce0617873cda1f6d51f6b7b961fdc2641e0c7c/bmm150.c#L1199-L1242
//! [bmm150.c L570-L595]: https://github.com/boschsensortec/BMM150_SensorAPI/blob/0dce0617873cda1f6d51f6b7b961fdc2641e0c7c/bmm150.c#L570-L595
//! [bmm150.c L1608-L1700]: https://github.com/boschsensortec/BMM150_SensorAPI/blob/0dce0617873cda1f6d51f6b7b961fdc2641e0c7c/bmm150.c#L1608-L1700
//! [bmm150.c L1905-L2163]: https://github.com/boschsensortec/BMM150_SensorAPI/blob/0dce0617873cda1f6d51f6b7b961fdc2641e0c7c/bmm150.c#L1905-L2163
//! [BMM150_Class.inl L27-L36]: https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/imu/BMM150_Class.inl#L27-L36
//! [L65-L78]: https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/imu/BMM150_Class.inl#L65-L78
//! [BMM150_Class.inl L80-L84]: https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/imu/BMM150_Class.inl#L80-L84
use super::Magnetometer;
use crate::RegPtr;
use esp_periph::i2c::I2cDevice;

/// Trim values (guesses): dig_x1, dig_y1, dig_x2, dig_y2, dig_z1, dig_z2, dig_z3, dig_z4, dig_xy1, dig_xy2, dig_xyz1.
#[derive(Clone, Copy, Debug, emu_snap::Snap)]
pub struct Trim { pub x1: i8, pub y1: i8, pub x2: i8, pub y2: i8, pub z1: u16, pub z2: i16, pub z3: i16, pub z4: i16, pub xy1: u8, pub xy2: i8, pub xyz1: u16 }
pub const TRIM: Trim = Trim { x1: 0, y1: 0, x2: -6, y2: -6, z1: 32768, z2: 827, z3: 0, z4: 0, xy1: 29, xy2: -3, xyz1: 6000 };

#[derive(emu_snap::Snap)]
pub struct Bmm150 {
    pub regs: [u8; 0x80],
    p: RegPtr,
    pub field_ut: [f32; 3],
    pub trim: Trim,
    now: u64,
    next_sample: u64,
    data: [u8; 8],
}
impl Default for Bmm150 { fn default() -> Self { Self::new() } }

impl Bmm150 {
    pub fn new() -> Self {
        let mut c = Bmm150 { regs: [0; 0x80], p: RegPtr::default(), field_ut: [20.0, 0.0, -40.0], trim: TRIM, now: 0, next_sample: 0, data: [0; 8] };
        c.load_trim();
        c
    }
    fn load_trim(&mut self) {
        let t = self.trim;
        self.regs[0x5d] = t.x1 as u8; self.regs[0x5e] = t.y1 as u8;
        self.regs[0x62..0x64].copy_from_slice(&t.z4.to_le_bytes());
        self.regs[0x64] = t.x2 as u8; self.regs[0x65] = t.y2 as u8;
        self.regs[0x68..0x6a].copy_from_slice(&t.z2.to_le_bytes());
        self.regs[0x6a..0x6c].copy_from_slice(&t.z1.to_le_bytes());
        self.regs[0x6c..0x6e].copy_from_slice(&(t.xyz1 & 0x7fff).to_le_bytes());
        self.regs[0x6e..0x70].copy_from_slice(&t.z3.to_le_bytes());
        self.regs[0x70] = t.xy2 as u8; self.regs[0x71] = t.xy1;
    }
    fn reset(&mut self) { let (f, t, now) = (self.field_ut, self.trim, self.now); *self = Self::new(); self.field_ut = f; self.trim = t; self.now = now; self.regs[0x4b] = 0x01; self.regs[0x4c] = 0x06; }
    fn powered(&self) -> bool { self.regs[0x4b] & 0x01 != 0 }
    fn mode(&self) -> u8 { (self.regs[0x4c] >> 1) & 3 }
    fn odr_hz(&self) -> f64 { [10.0, 2.0, 6.0, 8.0, 15.0, 20.0, 25.0, 30.0][((self.regs[0x4c] >> 3) & 7) as usize] }
    /// Raw counts the field gives with RHALL = dig_xyz1 (Bosch's compensation, inverted).
    pub fn raw(&self) -> [i16; 3] {
        let t = self.trim;
        let xy = |ut: f32, d1: i8, d2: i8| ((ut as f64 * 16.0 - d1 as f64 * 8.0) * 8192.0 / (256.0 * (d2 as f64 + 160.0))).round().clamp(-4095.0, 4095.0) as i16;
        let z4 = t.z2 as f64 + t.z1 as f64 * t.xyz1 as f64 / 32768.0;
        let coil = match self.regs[0x4c] >> 6 { 3 => 105.0, 2 => -105.0, _ => 0.0 };
        let z = ((self.field_ut[2] + coil) as f64 * 16.0 * 4.0 * z4 / 131072.0 + t.z4 as f64).round().clamp(-16383.0, 16383.0) as i16;
        [xy(self.field_ut[0], t.x1, t.x2), xy(self.field_ut[1], t.y1, t.y2), z]
    }
    fn sample(&mut self) {
        let [x, y, z] = self.raw();
        let rh = self.trim.xyz1 & 0x3fff;
        let xw = (x as u16) << 3; let yw = (y as u16) << 3; let zw = (z as u16) << 1;
        self.data = [xw as u8, (xw >> 8) as u8, yw as u8, (yw >> 8) as u8, zw as u8, (zw >> 8) as u8, ((rh << 2) as u8) | 0x01, (rh >> 6) as u8];
    }
    fn update(&mut self) {
        if self.powered() && self.mode() == 0 && self.now >= self.next_sample {
            self.sample();
            let period = (1e9 / self.odr_hz()) as u64;
            self.next_sample = self.now + period;
        }
    }
    fn reg(&mut self, r: u8) -> u8 {
        if !self.powered() { return if r == 0x4b { self.regs[0x4b] } else { 0 }; }
        self.update();
        match r {
            0x40 => 0x32,
            0x42..=0x49 => { let v = self.data[(r - 0x42) as usize]; if r == 0x42 { self.data[6] &= !0x01; } v }
            _ => self.regs[(r & 0x7f) as usize],
        }
    }
    fn set_reg(&mut self, r: u8, v: u8) {
        match r {
            0x4b => { if v & 0x82 == 0x82 { self.reset(); } self.regs[0x4b] = v & 0x01; if v & 0x01 != 0 && self.regs[0x4c] == 0 { self.regs[0x4c] = 0x06; } }
            0x4c if self.powered() => {
                self.regs[0x4c] = v;
                if v & 0x01 != 0 && self.mode() == 3 { self.regs[0x4c] &= !0x01; for i in [0, 2, 4] { self.data[i] |= 0x01; } }
                if self.mode() == 1 { self.sample(); self.regs[0x4c] = (v & !0x06) | 0x06; }
                if self.mode() == 0 { self.next_sample = self.now + (1e9 / self.odr_hz()) as u64; }
            }
            0x4d..=0x52 if self.powered() => self.regs[r as usize] = v,
            _ => {}
        }
    }
}

impl I2cDevice for Bmm150 {
    fn start(&mut self, read: bool) -> bool { self.p.start(read); true }
    fn write(&mut self, b: u8) -> bool {
        if let Some(r) = self.p.write(b) { self.set_reg(r, b); self.p.ptr = r.wrapping_add(1); }
        true
    }
    fn read(&mut self) -> u8 { let r = self.p.ptr; self.p.ptr = r.wrapping_add(1); self.reg(r) }
}

impl Magnetometer for Bmm150 {
    fn set_field(&mut self, ut: [f32; 3]) { self.field_ut = ut; }
    fn field(&self) -> [f32; 3] { self.field_ut }
    fn advance(&mut self, now: u64) { self.now = now; }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn wr(c: &mut Bmm150, r: u8, v: u8) { c.start(false); c.write(r); c.write(v); c.stop(); }
    fn rd(c: &mut Bmm150, r: u8, n: usize) -> Vec<u8> { c.start(false); c.write(r); c.start(true); let v = (0..n).map(|_| c.read()).collect(); c.stop(); v }

    /// bmm150_read_mag_data and the floating-point compensate_x/y/z of Bosch's SensorAPI,
    /// with the trims as read_trim_registers decodes them.
    fn bosch(c: &mut Bmm150) -> [f32; 3] {
        let t1 = rd(c, 0x5d, 2); let tz = rd(c, 0x62, 4); let txy = rd(c, 0x68, 10);
        let (x1, y1, x2, y2) = (t1[0] as i8 as f32, t1[1] as i8 as f32, tz[2] as i8 as f32, tz[3] as i8 as f32);
        let z1 = u16::from_le_bytes([txy[2], txy[3]]) as f32; let z2 = i16::from_le_bytes([txy[0], txy[1]]) as f32;
        let z3 = i16::from_le_bytes([txy[6], txy[7]]) as f32; let z4 = i16::from_le_bytes([tz[0], tz[1]]) as f32;
        let (xy1, xy2) = (txy[9] as f32, txy[8] as i8 as f32);
        let xyz1 = (((txy[5] & 0x7f) as u16) << 8 | txy[4] as u16) as f32;
        let d = rd(c, 0x42, 8);
        let rx = ((d[1] as i8 as i16) * 32 | (d[0] >> 3) as i16) as f32;
        let ry = ((d[3] as i8 as i16) * 32 | (d[2] >> 3) as i16) as f32;
        let rz = ((d[5] as i8 as i16) * 128 | (d[4] >> 1) as i16) as f32;
        let rh = ((d[7] as u16) << 6 | (d[6] >> 2) as u16) as f32;
        let xy = |raw: f32, d1: f32, d2: f32| {
            let r = xyz1 * 16384.0 / rh - 16384.0;
            let p2 = xy2 * (r * r / 268435456.0) + r * xy1 / 16384.0;
            ((raw * ((p2 + 256.0) * (d2 + 160.0))) / 8192.0 + d1 * 8.0) / 16.0
        };
        let z = ((rz - z4) * 131072.0 - z3 * (rh - xyz1)) / ((z2 + z1 * rh / 32768.0) * 4.0) / 16.0;
        [xy(rx, x1, x2), xy(ry, y1, y2), z]
    }

    #[test]
    fn bosch_init_and_compensated_data() {
        let mut c = Bmm150::new();
        c.set_field([25.0, -12.5, -42.0]);
        assert_eq!(rd(&mut c, 0x40, 1), [0x00], "suspended");
        // bmm150_init: power control bit, 3 ms, chip id; then normal mode
        wr(&mut c, 0x4b, 0x01);
        c.advance(3_000_000);
        assert_eq!(rd(&mut c, 0x40, 1), [0x32]);
        wr(&mut c, 0x4c, 0x00);
        c.advance(200_000_000);
        let f = bosch(&mut c);
        for (got, want) in f.iter().zip([25.0, -12.5, -42.0]) { assert!((got - want).abs() < 0.35, "{f:?}"); }
    }

    /// bmm150.c L1905-L2163: the normal test's bits, and 180..240 µT between the coil's currents.
    #[test]
    fn bosch_self_tests_pass() {
        let mut c = Bmm150::new();
        wr(&mut c, 0x4b, 0x01);
        wr(&mut c, 0x4c, 0x07);
        assert_eq!(rd(&mut c, 0x4c, 1)[0] & 1, 0, "the bit clears itself");
        let d = rd(&mut c, 0x42, 5);
        assert_eq!((d[0] & 1, d[2] & 1, d[4] & 1), (1, 1, 1));
        let mut z = |bits: u8| { wr(&mut c, 0x4c, bits | 0x02); bosch(&mut c)[2] };
        let diff = z(0xc0) - z(0x80);
        assert!(diff > 180.0 && diff < 240.0, "{diff}");
    }

    #[test]
    fn m5unified_begin_and_raw_read() {
        let mut c = Bmm150::new();
        c.set_field([30.0, 0.0, -45.0]);
        wr(&mut c, 0x4b, 0x83);
        wr(&mut c, 0x4c, 0x38);
        c.advance(40_000_000);
        assert_eq!(rd(&mut c, 0x48, 1)[0] & 1, 1, "DRDY");
        let b = rd(&mut c, 0x42, 6);
        let w = |i: usize| i16::from_le_bytes([b[i], b[i + 1]]);
        let res = 10.0f32 * 4912.0 / 32760.0;
        let (x, z) = ((w(0) >> 2) as f32 * res / 10.0, (w(4) as u16 & 0xfffe) as i16 as f32 * res / 10.0);
        assert!((x - 30.0).abs() < 0.5 && (z + 45.0).abs() < 0.5, "{x} {z}");
        assert_eq!(rd(&mut c, 0x48, 1)[0] & 1, 0, "read: DRDY clear until the next sample");
    }
}
