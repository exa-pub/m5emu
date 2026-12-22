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
//! | 92h..9Ah   | LDO voltages, 0.5 V + 0.1 V per step (CPUSLDO in 98h: 50 mV)     |
//! | A4h        | battery percentage                                               |
use crate::power::{Cell, PowerChip, PowerStatus, NS_PER_HOUR};
use crate::RegPtr;
use esp_periph::i2c::I2cDevice;

/// Outputs enabled in register 90h, by bit.
#[derive(Clone, Copy, PartialEq, Eq, Debug, emu_snap::Snap)]
pub enum Ldo { Aldo1 = 0, Aldo2 = 1, Aldo3 = 2, Aldo4 = 3, Bldo1 = 4, Bldo2 = 5, Cpusldo = 6, Dldo1 = 7 }

/// The bits of register `r` a write changes: the RW bits of the datasheet's register tables
/// (V1.4 §6.13.2); registers it does not describe take every bit (a guess).
fn writable(r: u8) -> u8 {
    match r {
        0x20 | 0x21 | 0x5d => 0,
        0x12 | 0x91 | 0x58 | 0x68 => if r == 0x12 { 0x08 } else { 0x01 },
        0x13 | 0x16 | 0x22 | 0x24 | 0x64 | 0x6a => 0x07,
        0x14 => 0x70,
        0x15 | 0x18 | 0x61 => 0x0f,
        0x17 => 0x04, 0x19 => 0x37,
        0x23 | 0x27 | 0x30 | 0x5c | 0x86 => 0x3f,
        0x25 | 0x26 | 0x50 | 0x62 | 0x63 | 0x82 | 0x92..=0x9a => 0x1f,
        0x2b => 0xcf, 0x36 => 0xc0, 0x42 => 0xdf, 0x59 => 0x5f, 0x65 => 0x03, 0x67 => 0xf7, 0x69 => 0x37,
        0x80 | 0x85 => 0x7f,
        0xa2 => 0x31,
        _ => 0xff,
    }
}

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
    was_charging: bool,
    /// power-on values a board's factory programming (OTP) sets differently
    otp: &'static [(u8, u8)],
}
impl Default for Axp2101 { fn default() -> Self { Self::new() } }

impl Axp2101 {
    pub fn new() -> Self {
        let mut a = Axp2101 { regs: [0; 256], p: RegPtr::default(), cell: Cell::new(500.0, 0.8), usb: true, bus5v: false, temperature: 32.0, load_ma: 80.0,
                              powered: true, shutdowns: 0, key_down: false, key_since: 0, key_long_sent: false, now: 0, was_charging: false, otp: &[] };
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
        // the datasheet's reset defaults (V1.4 §6.13.2); what it marks EFUSE is a generic part's
        // guess: DCDC1 on at 3.3 V, the LDO codes at 3.3 V
        for &(r, v) in &[(0x03u8, 0x4au8), (0x10, 0x30), (0x13, 0x03), (0x14, 0x60), (0x15, 0x06), (0x16, 0x04), (0x18, 0x0a), (0x19, 0x06), (0x1a, 0xa1), (0x22, 0x06), (0x23, 0x3f),
                         (0x24, 0x06), (0x25, 0x1b), (0x26, 0x08), (0x27, 0x14), (0x30, 0x03), (0x40, 0xff), (0x41, 0xfc), (0x42, 0x5f), (0x50, 0x12), (0x52, 0x02), (0x53, 0x01),
                         (0x54, 0x29), (0x55, 0x58), (0x56, 0x3e), (0x57, 0x4c), (0x59, 0x14), (0x5a, 0x37), (0x5b, 0x1e), (0x5c, 0x02), (0x5d, 0x58), (0x61, 0x05), (0x62, 0x0a),
                         (0x63, 0x15), (0x64, 0x03), (0x65, 0x02), (0x67, 0xe6), (0x68, 0x01), (0x69, 0x01), (0x6a, 0x03), (0x80, 0x01), (0x82, 0x12), (0x83, 0x14), (0x84, 0x6a), (0x85, 0x1c),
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
    fn charge_target_mv(&self) -> f64 { match self.regs[0x64] & 7 { 0 => 5000.0, 1 => 4000.0, 2 => 4100.0, 4 => 4350.0, 5 => 4400.0, _ => 4200.0 } }
    /// REG 62h: 25 mA steps to 200 mA, 100 mA steps above up to 1 A (codes beyond are reserved).
    fn charge_set_ma(&self) -> f64 { let n = (self.regs[0x62] & 0x1f).min(16) as f64; if n <= 8.0 { n * 25.0 } else { 200.0 + (n - 8.0) * 100.0 } }
    pub fn charging(&self) -> bool { self.external() && self.cell.present && self.charge_enabled() && self.cell.level() < 0.999 }
    pub fn charge_ma(&self) -> f64 { if self.charging() { self.cell.taper(self.charge_set_ma()) } else { 0.0 } }
    pub fn discharge_ma(&self) -> f64 { if self.powered && !self.external() && self.cell.present { self.load_ma } else { 0.0 } }
    pub fn battery_mv(&self) -> f64 { self.cell.mv(self.charge_ma(), self.discharge_ma(), self.charge_target_mv()) }

    /// An LDO's output, mV; 0 while it or the chip is off. ALDO1..4, BLDO1..2 and DLDO1 are
    /// 0.5 V + 100 mV a step; CPUSLDO (98h) is 0.5 V + 50 mV a step up to 1.4 V ([datasheet]
    /// V1.4 §6.13.2.83, p. 55; XPowersLib's `XPOWERS_AXP2101_CPUSLDO_VOL_STEPS` is 50 too). The
    /// table's last code, 10011 for 1.40 V, does not fit its own step (1.40 V is 10010); the codes
    /// above 10010 are taken as 1.4 V, a guess.
    ///
    /// [datasheet]: https://github.com/lewisxhe/XPowersLib/blob/17132a58605034281a47c4015f0d4fe08de5ac57/datasheet/AXP2101_Datasheet_V1.4_en.pdf
    pub fn ldo_mv(&self, ldo: Ldo) -> u32 {
        if !self.powered || self.regs[0x90] & (1 << ldo as u8) == 0 { return 0; }
        let code = (self.regs[0x92 + ldo as usize] & 0x1f) as u32;
        if ldo == Ldo::Cpusldo { 500 + 50 * code.min(0x12) } else { 500 + 100 * code }
    }
    pub fn ldo_on(&self, ldo: Ldo) -> bool { self.ldo_mv(ldo) > 0 }
    /// The power key (on PWRON) is held down: boards that also bring the key to a GPIO read it.
    pub fn key_down(&self) -> bool { self.key_down }
    pub fn dcdc_on(&self, n: usize) -> bool { self.powered && self.regs[0x80] & (1 << (n - 1)) != 0 }
    /// DCDC`n`'s output (1..5), mV; 0 while it or the chip is off. The voltage codes in 82h..86h
    /// as XPowersLib decodes them ([getDC1Voltage..getDC5Voltage]): DCDC1 1.5 V + 100 mV a step;
    /// DCDC2..4 0.5 V + 10 mV up to code 70, then 1.22 V + 20 mV (DCDC3 from code 88 1.6 V +
    /// 100 mV); DCDC5 1.4 V + 100 mV, code 19h being 1.2 V.
    ///
    /// [getDC1Voltage..getDC5Voltage]: https://github.com/lewisxhe/XPowersLib/blob/17132a58605034281a47c4015f0d4fe08de5ac57/src/XPowersAXP2101.hpp#L1449-L1740
    pub fn dcdc_mv(&self, n: usize) -> u32 {
        if !(1..=5).contains(&n) || !self.dcdc_on(n) { return 0; }
        let v = self.regs[0x81 + n] as u32;
        let (fine, mid) = (v & 0x7f, |c: u32| 1220 + 20 * (c - 71));
        match n {
            1 => 1500 + 100 * (v & 0x1f),
            2 | 4 => if fine < 71 { 500 + 10 * fine } else { mid(fine) },
            3 => if fine < 71 { 500 + 10 * fine } else if fine < 88 { mid(fine) } else { 1600 + 100 * (fine - 88) },
            _ => if v & 0x1f == 0x19 { 1200 } else { 1400 + 100 * (v & 0x1f) },
        }
    }
    /// DLDO2, enabled by bit 0 of 91h, 0.5 V + 100 mV a step in 9Ah ([getDLDO2Voltage]); 0 while
    /// it or the chip is off.
    ///
    /// [getDLDO2Voltage]: https://github.com/lewisxhe/XPowersLib/blob/17132a58605034281a47c4015f0d4fe08de5ac57/src/XPowersAXP2101.hpp#L2118-L2156
    pub fn dldo2_mv(&self) -> u32 { if !self.powered || self.regs[0x91] & 1 == 0 { 0 } else { 500 + 100 * (self.regs[0x9a] & 0x1f) as u32 } }

    /// The open-drain IRQ pin is pulled low: an enabled interrupt (40h..42h) is latched (48h..4Ah).
    pub fn irq_low(&self) -> bool { self.powered && (0x40..=0x42).any(|r| self.regs[r] & self.regs[r + 8] != 0) }
    /// Latch an interrupt; what ends its condition clears the latch of the opposite one (`ends`).
    fn raise(&mut self, reg: usize, bit: u8, ends: u8) { self.regs[reg] = (self.regs[reg] & !ends) | bit; }

    pub fn reg(&self, r: u8) -> u8 {
        let w14 = |mv: f64| (mv.clamp(0.0, 16383.0)) as u16;
        match r {
            0x00 => (if self.external() { 0x20 } else { 0 }) | (if self.cell.present { 0x08 } else { 0 }) | 0x10,
            0x01 => {
                let direction = if self.charging() { 1 } else if self.discharge_ma() > 0.0 { 2 } else { 0 };
                let phase = if !self.charging() { if self.external() && self.cell.level() >= 0.999 { 4 } else { 5 } } else if self.cell.level() > 0.9 { 3 } else { 2 };
                // bit 3 is set only while the input-voltage limit holds the charger back (VINDPM)
                (direction << 5) | phase | (if self.powered { 0x10 } else { 0 })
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
            // the software restart (bit 1) is not modelled
            0x10 => { self.regs[0x10] = v & !0x03; if v & 0x01 != 0 { self.shutdown(); } }
            0x48..=0x4a => self.regs[r as usize] &= !v,
            _ => { let w = writable(r); self.regs[r as usize] = (self.regs[r as usize] & !w) | (v & w); }
        }
    }
}

impl PowerChip for Axp2101 {
    /// The rails by their datasheet names (`dcdc1`..`dcdc5`, `aldo1`..`aldo4`, `bldo1`, `bldo2`,
    /// `cpusldo`, `dldo1`, `dldo2`), in mV; `pwron`, the key's pin; `irq`, the open-drain IRQ pin.
    fn out(&self, name: &str) -> Option<super::Out> {
        if let Some(n) = name.strip_prefix("dcdc").and_then(|n| n.parse::<usize>().ok()).filter(|n| (1..=5).contains(n)) { return Some(super::Out::Mv(self.dcdc_mv(n))); }
        if name == "dldo2" { return Some(super::Out::Mv(self.dldo2_mv())); }
        // PWRON: the key's input, pulled up inside, low while the key to ground is held
        if name == "pwron" { return Some(super::Out::Level(Some(!self.key_down))); }
        if name == "irq" { return Some(super::Out::Level(if self.irq_low() { Some(false) } else { None })); }
        let ldo = match name {
            "aldo1" => Ldo::Aldo1, "aldo2" => Ldo::Aldo2, "aldo3" => Ldo::Aldo3, "aldo4" => Ldo::Aldo4,
            "bldo1" => Ldo::Bldo1, "bldo2" => Ldo::Bldo2, "cpusldo" => Ldo::Cpusldo, "dldo1" => Ldo::Dldo1,
            _ => return None,
        };
        Some(super::Out::Mv(self.ldo_mv(ldo)))
    }
    fn out_names(&self) -> &'static [&'static str] { &["dcdc1", "dcdc2", "dcdc3", "dcdc4", "dcdc5", "aldo1", "aldo2", "aldo3", "aldo4", "bldo1", "bldo2", "cpusldo", "dldo1", "dldo2", "pwron", "irq"] }
    fn powered(&self) -> bool { self.powered }
    fn advance(&mut self, now: u64, load_ma: f64) {
        self.load_ma = load_ma;
        let hours = now.saturating_sub(self.now) as f64 / NS_PER_HOUR;
        self.now = now;
        let net = self.charge_ma() - self.discharge_ma();
        self.cell.flow(net, hours);
        // REG 4Ah bit 3: a charge started; bit 4: it ended with a full cell
        if self.charging() != self.was_charging {
            self.was_charging = !self.was_charging;
            if self.was_charging { self.raise(0x4a, 0x08, 0x18); }
            else if self.external() && self.cell.level() >= 0.999 { self.raise(0x4a, 0x10, 0x18); }
        }
        if self.powered && (!self.has_supply() || (!self.external() && self.battery_mv() < 2600.0 + 100.0 * (self.regs[0x24] & 7) as f64)) { self.shutdown(); }
        if self.key_down && self.powered {
            let held_ms = (now.saturating_sub(self.key_since) / 1_000_000) as u32;
            let t = self.regs[0x27];
            let long_ms = [1000, 1500, 2000, 2500][((t >> 4) & 3) as usize];
            let off_ms = [4000, 6000, 8000, 10000][((t >> 2) & 3) as usize];
            if !self.key_long_sent && held_ms >= long_ms { self.key_long_sent = true; self.raise(0x49, 0x04, 0); }
            if self.regs[0x22] & 0x02 != 0 && held_ms >= off_ms { self.shutdown(); self.key_down = false; }
        }
    }
    fn key(&mut self, down: bool) {
        if down == self.key_down { return; }
        self.key_down = down;
        // the pin's edges: 49h bit 1 for the press (it falls), bit 0 for the release
        if self.powered { self.raise(0x49, if down { 0x02 } else { 0x01 }, 0); }
        if down {
            self.key_since = self.now; self.key_long_sent = false;
            if !self.powered && self.has_supply() { self.power_up(); }
        } else if self.powered && !self.key_long_sent {
            self.raise(0x49, 0x08, 0);
        }
    }
    fn set_usb(&mut self, present: bool) {
        if present == self.usb { return; }
        self.usb = present;
        self.raise(0x49, if present { 0x80 } else { 0x40 }, 0xc0);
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
        self.raise(0x49, if present { 0x20 } else { 0x10 }, 0x30);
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
        // datasheet V1.4 REG 98: 00000 0.50 V, 00001 0.55 V .. 1.40 V
        write(&mut a, 0x98, 0x01); write(&mut a, 0x90, 0x40);
        assert_eq!(a.ldo_mv(Ldo::Cpusldo), 550);
        write(&mut a, 0x98, 0x12);
        assert_eq!(a.ldo_mv(Ldo::Cpusldo), 1400);
    }

    /// XPowersLib's isVbusIn is `REG 01h bit 3 == 0 && VBUS good`; the interrupts of the key's
    /// edges and of the charger, and what clears them, are the datasheet's §6.13.2.44/45.
    #[test]
    fn vbus_is_seen_and_the_irq_pin_follows_the_latches() {
        use crate::power::Out;
        let mut a = Axp2101::new();
        assert_eq!(read(&mut a, 0x01) & 0x08, 0, "not in VINDPM");
        for r in 0x40..=0x42 { write(&mut a, r, 0); }
        write(&mut a, 0x41, 0x83);
        assert_eq!(a.out("irq"), Some(Out::Level(None)));
        a.key(true);
        assert_eq!((read(&mut a, 0x49) & 0x0f, a.out("irq")), (0x02, Some(Out::Level(Some(false)))));
        a.key(false);
        assert_eq!(read(&mut a, 0x49) & 0x0f, 0x0b, "both edges and a short press");
        write(&mut a, 0x49, 0xff);
        assert_eq!(a.out("irq"), Some(Out::Level(None)));
        a.set_usb(false);
        assert_eq!(read(&mut a, 0x49) & 0xc0, 0x40);
        a.set_usb(true);
        assert_eq!(read(&mut a, 0x49) & 0xc0, 0x80, "insertion clears removal");
        write(&mut a, 0x64, 0xff);
        assert_eq!(read(&mut a, 0x64), 0x07, "reserved bits read 0");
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

    #[test]
    fn the_dcdcs_and_dldo2_are_outputs_by_name() {
        use crate::power::Out;
        let mut a = Axp2101::new();
        // power-on: DCDC1 at code 12h (3.3 V) is the only DCDC on; DLDO2 is off
        assert_eq!(a.out("dcdc1"), Some(Out::Mv(3300)));
        assert_eq!((a.out("dcdc3"), a.out("dldo2")), (Some(Out::Mv(0)), Some(Out::Mv(0))));
        write(&mut a, 0x80, 0x1f);
        // DCDC2 code 14h: 0.5 V + 20 × 10 mV; DCDC3 6Ah: 1.6 V + 18 × 100 mV; DCDC4 1Ch: 0.78 V
        assert_eq!(a.out("dcdc2"), Some(Out::Mv(700)));
        assert_eq!(a.out("dcdc3"), Some(Out::Mv(3400)));
        assert_eq!(a.out("dcdc4"), Some(Out::Mv(780)));
        write(&mut a, 0x83, 71);
        assert_eq!(a.out("dcdc2"), Some(Out::Mv(1220)));
        write(&mut a, 0x86, 0x19);
        assert_eq!(a.out("dcdc5"), Some(Out::Mv(1200)), "code 19h is 1.2 V");
        write(&mut a, 0x91, 0x01);
        assert_eq!(a.out("dldo2"), Some(Out::Mv(500 + 100 * 0x0e)));
        assert!(a.out_names().iter().all(|n| a.out(n).is_some()));
        assert_eq!(a.out("dcdc6"), None);
    }

    /// An hour at the programmed 300 mA (62h = 9) puts 300 mAh into the cell; without the enable of
    /// 18h, or off USB, nothing flows in.
    #[test]
    fn the_cell_fills_at_the_programmed_current() {
        let mut a = Axp2101::new();
        a.set_battery_level(0.2);
        a.set_usb(true);
        write(&mut a, 0x18, 0x02); write(&mut a, 0x62, 0x09);
        let (before, full) = (a.cell.level(), a.cell.capacity_mah);
        for h in 0..=60u64 { PowerChip::advance(&mut a, h * 60_000_000_000, 100.0); }
        assert!(((a.cell.level() - before) * full - 300.0).abs() < 1.0, "{} mAh", (a.cell.level() - before) * full);
        write(&mut a, 0x18, 0x00);
        let level = a.cell.level();
        PowerChip::advance(&mut a, 2 * 3_600_000_000_000, 100.0);
        assert_eq!(a.cell.level(), level);
    }
}
