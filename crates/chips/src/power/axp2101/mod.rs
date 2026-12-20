//! X-Powers AXP2101 power-management chip (I2C 0x34), as far as firmware for M5Stack boards
//! goes: identification, the DCDC and LDO enables with their voltages, the ADC, the fuel gauge
//! percentage, charger state, the power key with its interrupts, and software power-off.
//!
//! | reg        | what                                                             |
//! | ---------- | ---------------------------------------------------------------- |
//! | 00h, 01h   | status: VBUS good, battery present; charge direction and phase   |
//! | 03h        | chip ID, 4Ah                                                     |
//! | 10h        | bit 0: power off                                                 |
//! | 18h        | bit 1: charger enable                                            |
//! | 27h        | power key timing                                                 |
//! | 34h..3Dh   | ADC: battery, TS, VBUS, VSYS (14 bits, mV) and die temperature   |
//! | 40h..42h   | interrupt enables; 48h..4Ah status, write 1 to clear             |
//! | 62h, 64h   | charge current and target voltage                                |
//! | 80h, 82h.. | DCDC1..5 enables and voltages                                    |
//! | 90h, 91h   | LDO enables: ALDO1..4, BLDO1..2, CPUSLDO, DLDO1; DLDO2           |
//! | 92h..9Ah   | LDO voltages, 0.5 V + 0.1 V per step                             |
//! | A4h        | battery percentage                                               |
use crate::power::{Cell, PowerChip, PowerStatus, NS_PER_HOUR};
use crate::RegPtr;
use esp_periph::i2c::I2cDevice;

/// Outputs enabled in register 90h, by bit.
#[derive(Clone, Copy, PartialEq, Eq, Debug, emu_snap::Snap)]
pub enum Ldo { Aldo1 = 0, Aldo2 = 1, Aldo3 = 2, Aldo4 = 3, Bldo1 = 4, Bldo2 = 5, Cpusldo = 6, Dldo1 = 7 }

#[derive(emu_snap::Snap)]
pub struct Axp2101 {
    pub regs: [u8; 256],
    p: RegPtr,
    pub cell: Cell,
    pub usb: bool,
    pub bus5v: bool,
    pub temperature: f64,
    pub load_ma: f64,
    pub powered: bool,
    pub shutdowns: u64,
    key_down: bool, key_since: u64, key_long_sent: bool,
    now: u64,
    /// power-on values a board's factory programming (OTP) sets differently
    otp: &'static [(u8, u8)],
}
impl Default for Axp2101 { fn default() -> Self { Self::new() } }

impl Axp2101 {
    pub fn new() -> Self {
        let mut a = Axp2101 { regs: [0; 256], p: RegPtr::default(), cell: Cell::new(500.0, 0.8), usb: true, bus5v: false, temperature: 32.0, load_ma: 80.0,
                              powered: true, shutdowns: 0, key_down: false, key_since: 0, key_long_sent: false, now: 0, otp: &[] };
        a.load_defaults();
        a
    }
    /// A part whose factory programming starts some outputs differently: `otp` lists registers
    /// and their power-on values (an LDO enabled in 90h with its voltage, say). X-Powers programs
    /// the start-up sequence per customer; a board that never switches on an output its parts
    /// need has one that starts it.
    pub fn with_otp(otp: &'static [(u8, u8)]) -> Self {
        let mut a = Self::new();
        a.otp = otp;
        a.load_defaults();
        a
    }
    /// Power-on values: the chip identifies itself, DCDC1 (the ESP32's 3.3 V) is up, the LDOs
    /// are left for firmware to switch on.
    fn load_defaults(&mut self) {
        self.regs = [0; 256];
        for &(r, v) in &[(0x03u8, 0x4au8), (0x10, 0x30), (0x12, 0x00), (0x18, 0x0f), (0x22, 0x06), (0x24, 0x06), (0x25, 0x03), (0x27, 0x10), (0x30, 0x03), (0x50, 0x14),
                         (0x61, 0x05), (0x62, 0x0a), (0x63, 0x15), (0x64, 0x03), (0x69, 0x01), (0x80, 0x01), (0x82, 0x12), (0x83, 0x14), (0x84, 0x6a), (0x85, 0x1c),
                         (0x92, 0x0d), (0x93, 0x1c), (0x94, 0x1c), (0x95, 0x1c), (0x96, 0x1c), (0x97, 0x1c), (0x98, 0x0e), (0x99, 0x1c), (0x9a, 0x0e)] {
            self.regs[r as usize] = v;
        }
        for &(r, v) in self.otp { self.regs[r as usize] = v; }
    }
    fn power_up(&mut self) { self.load_defaults(); self.powered = true; self.key_long_sent = true; }
    fn shutdown(&mut self) { if self.powered { self.powered = false; self.shutdowns += 1; } }

    fn external(&self) -> bool { self.usb || self.bus5v }
    pub fn has_supply(&self) -> bool { self.external() || self.cell.usable() }
    fn charge_enabled(&self) -> bool { self.regs[0x18] & 0x02 != 0 }
    fn charge_target_mv(&self) -> f64 { match self.regs[0x64] & 7 { 1 => 4000.0, 2 => 4100.0, 4 => 4350.0, 5 => 4400.0, _ => 4200.0 } }
    /// REG 62h: 25 mA steps to 200 mA, 100 mA steps above.
    fn charge_set_ma(&self) -> f64 { let n = (self.regs[0x62] & 0x1f) as f64; if n <= 8.0 { n * 25.0 } else { 200.0 + (n - 8.0) * 100.0 } }
    pub fn charging(&self) -> bool { self.external() && self.cell.present && self.charge_enabled() && self.cell.level() < 0.999 }
    pub fn charge_ma(&self) -> f64 { if self.charging() { self.cell.taper(self.charge_set_ma()) } else { 0.0 } }
    pub fn discharge_ma(&self) -> f64 { if self.powered && !self.external() && self.cell.present { self.load_ma } else { 0.0 } }
    pub fn battery_mv(&self) -> f64 { self.cell.mv(self.charge_ma(), self.discharge_ma(), self.charge_target_mv()) }

    /// An LDO's output, mV; 0 while it or the chip is off.
    pub fn ldo_mv(&self, ldo: Ldo) -> u32 {
        if !self.powered || self.regs[0x90] & (1 << ldo as u8) == 0 { return 0; }
        500 + 100 * (self.regs[0x92 + ldo as usize] & 0x1f) as u32
    }
    pub fn ldo_on(&self, ldo: Ldo) -> bool { self.ldo_mv(ldo) > 0 }
    /// The power key (on PWRON) is held down: boards that also bring the key to a GPIO read it.
    pub fn key_down(&self) -> bool { self.key_down }
    pub fn dcdc_on(&self, n: usize) -> bool { self.powered && self.regs[0x80] & (1 << (n - 1)) != 0 }

    fn raise(&mut self, reg: usize, bit: u8) { self.regs[reg] |= bit; }

    pub fn reg(&self, r: u8) -> u8 {
        let w14 = |mv: f64| (mv.clamp(0.0, 16383.0)) as u16;
        match r {
            0x00 => (if self.external() { 0x20 } else { 0 }) | (if self.cell.present { 0x08 } else { 0 }) | 0x10,
            0x01 => {
                let direction = if self.charging() { 1 } else if self.discharge_ma() > 0.0 { 2 } else { 0 };
                let phase = if !self.charging() { if self.external() && self.cell.level() >= 0.999 { 4 } else { 5 } } else if self.cell.level() > 0.9 { 3 } else { 2 };
                (direction << 5) | phase | 0x08 | (if self.powered { 0x10 } else { 0 })
            }
            0x34 => (w14(self.battery_mv()) >> 8) as u8, 0x35 => w14(self.battery_mv()) as u8,
            0x38 => (w14(if self.external() { 5000.0 } else { 0.0 }) >> 8) as u8, 0x39 => w14(if self.external() { 5000.0 } else { 0.0 }) as u8,
            0x3a => (w14(self.sys_mv()) >> 8) as u8, 0x3b => w14(self.sys_mv()) as u8,
            0x3c => (self.temperature_raw() >> 8) as u8, 0x3d => self.temperature_raw() as u8,
            0xa4 => if self.cell.present { (self.cell.level() * 100.0).round() as u8 } else { 0 },
            _ => self.regs[r as usize],
        }
    }
    fn sys_mv(&self) -> f64 { if self.external() { 4900.0 } else { self.battery_mv() } }
    /// T = 22 + (7274 - raw) / 20
    fn temperature_raw(&self) -> u16 { (7274.0 - (self.temperature - 22.0) * 20.0).clamp(0.0, 65535.0) as u16 }

    pub fn set_reg(&mut self, r: u8, v: u8) {
        match r {
            0x00 | 0x01 | 0x03 | 0x34..=0x3d | 0xa4 => {}
            0x10 => { self.regs[0x10] = v & !0x01; if v & 0x01 != 0 { self.shutdown(); } }
            0x48..=0x4a => self.regs[r as usize] &= !v,
            _ => self.regs[r as usize] = v,
        }
    }
}

impl PowerChip for Axp2101 {
    /// The LDOs by their datasheet names (`aldo1`..`aldo4`, `bldo1`, `bldo2`, `cpusldo`,
    /// `dldo1`), in mV; `pwron`, the key's pin.
    fn out(&self, name: &str) -> Option<super::Out> {
        // PWRON: the key's input, pulled up inside, low while the key to ground is held
        if name == "pwron" { return Some(super::Out::Level(Some(!self.key_down))); }
        let ldo = match name {
            "aldo1" => Ldo::Aldo1, "aldo2" => Ldo::Aldo2, "aldo3" => Ldo::Aldo3, "aldo4" => Ldo::Aldo4,
            "bldo1" => Ldo::Bldo1, "bldo2" => Ldo::Bldo2, "cpusldo" => Ldo::Cpusldo, "dldo1" => Ldo::Dldo1,
            _ => return None,
        };
        Some(super::Out::Mv(self.ldo_mv(ldo)))
    }
    fn out_names(&self) -> &'static [&'static str] { &["aldo1", "aldo2", "aldo3", "aldo4", "bldo1", "bldo2", "cpusldo", "dldo1", "pwron"] }
    fn powered(&self) -> bool { self.powered }
    fn advance(&mut self, now: u64, load_ma: f64) {
        self.load_ma = load_ma;
        let hours = now.saturating_sub(self.now) as f64 / NS_PER_HOUR;
        self.now = now;
        let net = self.charge_ma() - self.discharge_ma();
        self.cell.flow(net, hours);
        if self.powered && (!self.has_supply() || (!self.external() && self.battery_mv() < 2600.0 + 100.0 * (self.regs[0x24] & 7) as f64)) { self.shutdown(); }
        if self.key_down && self.powered {
            let held_ms = (now.saturating_sub(self.key_since) / 1_000_000) as u32;
            let t = self.regs[0x27];
            let long_ms = [1000, 1500, 2000, 2500][((t >> 4) & 3) as usize];
            let off_ms = [4000, 6000, 8000, 10000][((t >> 2) & 3) as usize];
            if !self.key_long_sent && held_ms >= long_ms { self.key_long_sent = true; self.raise(0x49, 0x04); }
            if self.regs[0x22] & 0x02 != 0 && held_ms >= off_ms { self.shutdown(); self.key_down = false; }
        }
    }
    fn key(&mut self, down: bool) {
        if down == self.key_down { return; }
        self.key_down = down;
        if down {
            self.key_since = self.now; self.key_long_sent = false;
            if !self.powered && self.has_supply() { self.power_up(); }
        } else if self.powered && !self.key_long_sent {
            self.raise(0x49, 0x08);
        }
    }
    fn set_usb(&mut self, present: bool) {
        if present == self.usb { return; }
        self.usb = present;
        self.raise(0x49, if present { 0x80 } else { 0x40 });
        if present && !self.powered { self.power_up(); }
    }
    fn set_bus5v(&mut self, present: bool) {
        if present == self.bus5v { return; }
        self.bus5v = present;
        if present && !self.powered { self.power_up(); }
    }
    fn set_battery_present(&mut self, present: bool) {
        if present == self.cell.present { return; }
        self.cell.present = present;
        self.raise(0x49, if present { 0x20 } else { 0x10 });
    }
    fn set_battery_level(&mut self, fraction: f64) { self.cell.set_level(fraction); }
    fn set_temperature(&mut self, celsius: f64) { self.temperature = celsius; }
    fn status(&self) -> PowerStatus {
        PowerStatus { chip: "AXP2101", on: self.powered, usb: self.usb, bus5v: self.bus5v, boost: self.ldo_on(Ldo::Bldo2), load_ma: self.load_ma,
                      battery_present: self.cell.present, level: self.cell.level(), battery_mv: self.battery_mv(), charging: self.charging(),
                      charge_ma: self.charge_ma(), discharge_ma: self.discharge_ma() }
    }
}

impl I2cDevice for Axp2101 {
    fn start(&mut self, read: bool) -> bool { self.p.start(read); true }
    fn write(&mut self, b: u8) -> bool {
        if let Some(r) = self.p.write(b) { self.set_reg(r, b); self.p.ptr = r.wrapping_add(1); }
        true
    }
    fn read(&mut self) -> u8 { let v = self.reg(self.p.ptr); self.p.ptr = self.p.ptr.wrapping_add(1); v }
    fn stop(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    fn write(a: &mut Axp2101, r: u8, v: u8) { a.start(false); I2cDevice::write(a, r); I2cDevice::write(a, v); a.stop(); }
    fn read(a: &mut Axp2101, r: u8) -> u8 { a.start(false); I2cDevice::write(a, r); a.start(true); let v = I2cDevice::read(a); a.stop(); v }

    #[test]
    fn identifies_and_switches_its_ldos() {
        let mut a = Axp2101::new();
        assert_eq!(read(&mut a, 0x03), 0x4a);
        assert_eq!(a.ldo_mv(Ldo::Bldo1), 0);
        write(&mut a, 0x96, 28); write(&mut a, 0x90, 0x10);
        assert_eq!(a.ldo_mv(Ldo::Bldo1), 3300);
        write(&mut a, 0x96, 20);
        assert_eq!(a.ldo_mv(Ldo::Bldo1), 2500);
    }

    #[test]
    fn factory_programming_starts_an_ldo_and_survives_a_power_cycle() {
        let mut a = Axp2101::with_otp(&[(0x90, 0x01), (0x92, 0x1c)]);
        assert_eq!(a.ldo_mv(Ldo::Aldo1), 3300);
        a.set_reg(0x90, 0x00);
        a.set_reg(0x10, 0x01);                                  // off
        a.key(true);                                            // the key brings it back up
        assert_eq!(a.ldo_mv(Ldo::Aldo1), 3300);
        assert_eq!(Axp2101::new().ldo_mv(Ldo::Aldo1), 0);
    }

    #[test]
    fn reports_the_cell_and_the_adapter() {
        let mut a = Axp2101::new();
        assert_eq!(read(&mut a, 0xa4), 80);
        assert_eq!(read(&mut a, 0x00) & 0x28, 0x28);
        assert_eq!(read(&mut a, 0x01) & 0x60, 0x20, "charging");
        let mv = ((read(&mut a, 0x34) as u32) << 8) | read(&mut a, 0x35) as u32;
        assert!((3900..4250).contains(&mv), "{mv}");
        a.set_usb(false);
        assert_eq!(read(&mut a, 0x01) & 0x60, 0x40, "discharging");
        a.advance(3_600_000_000_000, 100.0);
        assert_eq!(read(&mut a, 0xa4), 60);
    }

    #[test]
    fn the_key_interrupts_and_the_two_ways_off() {
        let mut a = Axp2101::new();
        a.key(true); a.advance(100_000_000, 80.0); a.key(false);
        assert_eq!(read(&mut a, 0x49) & 0x0c, 0x08, "short press");
        write(&mut a, 0x49, 0x08);
        assert_eq!(read(&mut a, 0x49) & 0x0c, 0);
        a.key(true); a.advance(2_000_000_000, 80.0);
        assert_eq!(read(&mut a, 0x49) & 0x0c, 0x04, "long press");
        a.advance(7_000_000_000, 80.0);
        assert!(!a.powered, "held past the off time");
        a.key(false); a.key(true);
        assert!(a.powered);
        write(&mut a, 0x10, 0x31);
        assert!(!a.powered, "software power-off");
    }
}
