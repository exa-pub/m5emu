//! ETA Solutions ETA6098 single-cell lithium charger without a data bus. What firmware can see
//! of it is its status output and the cell voltage through whatever ADC divider the board has;
//! the model gives both (`stat_low`, `battery_mv`) and keeps the cell, so the generic board can
//! offer battery and USB controls through `PowerChip`.
//!
//! No datasheet of the ETA6098 itself was found. Its siblings' datasheets describe the status
//! pin STAT as open drain, pulled low while charging and released when the charge is done or
//! no adapter is present ([ETA6986], [ETA6096]); the ETA6098 is modelled the same way.
//!
//! Guesses: STAT behaves as on the siblings; the charge current is a constant set by the
//! board's resistor (`charge_ma`, default 500 mA) tapering over the last tenth, to 4.2 V; the
//! system runs from the adapter while one is present and from the cell otherwise (no key,
//! no switch-off of its own: the board is on while either source can supply it).
//!
//! [ETA6986]: https://wmsc.lcsc.com/wmsc/upload/file/pdf/v2/lcsc/2307171444_etasolution-ETA6986F3W_C7465539.pdf
//! [ETA6096]: https://wmsc.lcsc.com/wmsc/upload/file/pdf/v2/lcsc/2307171444_etasolution-ETA6096D3K_C7465538.pdf
use crate::power::{Cell, PowerChip, PowerStatus, NS_PER_HOUR};

#[derive(emu_snap::Snap)]
pub struct Eta6098 {
    pub cell: Cell,
    pub usb: bool,
    pub bus5v: bool,
    /// the constant-current setting of the board's resistor, mA
    pub charge_ma: f64,
    pub load_ma: f64,
    now: u64,
}
impl Default for Eta6098 { fn default() -> Self { Self::new() } }

impl Eta6098 {
    pub fn new() -> Self { Eta6098 { cell: Cell::new(500.0, 0.8), usb: true, bus5v: false, charge_ma: 500.0, load_ma: 80.0, now: 0 } }
    fn external(&self) -> bool { self.usb || self.bus5v }
    pub fn charging(&self) -> bool { self.external() && self.cell.present && self.cell.level() < 0.999 }
    fn charge_now_ma(&self) -> f64 { if self.charging() { self.cell.taper(self.charge_ma) } else { 0.0 } }
    fn discharge_ma(&self) -> f64 { if !self.external() && self.cell.usable() { self.load_ma } else { 0.0 } }
    /// The open-drain status output is pulled low (charging).
    pub fn stat_low(&self) -> bool { self.charging() }
    /// Cell voltage at the battery terminal, mV, for a board's ADC divider.
    pub fn battery_mv(&self) -> f64 { self.cell.mv(self.charge_now_ma(), self.discharge_ma(), 4200.0) }
}

impl PowerChip for Eta6098 {
    /// `stat`: the open-drain status output, pulled low while charging, released otherwise.
    fn out(&self, name: &str) -> Option<super::Out> { (name == "stat").then(|| super::Out::Level(if self.stat_low() { Some(false) } else { None })) }
    fn out_names(&self) -> &'static [&'static str] { &["stat"] }
    fn powered(&self) -> bool { self.external() || self.cell.usable() }
    fn advance(&mut self, now: u64, load_ma: f64) {
        self.load_ma = load_ma;
        let hours = now.saturating_sub(self.now) as f64 / NS_PER_HOUR;
        self.now = now;
        let net = self.charge_now_ma() - self.discharge_ma();
        self.cell.flow(net, hours);
    }
    fn key(&mut self, _down: bool) {}
    fn set_usb(&mut self, present: bool) { self.usb = present; }
    fn set_bus5v(&mut self, present: bool) { self.bus5v = present; }
    fn set_battery_present(&mut self, present: bool) { self.cell.present = present; }
    fn set_battery_level(&mut self, fraction: f64) { self.cell.set_level(fraction); }
    fn status(&self) -> PowerStatus {
        PowerStatus { chip: "ETA6098", on: self.powered(), usb: self.usb, bus5v: self.bus5v, boost: false, load_ma: self.load_ma, battery_present: self.cell.present,
                      level: self.cell.level(), battery_mv: self.battery_mv(), charging: self.charging(), charge_ma: self.charge_now_ma(), discharge_ma: self.discharge_ma() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stat_follows_the_charge_and_the_cell_runs_the_board_unplugged() {
        let mut c = Eta6098::new();
        c.set_battery_level(0.5);
        assert!(c.stat_low(), "charging from USB");
        c.advance(NS_PER_HOUR as u64 / 2, 100.0);
        assert!(c.cell.level() > 0.9);
        c.advance(3 * NS_PER_HOUR as u64, 100.0);
        assert!(!c.stat_low(), "full: released");
        c.set_usb(false);
        assert!(c.powered() && !c.stat_low());
        let v = c.battery_mv();
        c.advance(4 * NS_PER_HOUR as u64, 100.0);
        assert!(c.battery_mv() < v, "draining");
        c.set_battery_level(0.0);
        assert!(!c.powered());
    }
    #[test]
    fn stat_is_an_open_drain_output() {
        use crate::power::Out;
        let mut c = Eta6098::new();
        assert_eq!(c.out("stat"), Some(Out::Level(Some(false))), "charging: pulled low");
        c.set_usb(false);
        assert_eq!(c.out("stat"), Some(Out::Level(None)), "no adapter: released");
        assert_eq!(c.out("vbat"), None);
    }
}
