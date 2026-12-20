//! Texas Instruments INA3221 three-channel current and voltage monitor (I2C 0x40..0x43).
//! Registers are 16 bits, most significant byte first: configuration, then a shunt and a bus
//! voltage per channel (13 bits left-aligned: 40 µV and 8 mV per step), the IDs at FEh / FFh.
//! The board says what each channel measures.
use crate::RegPtr;
use esp_periph::i2c::I2cDevice;

#[derive(emu_snap::Snap)]
pub struct Ina3221 {
    pub regs: [u16; 256],
    /// per channel: the bus voltage, mV, and the voltage across the shunt, µV
    pub bus_mv: [f64; 3],
    pub shunt_uv: [f64; 3],
    p: RegPtr,
    /// high byte of a register write in flight
    high: Option<u8>,
    /// which byte of the register a read is at
    low_next: bool,
}
impl Default for Ina3221 { fn default() -> Self { Self::new() } }
impl Ina3221 {
    pub fn new() -> Self {
        let mut regs = [0u16; 256];
        regs[0x00] = 0x7127; regs[0xfe] = 0x5449; regs[0xff] = 0x3220;
        Ina3221 { regs, bus_mv: [0.0; 3], shunt_uv: [0.0; 3], p: RegPtr::default(), high: None, low_next: false }
    }
    /// Channel `n` (0..2) measures `bus_mv` with `ma` through a shunt of `milliohm`.
    pub fn set_channel(&mut self, n: usize, bus_mv: f64, ma: f64, milliohm: f64) { self.bus_mv[n] = bus_mv; self.shunt_uv[n] = ma * milliohm; }
    pub fn reg(&self, r: u8) -> u16 {
        match r {
            0x01 | 0x03 | 0x05 => (((self.shunt_uv[(r as usize - 1) / 2] / 40.0).round() as i32).clamp(-4096, 4095) << 3) as u16,
            0x02 | 0x04 | 0x06 => (((self.bus_mv[(r as usize - 2) / 2] / 8.0).round() as i32).clamp(-4096, 4095) << 3) as u16,
            _ => self.regs[r as usize],
        }
    }
}
impl I2cDevice for Ina3221 {
    fn start(&mut self, read: bool) -> bool { self.p.start(read); self.high = None; self.low_next = false; true }
    fn write(&mut self, b: u8) -> bool {
        if let Some(r) = self.p.write(b) {
            match self.high.take() {
                None => self.high = Some(b),
                Some(h) => { if !(0x01..=0x06).contains(&r) && r < 0xfe { self.regs[r as usize] = u16::from_be_bytes([h, b]); } }
            }
        }
        true
    }
    fn read(&mut self) -> u8 {
        let v = self.reg(self.p.ptr).to_be_bytes()[self.low_next as usize];
        self.low_next = !self.low_next;
        v
    }
    fn stop(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    fn read16(d: &mut Ina3221, r: u8) -> u16 { d.start(false); d.write(r); d.start(true); let v = u16::from_be_bytes([d.read(), d.read()]); d.stop(); v }
    #[test]
    fn ids_and_a_channel() {
        let mut d = Ina3221::new();
        assert_eq!((read16(&mut d, 0xfe), read16(&mut d, 0xff)), (0x5449, 0x3220));
        d.set_channel(0, 4000.0, 100.0, 10.0);
        assert_eq!(read16(&mut d, 0x02) >> 3, 500, "4.0 V in 8 mV steps");
        assert_eq!(read16(&mut d, 0x01) >> 3, 25, "1 mV across the shunt in 40 µV steps");
        d.set_channel(0, 4000.0, -100.0, 10.0);
        assert_eq!((read16(&mut d, 0x01) as i16) >> 3, -25);
    }
}
