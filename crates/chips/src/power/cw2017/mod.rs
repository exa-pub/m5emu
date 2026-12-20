//! CellWise CW2017: a single-cell fuel gauge on I2C (0x63), from FoloToy's AI Passport board in
//! xiaozhi-esp32 v2.6.0 (`main/boards/folotoy/ai-passport/cw2017_battery_monitor.cc` L9-L19,
//! L90-L170), which follows the FoloToy BSP:
//!
//! - 00h VERSION: any answer means the chip is there (the driver logs it);
//! - 02h/03h VCELL: 14 bits, big-endian, 312.5 µV a step;
//! - 04h SOC: the whole percent, 05h the 1/256 percent;
//! - 08h CONFIG: 00h active, 30h restart, F0h sleep — the driver goes through 30h to wake it and
//!   reads F0h back to check it sleeps.
//!
//! The gauge measures its own cell model (`PowerChip`): it charges from USB and supplies the
//! board's load otherwise.
//!
//! Guesses (README): the version (0x10), the power-on CONFIG (F0h: asleep until a driver wakes it,
//! which is why the driver checks it), registers other than these read what was written, the
//! register pointer auto-increments; the gauge reports while asleep as while awake.
use super::{Cell, PowerChip, PowerStatus};
use crate::RegPtr;
use esp_periph::i2c::I2cDevice;

pub const ADDRESS: u8 = 0x63;
const VERSION: u8 = 0x10;
const NS_PER_HOUR: f64 = 3_600e9;

#[derive(emu_snap::Snap)]
pub struct Cw2017 { pub cell: Cell, usb: bool, load_ma: f64, charge_set_ma: f64, regs: [u8; 256], p: RegPtr, now: u64 }
impl Default for Cw2017 { fn default() -> Self { Self::new(Cell::new(1000.0, 0.7)) } }

impl Cw2017 {
    pub fn new(cell: Cell) -> Self {
        let mut regs = [0u8; 256];
        regs[0x00] = VERSION;
        regs[0x08] = 0xf0;
        Cw2017 { cell, usb: false, load_ma: 80.0, charge_set_ma: 400.0, regs, p: RegPtr::default(), now: 0 }
    }
    fn flows(&self) -> (f64, f64) {
        let charge = if self.usb && self.cell.present && self.cell.level() < 0.999 { self.cell.taper(self.charge_set_ma) } else { 0.0 };
        let discharge = if !self.usb && self.cell.usable() { self.load_ma } else { 0.0 };
        (charge, discharge)
    }
    fn mv(&self) -> f64 { let (c, d) = self.flows(); self.cell.mv(c, d, 4200.0) }
    fn reg(&self, r: u8) -> u8 {
        match r {
            0x02 | 0x03 => { let raw = ((self.mv() * 1000.0 / 312.5).round() as u32).min(0x3fff) as u16; raw.to_be_bytes()[(r - 2) as usize] }
            0x04 => (self.cell.level() * 100.0).floor() as u8,
            0x05 => ((self.cell.level() * 100.0).fract() * 256.0) as u8,
            _ => self.regs[r as usize],
        }
    }
}

impl I2cDevice for Cw2017 {
    fn start(&mut self, read: bool) -> bool { self.p.start(read); true }
    fn write(&mut self, b: u8) -> bool {
        if let Some(r) = self.p.write(b) {
            if !matches!(r, 0x00 | 0x02..=0x05) { self.regs[r as usize] = b; }
            self.p.ptr = r.wrapping_add(1);
        }
        true
    }
    fn read(&mut self) -> u8 { let r = self.p.ptr; self.p.ptr = r.wrapping_add(1); self.reg(r) }
}

impl PowerChip for Cw2017 {
    fn powered(&self) -> bool { self.usb || self.cell.usable() }
    fn advance(&mut self, now: u64, load_ma: f64) {
        self.load_ma = load_ma;
        let hours = now.saturating_sub(self.now) as f64 / NS_PER_HOUR;
        self.now = now;
        let (c, d) = self.flows();
        self.cell.flow(c - d, hours);
    }
    fn key(&mut self, _down: bool) {}
    fn set_usb(&mut self, present: bool) { self.usb = present; }
    fn set_bus5v(&mut self, _present: bool) {}
    fn set_battery_present(&mut self, present: bool) { self.cell.present = present; }
    fn set_battery_level(&mut self, fraction: f64) { self.cell.set_level(fraction); }
    fn status(&self) -> PowerStatus {
        let (c, d) = self.flows();
        PowerStatus { chip: "CW2017", on: self.powered(), usb: self.usb, bus5v: false, boost: false, load_ma: self.load_ma, battery_present: self.cell.present,
                      level: self.cell.level(), battery_mv: self.mv(), charging: c > 0.0, charge_ma: c, discharge_ma: d }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rd(g: &mut Cw2017, r: u8, n: usize) -> Vec<u8> { g.start(false); g.write(r); g.start(true); let v = (0..n).map(|_| g.read()).collect(); g.stop(); v }
    fn wr(g: &mut Cw2017, r: u8, v: u8) { g.start(false); g.write(r); g.write(v); g.stop(); }

    /// xiaozhi's `Cw2017BatteryMonitor`: the version, waking it through 30h, then SOC and VCELL.
    #[test]
    fn xiaozhi_init_and_reads() {
        let mut g = Cw2017::new(Cell::new(1000.0, 0.5));
        assert_ne!(rd(&mut g, 0x00, 1)[0], 0);
        assert_ne!(rd(&mut g, 0x08, 1)[0], 0x00, "asleep at power-on");
        wr(&mut g, 0x08, 0x30);
        wr(&mut g, 0x08, 0x00);
        assert_eq!(rd(&mut g, 0x08, 1)[0], 0x00);
        let soc = rd(&mut g, 0x04, 2);
        assert_eq!(soc[0], 50);
        let v = rd(&mut g, 0x02, 2);
        let mv = (u16::from_be_bytes([v[0], v[1]]) & 0x3fff) as f64 * 312.5 / 1000.0;
        assert!((mv - g.mv()).abs() < 1.0 && mv > 3500.0, "{mv}");
        wr(&mut g, 0x08, 0xf0);
        assert_eq!(rd(&mut g, 0x08, 1)[0], 0xf0, "the sleep check reads it back");
    }
}
