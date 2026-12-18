//! Stub: a board's lithium cell behind a charger that has no model (an unnamed linear charger, a
//! TP4054-like part): what firmware sees of it is the cell's voltage through the board's divider
//! (`Board::with_battery_divider`). It is a `PowerChip`, so the page's power tab charges,
//! drains, removes and plugs it like any other.
//!
//! Guesses: a 1000 mAh cell at 80 % at power-on; on USB it charges at 500 mA tapering over the
//! last tenth to 4.2 V and the board runs from USB; off USB the board draws from the cell; the
//! board stays on while either can supply it (no key, no switch-off).
use chips::power::{Cell, PowerChip, PowerStatus, NS_PER_HOUR};

#[derive(emu_snap::Snap)]
pub struct Battery {
    pub cell: Cell,
    pub usb: bool,
    pub charge_ma: f64,
    pub load_ma: f64,
    now: u64,
}
impl Default for Battery { fn default() -> Self { Battery { cell: Cell::new(1000.0, 0.8), usb: true, charge_ma: 500.0, load_ma: 80.0, now: 0 } } }

impl Battery {
    fn charging(&self) -> bool { self.usb && self.cell.present && self.cell.level() < 0.999 }
    fn charge_now_ma(&self) -> f64 { if self.charging() { self.cell.taper(self.charge_ma) } else { 0.0 } }
    fn discharge_ma(&self) -> f64 { if !self.usb && self.cell.usable() { self.load_ma } else { 0.0 } }
    /// The cell's terminal voltage, mV.
    pub fn battery_mv(&self) -> f64 { self.cell.mv(self.charge_now_ma(), self.discharge_ma(), 4200.0) }
}

impl PowerChip for Battery {
    fn powered(&self) -> bool { self.usb || self.cell.usable() }
    fn advance(&mut self, now: u64, load_ma: f64) {
        self.load_ma = load_ma;
        let hours = now.saturating_sub(self.now) as f64 / NS_PER_HOUR;
        self.now = now;
        let net = self.charge_now_ma() - self.discharge_ma();
        self.cell.flow(net, hours);
    }
    fn key(&mut self, _down: bool) {}
    fn set_usb(&mut self, present: bool) { self.usb = present; }
    fn set_bus5v(&mut self, _present: bool) {}
    fn set_battery_present(&mut self, present: bool) { self.cell.present = present; }
    fn set_battery_level(&mut self, fraction: f64) { self.cell.set_level(fraction); }
    fn status(&self) -> PowerStatus {
        PowerStatus { chip: "battery", on: self.powered(), usb: self.usb, bus5v: false, boost: false, load_ma: self.load_ma, battery_present: self.cell.present,
                      level: self.cell.level(), battery_mv: self.battery_mv(), charging: self.charging(), charge_ma: self.charge_now_ma(), discharge_ma: self.discharge_ma() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cell_reads_its_open_circuit_voltage_off_usb_and_more_while_charging() {
        let mut b = Battery::default();
        let charging = b.status().battery_mv;
        b.set_usb(false);
        let resting = b.status().battery_mv;
        assert!(charging > resting && (3700.0..4100.0).contains(&resting), "{charging} {resting}");
        b.set_battery_level(0.05);
        assert!(b.status().battery_mv < 3500.0);
        b.set_battery_present(false);
        assert_eq!(b.status().battery_mv, 0.0);
    }
}
