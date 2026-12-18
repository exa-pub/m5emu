//! Texas Instruments INA226 current, voltage and power monitor (I2C 0x40..0x4F), from the Linux
//! driver and M5Unified (pinned in the README). Registers are 16 bits, most significant byte
//! first: configuration 00h, shunt voltage 01h (2.5 µV per step, signed), bus voltage 02h
//! (1.25 mV per step), power 03h (25 current steps), current 04h, calibration 05h,
//! mask/enable 06h, alert limit 07h, manufacturer ID FEh (5449h), die ID FFh (2260h)
//! ([ina2xx.c L29-L38], [L186-L193], [INA226_Class.inl L23-L73]).
//!
//! Current = shunt × calibration / 2048 ([ina2xx.c L188], calibration_value 2048), power =
//! current × bus / 20000 — the factor that makes one power step 25 current steps. Both are 0
//! until firmware writes a calibration, as M5Unified does ([INA226_Class.inl L38]).
//!
//! The board says what is measured (`set_channel`). Guesses: the configuration resets to
//! 4127h; conversions are always complete (mask/enable reads CVRF, bit 3, set) and averaging
//! and conversion times do not delay them; the alert output is not modelled.
//!
//! [ina2xx.c L29-L38]: https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/hwmon/ina2xx.c#L29-L38
//! [L186-L193]: https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/hwmon/ina2xx.c#L186-L193
//! [ina2xx.c L188]: https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/hwmon/ina2xx.c#L188
//! [INA226_Class.inl L23-L73]: https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/power/INA226_Class.inl#L23-L73
//! [INA226_Class.inl L38]: https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/power/INA226_Class.inl#L38
use crate::RegPtr;
use esp_periph::i2c::I2cDevice;

#[derive(emu_snap::Snap)]
pub struct Ina226 {
    pub config: u16,
    pub calibration: u16,
    pub mask_enable: u16,
    pub alert_limit: u16,
    /// what is measured: the bus voltage, mV, and the voltage across the shunt, µV
    pub bus_mv: f64,
    pub shunt_uv: f64,
    p: RegPtr,
    high: Option<u8>,
    low_next: bool,
}
impl Default for Ina226 { fn default() -> Self { Self::new() } }

impl Ina226 {
    pub fn new() -> Self { Ina226 { config: 0x4127, calibration: 0, mask_enable: 0, alert_limit: 0, bus_mv: 0.0, shunt_uv: 0.0, p: RegPtr::default(), high: None, low_next: false } }
    /// The bus at `bus_mv` with `ma` through a shunt of `milliohm`.
    pub fn set_channel(&mut self, bus_mv: f64, ma: f64, milliohm: f64) { self.bus_mv = bus_mv; self.shunt_uv = ma * milliohm; }
    fn shunt_raw(&self) -> i16 { (self.shunt_uv / 2.5).round().clamp(-32768.0, 32767.0) as i16 }
    fn bus_raw(&self) -> u16 { (self.bus_mv / 1.25).round().clamp(0.0, 32767.0) as u16 }
    fn current_raw(&self) -> i16 { (self.shunt_raw() as i64 * self.calibration as i64 / 2048).clamp(-32768, 32767) as i16 }
    pub fn reg(&self, r: u8) -> u16 {
        match r {
            0x00 => self.config,
            0x01 => self.shunt_raw() as u16,
            0x02 => self.bus_raw(),
            0x03 => ((self.current_raw() as i64).abs() * self.bus_raw() as i64 / 20000).min(65535) as u16,
            0x04 => self.current_raw() as u16,
            0x05 => self.calibration,
            0x06 => self.mask_enable | 0x0008,
            0x07 => self.alert_limit,
            0xfe => 0x5449,
            0xff => 0x2260,
            _ => 0,
        }
    }
    fn set_reg(&mut self, r: u8, v: u16) {
        match r {
            0x00 => if v & 0x8000 != 0 { let (b, s) = (self.bus_mv, self.shunt_uv); *self = Self::new(); self.bus_mv = b; self.shunt_uv = s; } else { self.config = v },
            0x05 => self.calibration = v & 0x7fff,
            0x06 => self.mask_enable = v & 0xfc03,
            0x07 => self.alert_limit = v,
            _ => {}
        }
    }
}

impl I2cDevice for Ina226 {
    fn start(&mut self, read: bool) -> bool { self.p.start(read); self.high = None; self.low_next = false; true }
    fn write(&mut self, b: u8) -> bool {
        if let Some(r) = self.p.write(b) {
            match self.high.take() { None => self.high = Some(b), Some(h) => self.set_reg(r, u16::from_be_bytes([h, b])) }
        }
        true
    }
    fn read(&mut self) -> u8 { let v = self.reg(self.p.ptr).to_be_bytes()[self.low_next as usize]; self.low_next = !self.low_next; v }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rd(d: &mut Ina226, r: u8) -> u16 { d.start(false); d.write(r); d.start(true); let v = u16::from_be_bytes([d.read(), d.read()]); d.stop(); v }
    fn wr(d: &mut Ina226, r: u8, v: u16) { d.start(false); d.write(r); for b in v.to_be_bytes() { d.write(b); } d.stop(); }

    #[test]
    fn m5unified_begin_config_and_readings() {
        let mut d = Ina226::new();
        assert_eq!(rd(&mut d, 0xff), 0x2260, "begin(): die id");
        // config(): 2 A expected through 10 mΩ → current_LSB = 2 / 32768, cal = 0.00512 / (LSB · R)
        wr(&mut d, 0x00, 0x4527);
        let lsb = 2.0f64 / 32768.0;
        let cal = (0.00512 / (lsb * 0.010)) as u16;
        wr(&mut d, 0x05, cal);
        d.set_channel(5000.0, 1000.0, 10.0);
        assert!((rd(&mut d, 0x02) as i16 as f64 * 0.00125 - 5.0).abs() < 1e-3, "getBusVoltage");
        assert!((rd(&mut d, 0x01) as i16 as f64 * 0.0000025 - 0.010).abs() < 1e-6, "getShuntVoltage");
        let a = rd(&mut d, 0x04) as i16 as f64 * lsb;
        assert!((a - 1.0).abs() < 0.002, "getShuntCurrent {a}");
        let w = rd(&mut d, 0x03) as i16 as f64 * lsb * 25.0;
        assert!((w - 5.0).abs() < 0.01, "getPower {w}");
        d.set_channel(5000.0, -500.0, 10.0);
        assert!((rd(&mut d, 0x04) as i16 as f64 * lsb + 0.5).abs() < 0.002, "signed");
    }
}
