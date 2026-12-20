//! Aosong AHT20 temperature and humidity sensor (I2C 0x38), with the AHT30 that speaks the same
//! protocol as a variant, from the Linux driver, esp-iot-solution and esp-bsp (pinned in the
//! READMEs):
//!
//! - No registers: a write is a command — initialise BEh 08h 00h (AHT10: E1h), trigger a
//!   measurement ACh 33h 00h, soft reset BAh ([aht10.c L29-L47], [L111-L134], [L172-L183]).
//! - A read returns the status byte (busy b7, calibrated b3; esp-iot-solution also wants b4,
//!   "CRC ok"), then 20 bits of humidity and 20 bits of temperature in five bytes, then a
//!   CRC-8 (polynomial 31h, init FFh) over the six ([aht20.c L66-L94], [aht30.c L89-L99]).
//!   RH = 100 · S / 2^20 %, T = 200 · S / 2^20 − 50 °C.
//! - A measurement takes about 80 ms ([aht10.c L29]); esp-iot-solution reads after 100 ms,
//!   esp-bsp polls the busy bit every 10 ms ([aht30.c L74-L87]).
//!
//! Guesses: a fresh chip reads status 18h (calibrated, b4 set); the initialise command takes
//! 10 ms and a soft reset 20 ms, both reading busy meanwhile; the measured values are taken when
//! the conversion ends; the AHT30 behaves the same as the AHT20.
//!
//! [aht10.c L29]: https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/hwmon/aht10.c#L29
//! [aht10.c L29-L47]: https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/hwmon/aht10.c#L29-L47
//! [L111-L134]: https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/hwmon/aht10.c#L111-L134
//! [L172-L183]: https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/hwmon/aht10.c#L172-L183
//! [aht20.c L66-L94]: https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/sensors/humiture/aht20/aht20.c#L66-L94
//! [aht30.c L74-L87]: https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/sensors/aht30/aht30.c#L74-L87
//! [aht30.c L89-L99]: https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/sensors/aht30/aht30.c#L89-L99
use super::{crc8, Environment, EnvironmentSensor};
use esp_periph::i2c::I2cDevice;

#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub enum Variant { Aht20, Aht30 }

#[derive(emu_snap::Snap)]
pub struct Aht20 {
    pub variant: Variant,
    pub env: Environment,
    pub status: u8,
    now: u64,
    busy_until: u64,
    /// a measurement completes when `busy_until` passes
    measuring: bool,
    data: [u8; 5],
    cmd: Vec<u8>,
    pos: usize,
    pub measurements: u64,
}
impl Default for Aht20 { fn default() -> Self { Self::new(Variant::Aht20) } }

impl Aht20 {
    pub fn new(variant: Variant) -> Self {
        Aht20 { variant, env: Environment::default(), status: 0x18, now: 0, busy_until: 0, measuring: false, data: [0; 5], cmd: Vec::new(), pos: 0, measurements: 0 }
    }
    fn busy(&self) -> bool { self.now < self.busy_until }
    fn finish(&mut self) {
        if self.measuring && !self.busy() {
            self.measuring = false;
            let h = ((self.env.humidity as f64 / 100.0 * 1048576.0).round()).clamp(0.0, 1048575.0) as u32;
            let t = (((self.env.temperature as f64 + 50.0) / 200.0 * 1048576.0).round()).clamp(0.0, 1048575.0) as u32;
            self.data = [(h >> 12) as u8, (h >> 4) as u8, ((h << 4) as u8 & 0xf0) | ((t >> 16) as u8 & 0x0f), (t >> 8) as u8, t as u8];
        }
    }
    fn frame(&self) -> [u8; 7] {
        let s = self.status | if self.busy() { 0x80 } else { 0 };
        let mut f = [s, self.data[0], self.data[1], self.data[2], self.data[3], self.data[4], 0];
        f[6] = crc8(&f[..6]);
        f
    }
    fn command(&mut self) {
        match self.cmd.first() {
            Some(0xac) => { self.measuring = true; self.busy_until = self.now + 80_000_000; self.measurements += 1; }
            Some(0xbe) | Some(0xe1) => { self.status |= 0x08; self.busy_until = self.now + 10_000_000; }
            Some(0xba) => { self.status = 0x18; self.measuring = false; self.busy_until = self.now + 20_000_000; }
            _ => {}
        }
    }
}

impl I2cDevice for Aht20 {
    fn start(&mut self, read: bool) -> bool {
        if !self.cmd.is_empty() { self.command(); self.cmd.clear(); }
        if read { self.finish(); self.pos = 0; }
        true
    }
    fn write(&mut self, b: u8) -> bool { self.cmd.push(b); true }
    fn read(&mut self) -> u8 { let v = self.frame().get(self.pos).copied().unwrap_or(0xff); self.pos += 1; v }
    fn stop(&mut self) { if !self.cmd.is_empty() { self.command(); self.cmd.clear(); } }
}

impl EnvironmentSensor for Aht20 {
    fn set_environment(&mut self, e: Environment) { self.env = e; }
    fn environment(&self) -> Environment { self.env }
    fn advance(&mut self, now: u64) { self.now = now; self.finish(); }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn send(c: &mut Aht20, b: &[u8]) { c.start(false); for &x in b { c.write(x); } c.stop(); }
    fn rd(c: &mut Aht20, n: usize) -> Vec<u8> { c.start(true); let v = (0..n).map(|_| c.read()).collect(); c.stop(); v }
    fn decode(b: &[u8]) -> (f32, f32) {
        // esp-bsp aht30_get_temperature_humidity_value
        let t = ((b[3] as u32 & 0x0f) << 16 | (b[4] as u32) << 8 | b[5] as u32) as f32 * 200.0 / 1048576.0 - 50.0;
        let h = ((b[1] as u32) << 12 | (b[2] as u32) << 4 | (b[3] as u32) >> 4) as f32 * 100.0 / 1048576.0;
        (t, h)
    }

    #[test]
    fn linux_init_then_measure() {
        let mut c = Aht20::new(Variant::Aht20);
        c.set_environment(Environment { temperature: 24.25, humidity: 61.5, ..Environment::default() });
        // aht10_init: {BEh, CAL_ENABLED | MODE_CYC, 0}, wait 350 ms, status not busy
        send(&mut c, &[0xbe, 0x08 | 0x20, 0x00]);
        c.advance(350_000_000);
        assert_eq!(rd(&mut c, 1)[0] & 0x80, 0);
        // aht10_read_values: ACh 33h 00h, wait 80 ms, read 7, the CRC over all seven is zero
        send(&mut c, &[0xac, 0x33, 0x00]);
        c.advance(380_000_000);
        assert_eq!(rd(&mut c, 1)[0] & 0x80, 0x80, "busy");
        c.advance(431_000_000);
        let b = rd(&mut c, 7);
        assert_eq!(crc8(&b), 0, "crc8_check");
        let (t, h) = decode(&b);
        assert!((t - 24.25).abs() < 0.001 && (h - 61.5).abs() < 0.001, "{t} {h}");
    }

    #[test]
    fn esp_iot_solution_wants_calibrated_and_crc_flags() {
        let mut c = Aht20::new(Variant::Aht30);
        send(&mut c, &[0xac, 0x33, 0x00]);
        c.advance(100_000_000);
        let s = rd(&mut c, 1)[0];
        assert!(s & 0x08 != 0 && s & 0x10 != 0 && s & 0x80 == 0);
        let b = rd(&mut c, 7);
        assert_eq!(crc8(&b[..6]), b[6]);
    }
}
