//! Injoinic IP5306 power bank controller in its I2C variant (address 0x75): charger, 5 V
//! boost and a push button. Firmware reads little from it — whether it is charging, whether
//! the cell is full, the level in quarters — and sets a few control bits.
//!
//! | reg      | what                                                                  |
//! | -------- | --------------------------------------------------------------------- |
//! | 00h      | SYS_CTL0: boost enable (5), charger enable (4), key off enable (0)    |
//! | 01h      | SYS_CTL1: bit 7 selects how the key switches off (0 = double click)   |
//! | 70h      | bit 3: charging                                                       |
//! | 71h      | bit 3: charge full                                                    |
//! | 72h      | bit 2: light load                                                     |
//! | 77h      | key flags: double click (2), long press (1), short press (0)          |
//! | 78h      | level: 00h = 100 %, 80h = 75 %, C0h = 50 %, E0h = 25 %, F0h = empty   |
use crate::power::{Cell, PowerChip, PowerStatus, NS_PER_HOUR};
use crate::RegPtr;
use esp_periph::i2c::I2cDevice;

#[derive(emu_snap::Snap)]
pub struct Ip5306 {
    pub regs: [u8; 256],
    p: RegPtr,
    pub cell: Cell,
    pub usb: bool,
    pub bus5v: bool,
    pub load_ma: f64,
    pub powered: bool,
    key_down: bool, key_since: u64, last_click: Option<u64>,
    now: u64,
}
impl Default for Ip5306 { fn default() -> Self { Self::new() } }
impl Ip5306 {
    pub fn new() -> Self {
        let mut regs = [0u8; 256];
        for &(r, v) in &[(0x00u8, 0x37u8), (0x01, 0x1d), (0x02, 0x64), (0x20, 0x01), (0x21, 0x89), (0x22, 0x02), (0x23, 0xbf), (0x24, 0xd6)] { regs[r as usize] = v; }
        Ip5306 { regs, p: RegPtr::default(), cell: Cell::new(110.0, 0.8), usb: true, bus5v: false, load_ma: 80.0, powered: true, key_down: false, key_since: 0, last_click: None, now: 0 }
    }
    fn external(&self) -> bool { self.usb || self.bus5v }
    pub fn charging(&self) -> bool { self.external() && self.cell.present && self.regs[0x00] & 0x10 != 0 && self.cell.level() < 0.999 }
    pub fn charge_ma(&self) -> f64 { if self.charging() { self.cell.taper(500.0) } else { 0.0 } }
    pub fn discharge_ma(&self) -> f64 { if self.powered && !self.external() && self.cell.present { self.load_ma } else { 0.0 } }
    pub fn battery_mv(&self) -> f64 { self.cell.mv(self.charge_ma(), self.discharge_ma(), 4200.0) }
    pub fn reg(&self, r: u8) -> u8 {
        match r {
            0x70 => if self.charging() { 0x08 } else { 0 },
            0x71 => if self.external() && self.cell.present && self.cell.level() >= 0.999 { 0x08 } else { 0 },
            0x72 => if self.load_ma < 50.0 { 0x04 } else { 0 },
            0x78 => match self.cell.level() { l if l > 0.75 => 0x00, l if l > 0.5 => 0x80, l if l > 0.25 => 0xc0, l if l > 0.05 => 0xe0, _ => 0xf0 },
            _ => self.regs[r as usize],
        }
    }
}
impl PowerChip for Ip5306 {
    /// `vout`: the 5 V output, up while the chip is on (from the adapter or its boost). A guess
    /// (README): VOUT follows `powered`; the LED pins and light-load shut-off are not modelled.
    fn out(&self, name: &str) -> Option<super::Out> { (name == "vout").then_some(super::Out::Mv(if self.powered { 5000 } else { 0 })) }
    fn out_names(&self) -> &'static [&'static str] { &["vout"] }
    fn powered(&self) -> bool { self.powered }
    fn advance(&mut self, now: u64, load_ma: f64) {
        self.load_ma = load_ma;
        let hours = now.saturating_sub(self.now) as f64 / NS_PER_HOUR;
        self.now = now;
        let net = self.charge_ma() - self.discharge_ma();
        self.cell.flow(net, hours);
        if self.powered && !self.external() && !self.cell.usable() { self.powered = false; }
        // the long-press way off, when selected
        if self.key_down && self.powered && self.regs[0x01] & 0x80 != 0 && self.regs[0x00] & 0x01 != 0 && now.saturating_sub(self.key_since) >= 2_000_000_000 {
            self.powered = false; self.key_down = false;
        }
    }
    /// A click switches the boost on; two clicks within a second switch it off (unless the
    /// long press was selected for that, or the key is disabled).
    fn key(&mut self, down: bool) {
        if down == self.key_down { return; }
        self.key_down = down;
        if down { self.key_since = self.now; return; }
        if !self.powered {
            if self.external() || self.cell.usable() { self.powered = true; }
            self.last_click = None;
            return;
        }
        self.regs[0x77] |= 0x01;
        let double = self.last_click.is_some_and(|t| self.now.saturating_sub(t) <= 1_000_000_000);
        self.last_click = Some(self.now);
        if double {
            self.regs[0x77] |= 0x04;
            if self.regs[0x01] & 0x80 == 0 && self.regs[0x00] & 0x01 != 0 { self.powered = false; self.last_click = None; }
        }
    }
    fn set_usb(&mut self, present: bool) { self.usb = present; if present { self.powered = true; } }
    fn set_bus5v(&mut self, present: bool) { self.bus5v = present; if present { self.powered = true; } }
    fn set_battery_present(&mut self, present: bool) { self.cell.present = present; }
    fn set_battery_level(&mut self, fraction: f64) { self.cell.set_level(fraction); }
    fn status(&self) -> PowerStatus {
        PowerStatus { chip: "IP5306", on: self.powered, usb: self.usb, bus5v: self.bus5v, boost: self.powered && self.regs[0x00] & 0x20 != 0, load_ma: self.load_ma,
                      battery_present: self.cell.present, level: self.cell.level(), battery_mv: self.battery_mv(), charging: self.charging(),
                      charge_ma: self.charge_ma(), discharge_ma: self.discharge_ma() }
    }
}
impl I2cDevice for Ip5306 {
    fn start(&mut self, read: bool) -> bool { self.p.start(read); true }
    fn write(&mut self, b: u8) -> bool {
        if let Some(r) = self.p.write(b) {
            match r { 0x70..=0x72 | 0x78 => {} 0x77 => self.regs[0x77] &= !b, _ => self.regs[r as usize] = b }
            self.p.ptr = r.wrapping_add(1);
        }
        true
    }
    fn read(&mut self) -> u8 { let v = self.reg(self.p.ptr); self.p.ptr = self.p.ptr.wrapping_add(1); v }
    fn stop(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    fn read(a: &mut Ip5306, r: u8) -> u8 { a.start(false); I2cDevice::write(a, r); a.start(true); let v = I2cDevice::read(a); a.stop(); v }
    #[test]
    fn level_in_quarters_and_the_charge_flag() {
        let mut a = Ip5306::new();
        assert_eq!((read(&mut a, 0x78), read(&mut a, 0x70) & 0x08), (0x00, 0x08));
        a.set_battery_level(0.6); assert_eq!(read(&mut a, 0x78), 0x80);
        a.set_battery_level(0.3); assert_eq!(read(&mut a, 0x78), 0xc0);
        a.set_usb(false); assert_eq!(read(&mut a, 0x70) & 0x08, 0);
    }
    #[test]
    fn two_clicks_switch_off_and_one_switches_on() {
        let mut a = Ip5306::new();
        a.set_usb(false);
        a.key(true); a.key(false);
        assert!(a.powered);
        a.advance(300_000_000, 80.0);
        a.key(true); a.key(false);
        assert!(!a.powered);
        a.key(true); a.key(false);
        assert!(a.powered);
    }
    #[test]
    fn vout_follows_the_chip() {
        use crate::power::Out;
        let mut a = Ip5306::new();
        assert_eq!(a.out("vout"), Some(Out::Mv(5000)));
        a.powered = false;
        assert_eq!(a.out("vout"), Some(Out::Mv(0)));
        assert_eq!(a.out("l1"), None);
    }
}
