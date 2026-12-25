//! Microchip MCP4725: a 12-bit DAC on I2C (0x60 to 0x67) whose output swings from ground to its
//! supply, with an EEPROM that holds the value it starts with. As the Linux driver and Rob
//! Tillaart's library use it (pinned in the README):
//!
//! - Fast mode, two bytes: `0 0 PD1 PD0 D11..D8`, `D7..D0` ([mcp4725.c L41-L82]).
//! - The DAC (`0 1 0`) or the DAC and the EEPROM (`0 1 1`), three bytes: `C2 C1 C0 x x PD1 PD0 x`,
//!   `D11..D4`, `D3..D0 x x x x` ([mcp4725.c L86-L130], [MCP4725.cpp L237-L251]).
//! - A read gives five bytes: status (bit 7: no EEPROM write is running; `PD1 PD0` at bit 1), the
//!   DAC as above, `x PD1 PD0 x D11..D8` and `D7..D0` of the EEPROM ([MCP4725.cpp L139-L196]).
//! - A power-down mode ties the output to ground with a resistor.
//!
//! [mcp4725.c L41-L82]: https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/iio/dac/mcp4725.c#L41-L82
//! [mcp4725.c L86-L130]: https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/iio/dac/mcp4725.c#L86-L130
//! [MCP4725.cpp L139-L196]: https://github.com/RobTillaart/MCP4725/blob/61cd48a60dfa6e5c70e9336c8d17ada132586b38/MCP4725.cpp#L139-L196
//! [MCP4725.cpp L237-L251]: https://github.com/RobTillaart/MCP4725/blob/61cd48a60dfa6e5c70e9336c8d17ada132586b38/MCP4725.cpp#L237-L251
use esp_periph::i2c::I2cDevice;

/// A DAC value and its power-down mode (0: the output is on).
#[derive(Clone, Copy, Debug, PartialEq, emu_snap::Snap)]
pub struct Setting { pub code: u16, pub power_down: u8 }

#[derive(emu_snap::Snap)]
pub struct Mcp4725 {
    pub supply_mv: u32,
    pub dac: Setting,
    pub eeprom: Setting,
    written: Vec<u8>,
    pos: usize,
}
impl Default for Mcp4725 { fn default() -> Self { Self::new() } }

impl Mcp4725 {
    pub fn new() -> Self {
        // guess: the EEPROM leaves the factory at half scale
        let first = Setting { code: 0x800, power_down: 0 };
        Mcp4725 { supply_mv: 3300, dac: first, eeprom: first, written: Vec::new(), pos: 0 }
    }
    /// The output's voltage without a load, mV.
    pub fn output_mv(&self) -> u32 { if self.dac.power_down != 0 { 0 } else { self.dac.code as u32 * self.supply_mv / 4096 } }
}

impl I2cDevice for Mcp4725 {
    fn start(&mut self, _read: bool) -> bool { self.written.clear(); self.pos = 0; true }
    fn write(&mut self, b: u8) -> bool {
        self.written.push(b);
        match self.written[..] {
            [a, lo] if a >> 6 == 0 => { self.dac = Setting { code: u16::from_be_bytes([a & 0xf, lo]), power_down: a >> 4 & 3 }; self.written.clear(); }
            [a, hi, lo] => {
                let to = Setting { code: u16::from_be_bytes([hi, lo]) >> 4, power_down: a >> 1 & 3 };
                if matches!(a >> 5, 2 | 3) { self.dac = to; }
                if a >> 5 == 3 { self.eeprom = to; }
                self.written.clear();
            }
            _ => {}
        }
        true
    }
    fn read(&mut self) -> u8 {
        let [hi, lo] = (self.dac.code << 4).to_be_bytes();
        let [ehi, elo] = self.eeprom.code.to_be_bytes();
        let reply = [0xc0 | self.dac.power_down << 1, hi, lo, self.eeprom.power_down << 5 | ehi, elo];
        self.pos += 1;
        reply[(self.pos - 1) % reply.len()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn send(c: &mut Mcp4725, bytes: &[u8]) { c.start(false); for &b in bytes { assert!(c.write(b)); } c.stop(); }
    fn receive(c: &mut Mcp4725) -> [u8; 5] { c.start(true); let v = std::array::from_fn(|_| c.read()); c.stop(); v }

    /// mcp4725_set_value and mcp4725_suspend write in fast mode; mcp4725_probe reads the value back.
    #[test]
    fn linux_fast_writes_and_probe() {
        let mut c = Mcp4725::new();
        send(&mut c, &[0x0a, 0xbc]);
        let b = receive(&mut c);
        assert_eq!(((b[1] as u16) << 4 | b[2] as u16 >> 4, b[0] >> 1 & 3, b[0] >> 7), (0xabc, 0, 1));
        assert_eq!(c.output_mv(), 0xabc * 3300 / 4096);
        send(&mut c, &[0x30, 0]);
        assert_eq!((receive(&mut c)[0] >> 1 & 3, c.output_mv()), (3, 0), "powered down through 500 kohm");
    }

    /// mcp4725_store_eeprom writes both; the library's readEEPROM finds the value in bytes 3 and 4.
    #[test]
    fn a_register_write_reaches_the_eeprom_only_when_asked() {
        let mut c = Mcp4725::new();
        send(&mut c, &[0x40, 0x12, 0x30]);
        let b = receive(&mut c);
        assert_eq!((c.dac.code, u16::from_be_bytes([b[3] & 0xf, b[4]])), (0x123, 0x800));
        send(&mut c, &[0x60, 0x45, 0x60]);
        let b = receive(&mut c);
        assert_eq!((c.dac.code, u16::from_be_bytes([b[3] & 0xf, b[4]])), (0x456, 0x456));
    }
}
