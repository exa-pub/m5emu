//! Sensirion SHTC3 temperature and humidity sensor (I2C 0x70), and the GXHTC3 that copies it,
//! from the Linux driver and Adafruit's (pinned in the README):
//!
//! - 16-bit commands, most significant byte first: read ID EFC8h, soft reset 805Dh, sleep
//!   B098h, wake-up 3517h; measurements, temperature or humidity first, with or without clock
//!   stretching, normal or low power: 7CA2h 5C24h 7866h 58E0h 6458h 44DEh 609Ch 401Ah
//!   ([Adafruit_SHTC3.h L28-L49]).
//! - A result is two 16-bit words, each followed by a CRC-8 (polynomial 31h, init FFh):
//!   T = -45 + 175 · S / 2^16 °C, RH = 100 · S / 2^16 % ([shtc1.c L116-L126],
//!   [Adafruit_SHTC3.cpp L157-L171]).
//! - Without clock stretching a read before the conversion ends is not acknowledged; drivers
//!   retry ([Adafruit_SHTC3.cpp L149-L155]) or wait 12.1 ms (0.8 ms in low power)
//!   ([shtc1.c L42-L45]). With stretching the chip holds the clock until the data is there,
//!   which here means the data is there at once.
//! - The ID register, masked with 083Fh, reads 0807h on an SHTC3 ([shtc1.c L30-L39],
//!   [Adafruit_SHTC3.cpp L73]).
//!
//! Guesses: the ID reads 0887h; asleep, the chip acknowledges its address but ignores every
//! command but wake-up, and reads are not acknowledged; the GXHTC3 answers exactly like the
//! SHTC3 (its ID is not documented).
//!
//! [Adafruit_SHTC3.h L28-L49]: https://github.com/adafruit/Adafruit_SHTC3/blob/c174a56477c3ebdf3cbf4342dc4c2bd20be581db/Adafruit_SHTC3.h#L28-L49
//! [Adafruit_SHTC3.cpp L73]: https://github.com/adafruit/Adafruit_SHTC3/blob/c174a56477c3ebdf3cbf4342dc4c2bd20be581db/Adafruit_SHTC3.cpp#L73
//! [Adafruit_SHTC3.cpp L149-L155]: https://github.com/adafruit/Adafruit_SHTC3/blob/c174a56477c3ebdf3cbf4342dc4c2bd20be581db/Adafruit_SHTC3.cpp#L149-L155
//! [Adafruit_SHTC3.cpp L157-L171]: https://github.com/adafruit/Adafruit_SHTC3/blob/c174a56477c3ebdf3cbf4342dc4c2bd20be581db/Adafruit_SHTC3.cpp#L157-L171
//! [shtc1.c L30-L39]: https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/hwmon/shtc1.c#L30-L39
//! [shtc1.c L42-L45]: https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/hwmon/shtc1.c#L42-L45
//! [shtc1.c L116-L126]: https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/hwmon/shtc1.c#L116-L126
use super::{word, Environment, EnvironmentSensor};
use esp_periph::i2c::I2cDevice;

#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub enum Variant { Shtc3, Gxhtc3 }

#[derive(emu_snap::Snap)]
pub struct Shtc3 {
    pub variant: Variant,
    pub env: Environment,
    pub asleep: bool,
    now: u64,
    cmd: Vec<u8>,
    /// the reply being read out, and when it is ready
    out: Vec<u8>,
    ready_at: u64,
    pos: usize,
    pub measurements: u64,
}
impl Default for Shtc3 { fn default() -> Self { Self::new(Variant::Shtc3) } }

pub const ID: u16 = 0x0887;

impl Shtc3 {
    /// Fresh from power-up the chip is idle, awake.
    pub fn new(variant: Variant) -> Self { Shtc3 { variant, env: Environment::default(), asleep: false, now: 0, cmd: Vec::new(), out: Vec::new(), ready_at: 0, pos: 0, measurements: 0 } }
    fn raw_t(&self) -> u16 { (((self.env.temperature as f64 + 45.0) / 175.0 * 65536.0).round()).clamp(0.0, 65535.0) as u16 }
    fn raw_rh(&self) -> u16 { ((self.env.humidity as f64 / 100.0 * 65536.0).round()).clamp(0.0, 65535.0) as u16 }
    fn command(&mut self, c: u16) {
        if self.asleep && c != 0x3517 { return; }
        match c {
            0x3517 => self.asleep = false,
            0xb098 => self.asleep = true,
            0x805d => { self.out.clear(); }
            0xefc8 => { self.out = word(ID).to_vec(); self.ready_at = self.now; self.pos = 0; }
            0x7ca2 | 0x5c24 | 0x7866 | 0x58e0 | 0x6458 | 0x44de | 0x609c | 0x401a => {
                let (t, rh) = (word(self.raw_t()), word(self.raw_rh()));
                let t_first = matches!(c, 0x7ca2 | 0x7866 | 0x6458 | 0x609c);
                self.out = if t_first { [t, rh].concat() } else { [rh, t].concat() };
                let stretch = matches!(c, 0x7ca2 | 0x5c24 | 0x6458 | 0x44de);
                let low_power = matches!(c, 0x6458 | 0x44de | 0x609c | 0x401a);
                self.ready_at = if stretch { self.now } else { self.now + if low_power { 800_000 } else { 12_100_000 } };
                self.pos = 0;
                self.measurements += 1;
            }
            _ => {}
        }
    }
}

impl I2cDevice for Shtc3 {
    fn start(&mut self, read: bool) -> bool {
        self.cmd.clear();
        if read { return !self.asleep && !self.out.is_empty() && self.now >= self.ready_at; }
        true
    }
    fn write(&mut self, b: u8) -> bool {
        self.cmd.push(b);
        if self.cmd.len() == 2 { let c = u16::from_be_bytes([self.cmd[0], self.cmd[1]]); self.command(c); }
        true
    }
    fn read(&mut self) -> u8 { let v = self.out.get(self.pos).copied().unwrap_or(0xff); self.pos += 1; v }
}

impl EnvironmentSensor for Shtc3 {
    fn set_environment(&mut self, e: Environment) { self.env = e; }
    fn environment(&self) -> Environment { self.env }
    fn advance(&mut self, now: u64) { self.now = now; }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sensor::crc8;
    fn cmd(c: &mut Shtc3, v: u16) { c.start(false); for b in v.to_be_bytes() { c.write(b); } c.stop(); }
    fn rd(c: &mut Shtc3, n: usize) -> Option<Vec<u8>> { if !c.start(true) { return None; } let v = (0..n).map(|_| c.read()).collect(); c.stop(); Some(v) }

    #[test]
    fn linux_probe_reads_the_shtc3_id() {
        let mut c = Shtc3::new(Variant::Shtc3);
        // shtc1_probe: send EFC8h, read two bytes, (id & 083Fh) == 0807h
        cmd(&mut c, 0xefc8);
        let id = rd(&mut c, 3).unwrap();
        assert_eq!(u16::from_be_bytes([id[0], id[1]]) & 0x083f, 0x0807);
        assert_eq!(crc8(&id[..2]), id[2]);
    }

    #[test]
    fn adafruit_get_event_wakes_measures_and_sleeps() {
        let mut c = Shtc3::new(Variant::Shtc3);
        c.set_environment(Environment { temperature: 21.5, humidity: 55.0, ..Environment::default() });
        cmd(&mut c, 0xb098);
        cmd(&mut c, 0x7866);
        assert!(rd(&mut c, 6).is_none(), "asleep: no measurement");
        // getEvent: wake-up, normal T-first without stretching, poll the read until it is acknowledged
        cmd(&mut c, 0x3517);
        cmd(&mut c, 0x7866);
        c.advance(5_000_000);
        assert!(rd(&mut c, 6).is_none(), "still converting");
        c.advance(13_000_000);
        let b = rd(&mut c, 6).unwrap();
        assert_eq!((crc8(&b[..2]), crc8(&b[3..5])), (b[2], b[5]));
        let st = u16::from_be_bytes([b[0], b[1]]) as i32;
        let srh = u16::from_be_bytes([b[3], b[4]]) as u32;
        assert_eq!(((4375 * st) >> 14) - 4500, 2150, "Adafruit's integer conversion, 0.01 °C");
        assert_eq!((625 * srh) >> 12, 5500, "0.01 %RH");
        cmd(&mut c, 0xb098);
        assert!(c.asleep);
    }

    #[test]
    fn humidity_first_with_stretching_is_there_at_once() {
        let mut c = Shtc3::new(Variant::Gxhtc3);
        c.set_environment(Environment { temperature: -45.0, humidity: 0.0, ..Environment::default() });
        cmd(&mut c, 0x5c24);
        let b = rd(&mut c, 6).unwrap();
        assert_eq!(&b[..2], &[0, 0], "humidity first");
        assert_eq!(&b[3..5], &[0, 0]);
    }
}
