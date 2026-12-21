//! AXP192 power management IC (I2C 0x34), from the X-Powers datasheet v1.1 and the way M5Stack's
//! own libraries drive it. The register file is kept as the firmware wrote it; what the board
//! needs (rail voltages, GPIO levels, the PWM duty behind the LED) is derived from it, and what
//! firmware reads back that is not a plain register (status, ADC results, coulomb counters,
//! interrupt latches) is computed from a small model of the supply: an adapter, a 5 V bus input,
//! a lithium cell with a charge state, and the power key.
use crate::power::{self, PowerChip, PowerStatus, NS_PER_HOUR};
use crate::RegPtr;
use esp_periph::i2c::I2cDevice;


/// Charge current programmed by REG 33h[3:0], mA.
const CHARGE_MA: [f64; 16] = [100.0, 190.0, 280.0, 360.0, 450.0, 550.0, 630.0, 700.0, 780.0, 880.0, 960.0, 1000.0, 1080.0, 1160.0, 1240.0, 1320.0];

/// What changed at the supply, for the board to act on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub enum PowerEvent { None, On, Off }

#[derive(emu_snap::Snap)]
pub struct Axp192 {
    pub regs: [u8; 256],
    p: RegPtr,
    /// 5 V on ACIN: the USB-C socket on a Core2.
    pub acin: bool,
    /// 5 V on VBUS: the M-Bus / Grove 5 V rail fed from outside.
    pub vbus: bool,
    pub battery_present: bool,
    /// charge left in the cell, mAh
    pub battery_mah: f64,
    pub capacity_mah: f64,
    /// die temperature, °C
    pub temperature: f64,
    /// what the board draws from the system rail right now, mA (the board sets it)
    pub load_ma: f64,
    /// the outputs are up; false after a shutdown until the key or an adapter starts the chip
    pub powered: bool,
    pub shutdowns: u64,
    key_down: bool,
    key_since: u64,
    key_long_sent: bool,
    now: u64,
    coulomb_in: f64,
    coulomb_out: f64,
    was_charging: bool,
    pub log: bool,
}

impl Default for Axp192 { fn default() -> Self { Self::new() } }

impl Axp192 {
    pub fn new() -> Self {
        let mut a = Axp192 { regs: [0; 256], p: RegPtr::default(), acin: true, vbus: false, battery_present: true, battery_mah: 390.0 * 0.8, capacity_mah: 390.0,
                             temperature: 32.0, load_ma: 80.0, powered: true, shutdowns: 0, key_down: false, key_since: 0, key_long_sent: false, now: 0,
                             coulomb_in: 0.0, coulomb_out: 0.0, was_charging: false, log: false };
        a.load_defaults();
        a
    }

    /// The register values the chip starts with (datasheet defaults; the rails a Core2 has up
    /// before firmware runs: DCDC1 for the ESP32, DCDC3, LDO2, LDO3 and the 5 V boost).
    fn load_defaults(&mut self) {
        self.regs = [0; 256];
        for &(r, v) in &[(0x03u8, 0x03u8), (0x10, 0x05), (0x12, 0x4f), (0x23, 0x16), (0x25, 0x00), (0x26, 0x68), (0x27, 0x48), (0x28, 0xcf), (0x30, 0x60), (0x31, 0x03),
                         (0x32, 0x46), (0x33, 0xc8), (0x34, 0x41), (0x35, 0x22), (0x36, 0x5d), (0x37, 0x08), (0x38, 0xa5), (0x39, 0x1f), (0x3a, 0x68), (0x3b, 0x5f),
                         (0x3c, 0xfc), (0x3d, 0x16), (0x40, 0xd8), (0x41, 0xff), (0x42, 0x3b), (0x43, 0xc1), (0x4a, 0x00), (0x80, 0xe0), (0x82, 0x83), (0x83, 0x80),
                         (0x84, 0x32), (0x85, 0x00), (0x8a, 0x00), (0x8b, 0x00), (0x8f, 0x01), (0x90, 0x07), (0x91, 0xa0), (0x92, 0x07), (0x93, 0x07), (0x94, 0x00),
                         (0x95, 0x00), (0x96, 0x00), (0x97, 0x00), (0x98, 0x00), (0x99, 0x16), (0x9a, 0x0b), (0x9b, 0x00), (0x9c, 0x16), (0x9d, 0x0b), (0xb8, 0x00)] {
            self.regs[r as usize] = v;
        }
    }

    /// Outputs up from cold: the registers return to their defaults, the data buffer and the
    /// coulomb counters survive only while a cell is attached (they do here: the model keeps one).
    fn power_up(&mut self) {
        let keep: Vec<u8> = self.regs[0x06..0x0c].to_vec();
        self.load_defaults();
        self.regs[0x06..0x0c].copy_from_slice(&keep);
        self.powered = true;
        self.key_long_sent = true;   // the press that started the chip is not also reported as a key event
    }

    fn shutdown(&mut self) {
        if self.powered { self.powered = false; self.shutdowns += 1; if self.log { eprintln!("[axp192] power off"); } }
    }

    pub fn has_supply(&self) -> bool { self.acin || self.vbus || (self.battery_present && self.battery_mah > 0.0) }
    pub fn level(&self) -> f64 { if self.capacity_mah > 0.0 { (self.battery_mah / self.capacity_mah).clamp(0.0, 1.0) } else { 0.0 } }
    pub fn set_level(&mut self, fraction: f64) { self.battery_mah = self.capacity_mah * fraction.clamp(0.0, 1.0); }

    // ---------------------------------------------------------------- the supply side
    fn external(&self) -> bool { self.acin || self.vbus }
    fn charge_enabled(&self) -> bool { self.regs[0x33] & 0x80 != 0 }
    fn charge_target_mv(&self) -> f64 { [4100.0, 4150.0, 4200.0, 4360.0][((self.regs[0x33] >> 5) & 3) as usize] }
    pub fn charging(&self) -> bool { self.powered_or_standby() && self.external() && self.battery_present && self.charge_enabled() && self.level() < 0.999 }
    fn powered_or_standby(&self) -> bool { true }   // the charger runs from the adapter whether or not the outputs are up
    /// Charge current into the cell, mA: the programmed constant current, tapering over the last tenth.
    pub fn charge_ma(&self) -> f64 {
        if !self.charging() { return 0.0; }
        let set = CHARGE_MA[(self.regs[0x33] & 0x0f) as usize];
        let level = self.level();
        if level > 0.9 { (set * (1.0 - level) / 0.1).max(set * 0.1) } else { set }
    }
    /// Current out of the cell, mA: the whole load when nothing else feeds the system rail.
    pub fn discharge_ma(&self) -> f64 { if self.powered && !self.external() && self.battery_present { self.load_ma } else { 0.0 } }
    pub fn battery_mv(&self) -> f64 {
        if !self.battery_present { return 0.0; }
        let mut v = power::ocv(self.level());
        let (ichg, idis) = (self.charge_ma(), self.discharge_ma());
        if ichg > 0.0 { v = (v + ichg * 0.12).min(self.charge_target_mv()); }
        if idis > 0.0 { v -= idis * 0.15; }
        v.max(0.0)
    }
    /// The internal system rail (IPSOUT/APS), mV.
    pub fn aps_mv(&self) -> f64 { if self.external() { 4900.0 } else { self.battery_mv() } }

    // ---------------------------------------------------------------- time
    /// Advance to `now` (ns of emulated time): the cell charges or drains, the coulomb counters
    /// follow, and a held power key runs its timers.
    pub fn advance(&mut self, now: u64) -> PowerEvent {
        let dt = now.saturating_sub(self.now) as f64 / NS_PER_HOUR;
        self.now = now;
        let mut event = PowerEvent::None;
        if self.battery_present {
            let (ichg, idis) = (self.charge_ma(), self.discharge_ma());
            self.battery_mah = (self.battery_mah + (ichg - idis) * dt).clamp(0.0, self.capacity_mah);
            if self.regs[0xb8] & 0xc0 == 0x80 { self.coulomb_in += ichg * dt; self.coulomb_out += idis * dt; }
        }
        let charging = self.charging();
        if charging != self.was_charging {
            self.regs[0x45] |= if charging { 0x08 } else if self.external() && self.battery_present { 0x04 } else { 0 };
            self.was_charging = charging;
        }
        if self.powered {
            // system rail below VOFF (REG 31h[2:0]: 2.6 V + 0.1 V steps): the chip protects the cell
            let voff = 2600.0 + 100.0 * (self.regs[0x31] & 7) as f64;
            if !self.has_supply() || (!self.external() && self.battery_mv() < voff) { self.shutdown(); event = PowerEvent::Off; }
        }
        if self.key_down && self.powered {
            let held_ms = (now.saturating_sub(self.key_since) / 1_000_000) as u32;
            let pek = self.regs[0x36];
            let long_ms = [1000, 1500, 2000, 2500][((pek >> 4) & 3) as usize];
            let off_ms = [4000, 6000, 8000, 10000][(pek & 3) as usize];
            if !self.key_long_sent && held_ms >= long_ms { self.key_long_sent = true; self.regs[0x46] |= 0x01; }
            if pek & 0x08 != 0 && held_ms >= off_ms { self.shutdown(); self.key_down = false; event = PowerEvent::Off; }
        }
        event
    }

    /// The power key (PEK). A press while off starts the chip; while on, a release before the
    /// long-press time is a short press, and holding runs to the long-press interrupt and then
    /// to the forced shutdown `advance` delivers.
    pub fn key(&mut self, down: bool) -> PowerEvent {
        if down == self.key_down { return PowerEvent::None; }
        self.key_down = down;
        if down {
            self.key_since = self.now;
            self.key_long_sent = false;
            if !self.powered && self.has_supply() { self.power_up(); return PowerEvent::On; }
        } else if self.powered && !self.key_long_sent {
            self.regs[0x46] |= 0x02;
        }
        PowerEvent::None
    }

    /// Plug or pull the adapter on ACIN. Insertion starts a chip that is off.
    pub fn set_acin(&mut self, present: bool) -> PowerEvent {
        if present == self.acin { return PowerEvent::None; }
        self.acin = present;
        self.regs[0x44] |= if present { 0x40 } else { 0x20 };
        if present && !self.powered { self.power_up(); return PowerEvent::On; }
        PowerEvent::None
    }
    pub fn set_vbus(&mut self, present: bool) -> PowerEvent {
        if present == self.vbus { return PowerEvent::None; }
        self.vbus = present;
        self.regs[0x44] |= if present { 0x08 } else { 0x04 };
        self.regs[0x47] |= if present { 0x20 } else { 0x10 };
        if present && !self.powered { self.power_up(); return PowerEvent::On; }
        PowerEvent::None
    }
    pub fn set_battery_present(&mut self, present: bool) {
        if present == self.battery_present { return; }
        self.battery_present = present;
        self.regs[0x45] |= if present { 0x80 } else { 0x40 };
    }

    // ---------------------------------------------------------------- what the board reads off the pins
    pub fn dcdc1_mv(&self) -> u32 { if self.powered && self.regs[0x12] & 0x01 != 0 { 700 + 25 * (self.regs[0x26] & 0x7f) as u32 } else { 0 } }
    /// DCDC2: REG 12h bit 4, REG 23h[5:0], 0.7 V + 25 mV a step.
    pub fn dcdc2_mv(&self) -> u32 { if self.powered && self.regs[0x12] & 0x10 != 0 { 700 + 25 * (self.regs[0x23] & 0x3f) as u32 } else { 0 } }
    pub fn dcdc3_mv(&self) -> u32 { if self.powered && self.regs[0x12] & 0x02 != 0 { 700 + 25 * (self.regs[0x27] & 0x7f) as u32 } else { 0 } }
    pub fn ldo2_mv(&self) -> u32 { if self.powered && self.regs[0x12] & 0x04 != 0 { 1800 + 100 * (self.regs[0x28] >> 4) as u32 } else { 0 } }
    pub fn ldo3_mv(&self) -> u32 { if self.powered && self.regs[0x12] & 0x08 != 0 { 1800 + 100 * (self.regs[0x28] & 0x0f) as u32 } else { 0 } }
    /// GPIO0 as a low-noise LDO (REG 90h function 010): 1.8 V + 100 mV a step of REG 91h[7:4].
    pub fn ldoio0_mv(&self) -> u32 { if self.powered && self.regs[0x90] & 7 == 2 { 1800 + 100 * (self.regs[0x91] >> 4) as u32 } else { 0 } }
    /// The open-drain IRQ pin is pulled low: an enabled interrupt (REG 40h..43h, 4Ah) is latched
    /// (REG 44h..47h, 4Dh).
    pub fn irq_low(&self) -> bool { self.powered && ((0x40..=0x43).any(|r| self.regs[r] & self.regs[r + 4] != 0) || self.regs[0x4a] & self.regs[0x4d] != 0) }
    pub fn exten(&self) -> bool { self.powered && self.regs[0x12] & 0x40 != 0 }
    /// Level on GPIO0..2 as an open-drain output with a pull-up outside: `None` when the pin
    /// is not an output (input, ADC, floating, PWM).
    pub fn gpio_out(&self, n: usize) -> Option<bool> {
        let mode = self.regs[0x90 + if n == 0 { 0 } else { n + 1 }] & 7;
        if !self.powered { return None; }
        match (n, mode) {
            (0..=2, 0) => Some(self.regs[0x94] & (1 << n) != 0),
            (0..=2, 5) => Some(false),                                   // "low output"
            _ => None,
        }
    }
    /// Fraction of time GPIO1 or GPIO2 is pulled low: 1 or 0 as a plain output, the duty cycle in PWM mode.
    pub fn gpio_low_fraction(&self, n: usize) -> f64 {
        if !self.powered || !(1..=2).contains(&n) { return 0.0; }
        let mode = self.regs[0x91 + n] & 7;
        match mode {
            5 => 1.0,
            0 => if self.regs[0x94] & (1 << n) == 0 { 1.0 } else { 0.0 },
            2 => {
                // PWMn: period X·Y1, high for Y2 of Y1 (REG 98h..9Ah, 9Bh..9Dh)
                let base = if n == 1 { 0x98 } else { 0x9b };
                let (y1, y2) = (self.regs[base + 1] as f64, self.regs[base + 2] as f64);
                if y1 <= 0.0 { 0.0 } else { (1.0 - y2 / y1).clamp(0.0, 1.0) }
            }
            _ => 0.0,
        }
    }
    /// GPIO3 / GPIO4 as NMOS open-drain outputs (REG 95h selects the function, REG 96h the level).
    pub fn gpio34_out(&self, n: usize) -> Option<bool> {
        if !self.powered || self.regs[0x95] & 0x80 == 0 { return None; }
        let (function, bit) = if n == 3 { (self.regs[0x95] & 3, 0x01) } else { ((self.regs[0x95] >> 2) & 3, 0x02) };
        if function == 1 { Some(self.regs[0x96] & bit != 0) } else { None }
    }

    // ---------------------------------------------------------------- the register file
    fn adc12(value: f64, lsb: f64) -> (u8, u8) { let raw = (value / lsb).round().clamp(0.0, 4095.0) as u32; ((raw >> 4) as u8, (raw & 0x0f) as u8) }
    fn adc13(value: f64, lsb: f64) -> (u8, u8) { let raw = (value / lsb).round().clamp(0.0, 8191.0) as u32; ((raw >> 5) as u8, (raw & 0x1f) as u8) }
    fn coulomb_raw(&self, mah: f64) -> u32 {
        let rate = 25.0 * (1u32 << (self.regs[0x84] >> 6)) as f64;
        (mah * 3600.0 * rate / (65536.0 * 0.5)).round().clamp(0.0, u32::MAX as f64) as u32
    }

    pub fn reg(&self, r: u8) -> u8 {
        let en1 = self.regs[0x82];
        let pair = |hi: bool, v: (u8, u8)| if hi { v.0 } else { v.1 };
        let hi = r & 1 == 0;
        match r {
            0x00 => {
                let mut v = 0u8;
                if self.acin { v |= 0xc0; }
                if self.vbus { v |= 0x38; }
                if self.charge_ma() > 0.0 { v |= 0x04; }
                if self.external() { v |= 0x01; }
                v
            }
            0x01 => {
                let mut v = self.regs[0x01] & 0x10;
                if self.charging() { v |= 0x40; }
                if self.battery_present { v |= 0x20; }
                v
            }
            0x56 | 0x57 => pair(hi, if en1 & 0x20 != 0 && self.acin { Self::adc12(5000.0, 1.7) } else { (0, 0) }),
            0x58 | 0x59 => pair(hi, if en1 & 0x10 != 0 && self.acin { Self::adc12(self.load_ma + self.charge_ma(), 0.625) } else { (0, 0) }),
            0x5a | 0x5b => pair(hi, if en1 & 0x08 != 0 && self.vbus { Self::adc12(5000.0, 1.7) } else { (0, 0) }),
            0x5c | 0x5d => pair(hi, if en1 & 0x04 != 0 && self.vbus && !self.acin { Self::adc12(self.load_ma + self.charge_ma(), 0.375) } else { (0, 0) }),
            0x5e | 0x5f => pair(hi, if self.regs[0x83] & 0x80 != 0 { Self::adc12(self.temperature + 144.7, 0.1) } else { (0, 0) }),
            0x62 | 0x63 => pair(hi, if en1 & 0x01 != 0 { Self::adc12(2600.0, 0.8) } else { (0, 0) }),   // TS pin: no thermistor fitted
            0x70..=0x72 => {
                // battery instantaneous power, 24 bits: raw voltage × raw current / 2
                let v = (self.battery_mv() / 1.1).round();
                let i = (self.discharge_ma() / 0.5).round();
                let p = (v * i / 2.0) as u32;
                (p >> (8 * (0x72 - r) as u32)) as u8
            }
            0x78 | 0x79 => pair(hi, if en1 & 0x80 != 0 { Self::adc12(self.battery_mv(), 1.1) } else { (0, 0) }),
            0x7a | 0x7b => pair(hi, if en1 & 0x40 != 0 { Self::adc13(self.charge_ma(), 0.5) } else { (0, 0) }),
            0x7c | 0x7d => pair(hi, if en1 & 0x40 != 0 { Self::adc13(self.discharge_ma(), 0.5) } else { (0, 0) }),
            0x7e | 0x7f => pair(hi, if en1 & 0x02 != 0 { Self::adc12(self.aps_mv(), 1.4) } else { (0, 0) }),
            // input status of GPIO0..2 in the high nibble: an open-drain pin reads what it drives
            0x94 => { let out = self.regs[0x94] & 0x07; out | (out << 4) }
            0x96 => { let out = self.regs[0x96] & 0x03; out | (out << 4) }
            0xb0..=0xb3 => (self.coulomb_raw(self.coulomb_in) >> (8 * (0xb3 - r) as u32)) as u8,
            0xb4..=0xb7 => (self.coulomb_raw(self.coulomb_out) >> (8 * (0xb7 - r) as u32)) as u8,
            _ => self.regs[r as usize],
        }
    }

    pub fn set_reg(&mut self, r: u8, v: u8) {
        if self.log { eprintln!("[axp192] reg {:#04x} <- {:#04x}", r, v); }
        match r {
            0x00 | 0x01 | 0x03 | 0x56..=0x7f | 0xb0..=0xb7 => {}                     // read-only
            0x44..=0x47 | 0x4d => self.regs[r as usize] &= !v,                       // interrupt latches: write 1 to clear
            // EXTEN and DCDC2 appear in both REG 10h and REG 12h
            0x10 => { self.regs[0x10] = v; self.regs[0x12] = (self.regs[0x12] & !0x50) | ((v & 0x04) << 4) | ((v & 0x01) << 4); }
            0x12 => { self.regs[0x12] = v; self.regs[0x10] = (self.regs[0x10] & !0x05) | ((v & 0x40) >> 4) | ((v & 0x10) >> 4); }
            0x32 => { self.regs[0x32] = v & 0x7f; if v & 0x80 != 0 { self.shutdown(); } }
            0xb8 => { if v & 0x20 != 0 { self.coulomb_in = 0.0; self.coulomb_out = 0.0; } self.regs[0xb8] = v & !0x20; }
            _ => self.regs[r as usize] = v,
        }
    }
}

impl PowerChip for Axp192 {
    /// The rails (`ldoio0` is GPIO0 as an LDO), `irq` (the open-drain IRQ pin), `exten` (the
    /// EXTEN pin: the 5 V boost's enable), `gpio0`..`gpio4` as
    /// open-drain outputs and `pwm1`, `pwm2` (GPIO1, GPIO2 as current sinks, plain or PWM).
    fn out(&self, name: &str) -> Option<super::Out> {
        use super::Out;
        Some(match name {
            "dcdc1" => Out::Mv(self.dcdc1_mv()),
            "dcdc3" => Out::Mv(self.dcdc3_mv()),
            "dcdc2" => Out::Mv(self.dcdc2_mv()),
            "ldo2" => Out::Mv(self.ldo2_mv()),
            "ldo3" => Out::Mv(self.ldo3_mv()),
            "ldoio0" => Out::Mv(self.ldoio0_mv()),
            "irq" => Out::Level(if self.irq_low() { Some(false) } else { None }),
            "exten" => Out::Level(Some(self.exten())),
            "gpio0" => Out::Level(self.gpio_out(0)),
            "gpio1" => Out::Level(self.gpio_out(1)),
            "gpio2" => Out::Level(self.gpio_out(2)),
            "gpio3" => Out::Level(self.gpio34_out(3)),
            "gpio4" => Out::Level(self.gpio34_out(4)),
            "pwm1" => Out::LowShare(self.gpio_low_fraction(1)),
            "pwm2" => Out::LowShare(self.gpio_low_fraction(2)),
            _ => return None,
        })
    }
    fn out_names(&self) -> &'static [&'static str] { &["dcdc1", "dcdc2", "dcdc3", "ldo2", "ldo3", "ldoio0", "irq", "exten", "gpio0", "gpio1", "gpio2", "gpio3", "gpio4", "pwm1", "pwm2"] }
    fn powered(&self) -> bool { self.powered }
    fn advance(&mut self, now: u64, load_ma: f64) { self.load_ma = load_ma; Axp192::advance(self, now); }
    fn key(&mut self, down: bool) { Axp192::key(self, down); }
    fn set_usb(&mut self, present: bool) { self.set_acin(present); }
    fn set_bus5v(&mut self, present: bool) { self.set_vbus(present); }
    fn set_battery_present(&mut self, present: bool) { Axp192::set_battery_present(self, present); }
    fn set_battery_level(&mut self, fraction: f64) { self.set_level(fraction); }
    fn set_temperature(&mut self, celsius: f64) { self.temperature = celsius; }
    fn status(&self) -> PowerStatus {
        PowerStatus { chip: "AXP192", on: self.powered, usb: self.acin, bus5v: self.vbus, boost: self.exten(), load_ma: self.load_ma, battery_present: self.battery_present,
                      level: self.level(), battery_mv: self.battery_mv(), charging: self.charging(), charge_ma: self.charge_ma(), discharge_ma: self.discharge_ma() }
    }
}

impl I2cDevice for Axp192 {
    fn start(&mut self, read: bool) -> bool { self.p.start(read); self.powered }
    fn write(&mut self, b: u8) -> bool {
        if let Some(r) = self.p.write(b) { self.set_reg(r, b); self.p.ptr = self.p.ptr.wrapping_add(1); }
        true
    }
    fn read(&mut self) -> u8 { let v = self.reg(self.p.ptr); self.p.ptr = self.p.ptr.wrapping_add(1); v }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn wr(a: &mut Axp192, r: u8, v: u8) { a.start(false); I2cDevice::write(a, r); I2cDevice::write(a, v); }
    fn rd(a: &mut Axp192, r: u8) -> u8 { a.start(false); I2cDevice::write(a, r); a.start(true); I2cDevice::read(a) }

    #[test]
    fn identifies_and_reports_the_adapter_and_the_cell() {
        let mut a = Axp192::new();
        assert_eq!(rd(&mut a, 0x03), 0x03);
        assert_eq!(rd(&mut a, 0x00) & 0xc0, 0xc0, "ACIN present and usable");
        assert_eq!(rd(&mut a, 0x01) & 0x60, 0x60, "charging, battery present");
        a.set_acin(false);
        assert_eq!(rd(&mut a, 0x00) & 0xc4, 0, "no adapter, not charging");
        assert_eq!(rd(&mut a, 0x44) & 0x20, 0x20, "ACIN removal latched");
        wr(&mut a, 0x44, 0xff);
        assert_eq!(rd(&mut a, 0x44), 0);
    }

    #[test]
    fn battery_voltage_reads_back_in_adc_units() {
        let mut a = Axp192::new();
        a.set_acin(false);
        a.set_level(1.0);
        a.load_ma = 0.0;
        wr(&mut a, 0x82, 0xff);
        let raw = ((rd(&mut a, 0x78) as u32) << 4) | (rd(&mut a, 0x79) as u32 & 0x0f);
        assert!((raw as f64 * 1.1 - 4180.0).abs() < 2.0, "{raw}");
    }

    #[test]
    fn rails_follow_the_enable_and_voltage_registers() {
        let mut a = Axp192::new();
        wr(&mut a, 0x27, 103);
        assert_eq!(a.dcdc3_mv(), 700 + 25 * 103);
        wr(&mut a, 0x12, 0x01);
        assert_eq!((a.dcdc3_mv(), a.ldo2_mv(), a.ldo3_mv(), a.exten()), (0, 0, 0, false));
        wr(&mut a, 0x28, 0xf2);
        wr(&mut a, 0x12, 0x4d);
        assert_eq!((a.ldo2_mv(), a.ldo3_mv(), a.exten()), (3300, 2000, true));
        assert_eq!(rd(&mut a, 0x10) & 0x04, 0x04, "EXTEN mirrored into REG 10h");
    }

    #[test]
    fn the_led_and_the_lines_on_the_gpios() {
        let mut a = Axp192::new();
        wr(&mut a, 0x92, 0x02); wr(&mut a, 0x98, 0x00); wr(&mut a, 0x99, 0xff); wr(&mut a, 0x9a, 0xff);
        assert_eq!(a.gpio_low_fraction(1), 0.0, "PWM high all the time: LED off");
        wr(&mut a, 0x9a, 0x00);
        assert_eq!(a.gpio_low_fraction(1), 1.0);
        wr(&mut a, 0x93, 0x00); wr(&mut a, 0x94, 0x04);
        assert_eq!(a.gpio_out(2), Some(true));
        wr(&mut a, 0x95, 0x84); wr(&mut a, 0x96, 0x00);
        assert_eq!(a.gpio34_out(4), Some(false), "LCD reset held low");
        wr(&mut a, 0x96, 0x02);
        assert_eq!(a.gpio34_out(4), Some(true));
    }

    #[test]
    fn the_power_key_short_long_and_off() {
        let mut a = Axp192::new();
        wr(&mut a, 0x36, 0x4c);                              // long press 1 s, shutdown after 4 s
        a.advance(1_000_000);
        a.key(true); a.advance(200_000_000); a.key(false);
        assert_eq!(rd(&mut a, 0x46) & 3, 0x02, "short press");
        wr(&mut a, 0x46, 0x03);
        a.key(true); a.advance(1_400_000_000);
        assert_eq!(rd(&mut a, 0x46) & 3, 0x01, "long press");
        assert_eq!(a.advance(4_300_000_000), PowerEvent::Off);
        assert!(!a.powered && a.dcdc3_mv() == 0);
        a.key(false);
        assert_eq!(a.key(true), PowerEvent::On);
        assert_eq!(a.regs[0x36], 0x5d, "registers back at their defaults");
    }

    #[test]
    fn firmware_can_switch_the_chip_off_and_the_cell_drains_without_an_adapter() {
        let mut a = Axp192::new();
        a.set_acin(false);
        a.load_ma = 390.0;
        a.set_level(0.5);
        a.advance((NS_PER_HOUR / 4.0) as u64);
        assert!((a.level() - 0.25).abs() < 0.01);
        wr(&mut a, 0x32, 0xc6);
        assert!(!a.powered);
    }
}
