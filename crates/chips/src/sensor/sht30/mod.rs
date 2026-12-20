//! Sensirion SHT30 / SHT31 / SHT35 (SHT3x-DIS) temperature and humidity sensors, I2C 0x44 or
//! 0x45, from the Linux driver and the SHT3x library M5EPD carries (pinned in the README):
//!
//! - Two-byte commands, most significant byte first: single shots with clock stretching
//!   2C06h / 2C0Dh / 2C10h (high / medium / low repeatability) and without 2400h / 240Bh /
//!   2416h, soft reset 30A2h, read status F32Dh, clear status 3041h, heater 306Dh / 3066h
//!   ([sht3x.c L32-L66]).
//! - The reply is two 16-bit words, each followed by a CRC-8 (polynomial 31h, init FFh):
//!   T = -45 + 175 · S / 65535 °C, RH = 100 · S / 65535 % ([sht3x.c L139-L162], M5EPD
//!   `SHT3x::GetTemperature`).
//! - A high-repeatability measurement takes up to 15 ms, medium 6 ms, low 4 ms ([sht3x.c
//!   L113-L118]). Without clock stretching a read before the result is ready is not
//!   acknowledged.
//!
//! Guesses: with clock stretching the result is there at once (the bus model does not hold SCL,
//! so the time of the stretch is not charged); the status register reads 0; the heater does not
//! warm what the sensor reports.
//!
//! [sht3x.c L32-L66]: https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/hwmon/sht3x.c#L32-L66
//! [sht3x.c L113-L118]: https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/hwmon/sht3x.c#L113-L118
//! [sht3x.c L139-L162]: https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/hwmon/sht3x.c#L139-L162
use super::{word, Environment, EnvironmentSensor};
use esp_periph::i2c::I2cDevice;

#[derive(emu_snap::Snap)]
pub struct Sht3x {
    pub env: Environment,
    now: u64,
    cmd: Vec<u8>,
    out: Vec<u8>,
    ready_at: u64,
    pos: usize,
    pub measurements: u64,
}
impl Default for Sht3x { fn default() -> Self { Self::new() } }

impl Sht3x {
    pub fn new() -> Self { Sht3x { env: Environment::default(), now: 0, cmd: Vec::new(), out: Vec::new(), ready_at: 0, pos: 0, measurements: 0 } }
    fn raw_t(&self) -> u16 { ((self.env.temperature as f64 + 45.0) / 175.0 * 65535.0).round().clamp(0.0, 65535.0) as u16 }
    fn raw_rh(&self) -> u16 { (self.env.humidity as f64 / 100.0 * 65535.0).round().clamp(0.0, 65535.0) as u16 }
    fn command(&mut self, c: u16) {
        let ns = match c {
            0x2c06 | 0x2c0d | 0x2c10 => 0,
            0x2400 => 15_000_000, 0x240b => 6_000_000, 0x2416 => 4_000_000,
            0xf32d => { self.out = word(0).to_vec(); self.pos = 0; self.ready_at = self.now; return; }
            0x30a2 => { self.out.clear(); return; }
            _ => return,
        };
        self.measurements += 1;
        self.out = [word(self.raw_t()), word(self.raw_rh())].concat();
        self.ready_at = self.now + ns;
        self.pos = 0;
    }
}

impl I2cDevice for Sht3x {
    fn start(&mut self, read: bool) -> bool {
        if read { !self.out.is_empty() && self.now >= self.ready_at } else { self.cmd.clear(); true }
    }
    fn write(&mut self, b: u8) -> bool {
        self.cmd.push(b);
        if self.cmd.len() == 2 { let c = u16::from_be_bytes([self.cmd[0], self.cmd[1]]); self.command(c); }
        true
    }
    fn read(&mut self) -> u8 { let v = self.out.get(self.pos).copied().unwrap_or(0xff); self.pos += 1; v }
}

impl EnvironmentSensor for Sht3x {
    fn set_environment(&mut self, e: Environment) { self.env = e; }
    fn environment(&self) -> Environment { self.env }
    fn advance(&mut self, now: u64) { self.now = now; }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sensor::crc8;
    fn rd(c: &mut Sht3x, n: usize) -> Option<Vec<u8>> { if !c.start(true) { return None; } let v = (0..n).map(|_| c.read()).collect(); c.stop(); Some(v) }
    fn send(c: &mut Sht3x, b: &[u8]) { c.start(false); for &x in b { c.write(x); } c.stop(); }

    #[test]
    fn m5epd_measurement_with_clock_stretching() {
        let mut c = Sht3x::new();
        c.set_environment(Environment { temperature: 26.5, humidity: 55.0, ..Environment::default() });
        send(&mut c, &[0x2c, 0x06]);
        let b = rd(&mut c, 6).unwrap();
        assert_eq!((crc8(&b[..2]), crc8(&b[3..5])), (b[2], b[5]));
        let t = u16::from_be_bytes([b[0], b[1]]) as f32 * 175.0 / 65535.0 - 45.0;
        let rh = u16::from_be_bytes([b[3], b[4]]) as f32 * 100.0 / 65535.0;
        assert!((t - 26.5).abs() < 0.01 && (rh - 55.0).abs() < 0.01, "{t} °C, {rh} %");
    }

    #[test]
    fn without_stretching_the_read_waits_for_the_conversion() {
        let mut c = Sht3x::new();
        send(&mut c, &[0x24, 0x00]);
        assert!(rd(&mut c, 6).is_none());
        c.advance(16_000_000);
        assert!(rd(&mut c, 6).is_some());
    }
}
