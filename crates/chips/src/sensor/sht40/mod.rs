//! Sensirion SHT4x temperature and humidity sensors (SHT40 / SHT41 / SHT45, I2C 0x44 or 0x45),
//! from the Linux driver and Sensirion's Arduino driver (pinned in the README):
//!
//! - One-byte commands: measure with high / medium / lowest precision FDh / F6h / E0h, the six
//!   heater pulses 39h 32h 2Fh 24h 1Eh 15h (each ends with a measurement), serial number 89h,
//!   soft reset 94h ([SensirionI2cSht4x.cpp L44-L54], [sht4x.c L33-L40]).
//! - The reply is two 16-bit words, each followed by a CRC-8 (polynomial 31h, init FFh):
//!   T = -45 + 175 · S / 65535 °C, RH = -6 + 125 · S / 65535 % ([SensirionI2cSht4x.cpp
//!   L68-L80], [sht4x.c L139-L158]).
//! - A high-precision measurement takes 8.2 ms ([sht4x.c L27]); Sensirion's driver waits 10 /
//!   5 / 2 ms for the three precisions and 1.1 s / 0.11 s for the long / short heater pulses
//!   ([SensirionI2cSht4x.cpp L213-L405]). A read before the result is ready is not
//!   acknowledged.
//!
//! Guesses: medium and lowest precision take 4.5 and 1.7 ms; the heater does not warm what the
//! sensor reports; the serial number is made up; humidity outside 0..100 % is not clamped by
//! the chip (drivers clamp).
//!
//! [SensirionI2cSht4x.cpp L44-L54]: https://github.com/Sensirion/arduino-i2c-sht4x/blob/1b3de6d360785cc293af35d9fcb798dd825fa4f0/src/SensirionI2cSht4x.cpp#L44-L54
//! [SensirionI2cSht4x.cpp L68-L80]: https://github.com/Sensirion/arduino-i2c-sht4x/blob/1b3de6d360785cc293af35d9fcb798dd825fa4f0/src/SensirionI2cSht4x.cpp#L68-L80
//! [SensirionI2cSht4x.cpp L213-L405]: https://github.com/Sensirion/arduino-i2c-sht4x/blob/1b3de6d360785cc293af35d9fcb798dd825fa4f0/src/SensirionI2cSht4x.cpp#L213-L405
//! [sht4x.c L27]: https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/hwmon/sht4x.c#L27
//! [sht4x.c L33-L40]: https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/hwmon/sht4x.c#L33-L40
//! [sht4x.c L139-L158]: https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/hwmon/sht4x.c#L139-L158
use super::{word, Environment, EnvironmentSensor};
use esp_periph::i2c::I2cDevice;

#[derive(emu_snap::Snap)]
pub struct Sht4x {
    pub env: Environment,
    pub serial: u32,
    now: u64,
    out: Vec<u8>,
    ready_at: u64,
    pos: usize,
    pub measurements: u64,
}
impl Default for Sht4x { fn default() -> Self { Self::new() } }

impl Sht4x {
    pub fn new() -> Self { Sht4x { env: Environment::default(), serial: 0x0e2d_4b17, now: 0, out: Vec::new(), ready_at: 0, pos: 0, measurements: 0 } }
    fn raw_t(&self) -> u16 { ((self.env.temperature as f64 + 45.0) / 175.0 * 65535.0).round().clamp(0.0, 65535.0) as u16 }
    fn raw_rh(&self) -> u16 { ((self.env.humidity as f64 + 6.0) / 125.0 * 65535.0).round().clamp(0.0, 65535.0) as u16 }
    fn reply(&mut self, words: [u16; 2], ns: u64) {
        self.out = [word(words[0]), word(words[1])].concat();
        self.ready_at = self.now + ns;
        self.pos = 0;
    }
    fn command(&mut self, c: u8) {
        let measure_ns = match c {
            0xfd => 8_200_000, 0xf6 => 4_500_000, 0xe0 => 1_700_000,
            0x39 | 0x2f | 0x1e => 1_000_000_000 + 8_200_000,
            0x32 | 0x24 | 0x15 => 100_000_000 + 8_200_000,
            0x89 => { let s = self.serial.to_be_bytes(); self.reply([u16::from_be_bytes([s[0], s[1]]), u16::from_be_bytes([s[2], s[3]])], 0); return; }
            0x94 => { self.out.clear(); return; }
            _ => return,
        };
        self.measurements += 1;
        self.reply([self.raw_t(), self.raw_rh()], measure_ns);
    }
}

impl I2cDevice for Sht4x {
    fn start(&mut self, read: bool) -> bool { if read { !self.out.is_empty() && self.now >= self.ready_at } else { true } }
    fn write(&mut self, b: u8) -> bool { self.command(b); true }
    fn read(&mut self) -> u8 { let v = self.out.get(self.pos).copied().unwrap_or(0xff); self.pos += 1; v }
}

impl EnvironmentSensor for Sht4x {
    fn set_environment(&mut self, e: Environment) { self.env = e; }
    fn environment(&self) -> Environment { self.env }
    fn advance(&mut self, now: u64) { self.now = now; }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sensor::crc8;
    fn rd(c: &mut Sht4x, n: usize) -> Option<Vec<u8>> { if !c.start(true) { return None; } let v = (0..n).map(|_| c.read()).collect(); c.stop(); Some(v) }
    fn send(c: &mut Sht4x, b: u8) { c.start(false); c.write(b); c.stop(); }

    #[test]
    fn linux_probe_and_high_precision_measurement() {
        let mut c = Sht4x::new();
        c.set_environment(Environment { temperature: 30.0, humidity: 40.0, ..Environment::default() });
        // sht4x_probe: soft reset 94h; sht4x_read_values: FDh, wait 8.2 ms + extra, read 6
        send(&mut c, 0x94);
        send(&mut c, 0xfd);
        c.advance(4_000_000);
        assert!(rd(&mut c, 6).is_none(), "not acknowledged while measuring");
        c.advance(18_200_000);
        let b = rd(&mut c, 6).unwrap();
        assert_eq!((crc8(&b[..2]), crc8(&b[3..5])), (b[2], b[5]), "the CRC checks sht4x_read_values makes");
        let t = ((21875 * u16::from_be_bytes([b[0], b[1]]) as i32) >> 13) - 45000;
        let rh = ((15625 * u16::from_be_bytes([b[3], b[4]]) as i32) >> 13) - 6000;
        assert!((t - 30000).abs() <= 3 && (rh - 40000).abs() <= 3, "{t} m°C, {rh} m%");
    }

    #[test]
    fn sensirion_serial_number() {
        let mut c = Sht4x::new();
        send(&mut c, 0x89);
        let b = rd(&mut c, 6).unwrap();
        assert_eq!(u32::from_be_bytes([b[0], b[1], b[3], b[4]]), c.serial);
    }
}
