//! What power-management chips have in common from the outside: a lithium cell, something
//! feeding 5 V in, a key, and a switch-off the firmware or a long press can trigger. A board
//! talks to its PMIC through `PowerChip`, whichever chip it is.
pub mod axp192;
pub mod axp2101;
pub mod bq27220;
pub mod cw2017;
pub mod eta6098;
pub mod ina226;
pub mod ina3221;
pub mod ip5306;
pub mod m5pm1;
pub mod sy6970;

/// Open-circuit voltage of a single lithium-polymer cell against its state of charge.
const OCV: [(f64, f64); 9] = [(0.0, 3000.0), (0.03, 3300.0), (0.08, 3550.0), (0.2, 3680.0), (0.4, 3760.0), (0.6, 3870.0), (0.8, 4010.0), (0.95, 4130.0), (1.0, 4180.0)];
pub const NS_PER_HOUR: f64 = 3.6e12;

/// Cell voltage at rest, mV, for a state of charge 0..1.
pub fn ocv(level: f64) -> f64 {
    let mut prev = OCV[0];
    for &pt in &OCV[1..] {
        if level <= pt.0 { return prev.1 + (pt.1 - prev.1) * (level - prev.0) / (pt.0 - prev.0); }
        prev = pt;
    }
    OCV[OCV.len() - 1].1
}

/// The battery as a chip sees it at its terminals.
#[derive(Clone, Copy, Debug, emu_snap::Snap)]
pub struct Cell { pub present: bool, pub mah: f64, pub capacity_mah: f64 }
impl Cell {
    pub fn new(capacity_mah: f64, level: f64) -> Self { Cell { present: true, mah: capacity_mah * level, capacity_mah } }
    pub fn level(&self) -> f64 { if self.capacity_mah > 0.0 { (self.mah / self.capacity_mah).clamp(0.0, 1.0) } else { 0.0 } }
    pub fn set_level(&mut self, fraction: f64) { self.mah = self.capacity_mah * fraction.clamp(0.0, 1.0); }
    pub fn usable(&self) -> bool { self.present && self.mah > 0.0 }
    /// Terminal voltage, mV, with `charge_ma` flowing in (held at `target_mv` by the charger)
    /// or `discharge_ma` flowing out.
    pub fn mv(&self, charge_ma: f64, discharge_ma: f64, target_mv: f64) -> f64 {
        if !self.present { return 0.0; }
        let mut v = ocv(self.level());
        if charge_ma > 0.0 { v = (v + charge_ma * 0.12).min(target_mv); }
        if discharge_ma > 0.0 { v -= discharge_ma * 0.15; }
        v.max(0.0)
    }
    /// `hours` at a net current into the cell.
    pub fn flow(&mut self, net_ma: f64, hours: f64) { if self.present { self.mah = (self.mah + net_ma * hours).clamp(0.0, self.capacity_mah); } }
    /// A constant-current charge that tapers over the last tenth.
    pub fn taper(&self, set_ma: f64) -> f64 { let level = self.level(); if level > 0.9 { (set_ma * (1.0 - level) / 0.1).max(set_ma * 0.1) } else { set_ma } }
}

/// A snapshot for the host: what the UI shows on its power page.
#[derive(Clone, Copy, Debug, Default, emu_snap::Snap)]
pub struct PowerStatus {
    pub chip: &'static str,
    /// the outputs are up
    pub on: bool,
    /// 5 V at the USB socket / at the expansion bus
    pub usb: bool, pub bus5v: bool,
    /// the chip's own 5 V output (boost) is enabled
    pub boost: bool,
    pub load_ma: f64,
    pub battery_present: bool,
    /// 0..1
    pub level: f64,
    pub battery_mv: f64,
    pub charging: bool, pub charge_ma: f64, pub discharge_ma: f64,
}

/// What an output of a chip carries, as a board's wiring reads it (`PowerChip::out`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Out {
    /// a supply rail: its voltage, mV; 0 while it is off
    Mv(u32),
    /// a logic output: `Some(level)` while driven, `None` while released (an input, an
    /// open-drain output let go, a chip that is off)
    Level(Option<bool>),
    /// a PWM output that sinks current: the share of the period it pulls the pin low
    LowShare(f64),
    /// a PWM output (an LED driver's channel): the share of the period it is on
    Duty(f64),
}

/// The host-facing side of a power-management chip.
pub trait PowerChip: emu_snap::Snap {
    /// The output `name` (as the datasheet names its pins and rails, lower case: `ldo2`,
    /// `dcdc3`, `gpio4`): what a board's wiring reads off it. `None` for a name it does not have.
    fn out(&self, _name: &str) -> Option<Out> { None }
    /// The names `out` answers to.
    fn out_names(&self) -> &'static [&'static str] { &[] }
    /// False after a shutdown, until the key or an adapter starts the chip again.
    fn powered(&self) -> bool;
    /// Advance to `now` (ns of emulated time) with the board drawing `load_ma` from the system rail.
    fn advance(&mut self, now: u64, load_ma: f64);
    /// The power key went down or up.
    fn key(&mut self, down: bool);
    fn set_usb(&mut self, present: bool);
    fn set_bus5v(&mut self, present: bool);
    fn set_battery_present(&mut self, present: bool);
    fn set_battery_level(&mut self, fraction: f64);
    fn set_temperature(&mut self, _celsius: f64) {}
    fn status(&self) -> PowerStatus;
}
emu_snap::snap_dyn!(dyn PowerChip, dyn PowerChip + Send);

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_cell_charges_drains_and_sags_under_load() {
        let mut c = Cell::new(400.0, 0.5);
        assert!((c.mv(0.0, 0.0, 4200.0) - 3815.0).abs() < 1.0);
        assert!(c.mv(0.0, 200.0, 4200.0) < 3815.0 && c.mv(200.0, 0.0, 4200.0) > 3815.0);
        c.flow(-100.0, 1.0);
        assert!((c.level() - 0.25).abs() < 1e-9);
        c.flow(1000.0, 1.0);
        assert_eq!(c.level(), 1.0);
        assert!(c.taper(100.0) < 100.0, "nearly full: the charger backs off");
    }
}
