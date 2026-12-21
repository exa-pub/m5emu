//! Silergy SY6970 switch-mode charger with power path and OTG boost (I2C 0x6A), and the
//! register-compatible TI BQ25896 (I2C 0x6B) as a variant. From the Linux bq25890 driver,
//! XPowersLib and ESPHome (pinned in the README):
//!
//! - REG00 EN_HIZ b7, IINLIM 5:0 (100 mA + 50 mA steps); REG02 CONV_START b7, CONV_RATE b6;
//!   REG03 WD_RST b6, OTG_CONFIG b5, CHG_CONFIG b4, SYS_MIN 3:1; REG04 ICHG 6:0 (64 mA steps);
//!   REG06 VREG 7:2 (3840 mV + 16 mV); REG07 WATCHDOG 5:4; REG09 BATFET_DIS b5; REG0B VBUS_STAT
//!   7:5, CHRG_STAT 4:3, PG_STAT b2, VSYS_STAT b0; REG0E BATV 6:0 (2304 mV + 20 mV), REG0F SYSV,
//!   REG10 TSPCT (21 % + 0.465 %), REG11 VBUS_GD b7 and VBUSV 6:0 (2600 mV + 100 mV), REG12 ICHGR
//!   (50 mA), REG14 PN 5:3 and DEV_REV 1:0 ([bq25890_charger.c L177-L268], [L345-L348],
//!   [SY6970Constants.h L34-L75], [ESPHome sy6970.h L32-L85]).
//! - The part number tells the parts apart: SY6970 PN 001b, BQ25896 PN 000b
//!   ([ESPHome sy6970.cpp L13-L16]) with DEV_REV 10b ([bq25890_charger.c L1279-L1305],
//!   [BQ25896Constants.h L35]); XPowersLib expects DEV_REV 00b on the SY6970
//!   ([PowersSY6970.hpp L168-L172], [L974-L989]).
//! - When the I2C watchdog elapses the chip reverts CHG_CONFIG and STAT_DIS to their defaults
//!   ([ESPHome sy6970.h L68-L75]).
//!
//! The ADC registers hold 0 until the first conversion (XPowersLib reads a 0 BATV as no
//! battery); a CONV_START converts once and clears itself, CONV_RATE converts every second.
//!
//! Guesses: the BQ25896 has the SY6970's power-on values (IINLIM 500 mA, ICHG 2048 mA, VREG
//! 4208 mV, SYS_MIN 3.5 V, watchdog 40 s, charging enabled); a conversion completes at once; USB input reads as an SDP
//! port; pre-charge below 3.0 V; the NTC reads 25 °C as 50 %; no faults, no input-current
//! optimiser, no HVDCP / PumpExpress.
//!
//! [bq25890_charger.c L177-L268]: https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/power/supply/bq25890_charger.c#L177-L268
//! [L345-L348]: https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/power/supply/bq25890_charger.c#L345-L348
//! [bq25890_charger.c L1279-L1305]: https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/power/supply/bq25890_charger.c#L1279-L1305
//! [SY6970Constants.h L34-L75]: https://github.com/lewisxhe/XPowersLib/blob/17132a58605034281a47c4015f0d4fe08de5ac57/src/REG/SY6970Constants.h#L34-L75
//! [BQ25896Constants.h L35]: https://github.com/lewisxhe/XPowersLib/blob/17132a58605034281a47c4015f0d4fe08de5ac57/src/REG/BQ25896Constants.h#L35
//! [PowersSY6970.hpp L168-L172]: https://github.com/lewisxhe/XPowersLib/blob/17132a58605034281a47c4015f0d4fe08de5ac57/src/PowersSY6970.hpp#L168-L172
//! [L974-L989]: https://github.com/lewisxhe/XPowersLib/blob/17132a58605034281a47c4015f0d4fe08de5ac57/src/PowersSY6970.hpp#L974-L989
//! [ESPHome sy6970.h L32-L85]: https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/sy6970/sy6970.h#L32-L85
//! [ESPHome sy6970.h L68-L75]: https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/sy6970/sy6970.h#L68-L75
//! [ESPHome sy6970.cpp L13-L16]: https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/sy6970/sy6970.cpp#L13-L16
use crate::power::{Cell, PowerChip, PowerStatus, NS_PER_HOUR};
use crate::RegPtr;
use esp_periph::i2c::I2cDevice;

#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub enum Variant { Sy6970, Bq25896 }

/// Power-on values: the SY6970's from its datasheet (Rev. 0.1, the POR column).
const DEFAULTS: [u8; 21] = [0x48, 0x06, 0x1d, 0x1a, 0x20, 0x13, 0x5e, 0x9d, 0x03, 0x44, 0x73, 0, 0, 0x12, 0, 0, 0, 0, 0, 0, 0];

#[derive(emu_snap::Snap)]
pub struct Sy6970 {
    pub variant: Variant,
    pub regs: [u8; 21],
    p: RegPtr,
    pub cell: Cell,
    pub usb: bool,
    pub load_ma: f64,
    pub temperature: f64,
    now: u64,
    watchdog_kicked: u64,
    last_conversion: Option<u64>,
}
impl Default for Sy6970 { fn default() -> Self { Self::new(Variant::Sy6970) } }

impl Sy6970 {
    pub fn new(variant: Variant) -> Self {
        Sy6970 { variant, regs: DEFAULTS, p: RegPtr::default(), cell: Cell::new(1000.0, 0.7), usb: true, load_ma: 100.0, temperature: 25.0, now: 0, watchdog_kicked: 0, last_conversion: None }
    }
    fn part(&self) -> u8 { match self.variant { Variant::Sy6970 => 0x08, Variant::Bq25896 => 0x02 } }
    fn hiz(&self) -> bool { self.regs[0] & 0x80 != 0 }
    fn otg(&self) -> bool { self.regs[3] & 0x20 != 0 && !self.usb }
    fn batfet_off(&self) -> bool { self.regs[9] & 0x20 != 0 }
    fn input(&self) -> bool { self.usb && !self.hiz() }
    pub fn ichg_ma(&self) -> f64 { (self.regs[4] & 0x7f) as f64 * 64.0 }
    pub fn iinlim_ma(&self) -> f64 { 100.0 + (self.regs[0] & 0x3f) as f64 * 50.0 }
    pub fn vreg_mv(&self) -> f64 { 3840.0 + (self.regs[6] >> 2) as f64 * 16.0 }
    pub fn charging(&self) -> bool { self.input() && self.regs[3] & 0x10 != 0 && self.cell.present && !self.batfet_off() && self.cell.level() < 0.999 }
    pub fn charge_ma(&self) -> f64 {
        if !self.charging() { return 0.0; }
        let available = (self.iinlim_ma() * 0.9 * 5000.0 / 3800.0 - self.load_ma).max(0.0);   // what the input leaves for the cell (efficiency a guess)
        self.cell.taper(self.ichg_ma().min(available))
    }
    pub fn discharge_ma(&self) -> f64 { if !self.input() && self.cell.usable() && !self.batfet_off() { self.load_ma + if self.otg() { 100.0 } else { 0.0 } } else { 0.0 } }
    pub fn battery_mv(&self) -> f64 { self.cell.mv(self.charge_ma(), self.discharge_ma(), self.vreg_mv()) }
    fn convert(&mut self) {
        let vbat = if self.cell.present && !self.batfet_off() { self.battery_mv() } else { 0.0 };
        let sys_min = 3000.0 + ((self.regs[3] >> 1) & 7) as f64 * 100.0;
        let vsys = if self.input() { vbat.max(sys_min) + 50.0 } else { vbat };
        let code = |mv: f64, base: f64, step: f64| (((mv - base) / step).round().clamp(0.0, 127.0)) as u8;
        self.regs[0x0e] = code(vbat, 2304.0, 20.0);
        self.regs[0x0f] = code(vsys, 2304.0, 20.0);
        self.regs[0x10] = code(50.0 - (self.temperature - 25.0), 21.0, 0.465);
        self.regs[0x11] = if self.usb { 0x80 | code(5000.0, 2600.0, 100.0) } else { 0 };
        self.regs[0x12] = code(self.charge_ma(), 0.0, 50.0);
        self.last_conversion = Some(self.now);
    }
    fn status(&self) -> u8 {
        let vbus = if self.usb { 1 } else if self.otg() { 7 } else { 0 };
        let chrg = if self.charging() { if self.battery_mv() < 3000.0 { 1 } else { 2 } } else if self.input() && self.cell.present && self.cell.level() >= 0.999 { 3 } else { 0 };
        let sys_min = 3000.0 + ((self.regs[3] >> 1) & 7) as f64 * 100.0;
        (vbus << 5) | (chrg << 3) | if self.usb { 0x04 } else { 0 } | (self.input() && self.battery_mv() < sys_min) as u8
    }
    fn reg(&self, r: u8) -> u8 {
        match r {
            0x0b => self.status(),
            0x14 => self.part() | (self.regs[0x14] & 0x04),
            0x00..=0x13 => self.regs[r as usize],
            _ => 0,
        }
    }
    fn set_reg(&mut self, r: u8, v: u8) {
        match r {
            0x02 => { self.regs[2] = v & 0x7f; if v & 0x80 != 0 || v & 0x40 != 0 { self.convert(); } }
            0x03 => { if v & 0x40 != 0 { self.watchdog_kicked = self.now; } self.regs[3] = v & 0xbf; }
            0x07 => { self.watchdog_kicked = self.now; self.regs[7] = v; }
            0x0b..=0x13 => {}                                       // status and ADC: read-only
            0x14 => if v & 0x80 != 0 { self.regs = DEFAULTS; } else { self.regs[0x14] = v & 0x04 },
            0x00..=0x0a => self.regs[r as usize] = v,
            _ => {}
        }
    }
}

impl I2cDevice for Sy6970 {
    fn start(&mut self, read: bool) -> bool { self.p.start(read); true }
    fn write(&mut self, b: u8) -> bool {
        if let Some(r) = self.p.write(b) { self.set_reg(r, b); self.p.ptr = r.wrapping_add(1); }
        true
    }
    fn read(&mut self) -> u8 { let r = self.p.ptr; self.p.ptr = r.wrapping_add(1); self.reg(r) }
}

impl PowerChip for Sy6970 {
    /// `stat`: the open-drain STAT output, pulled low while charging unless STAT_DIS (REG07 b6)
    /// turns it off, released otherwise; `vbus`: the VBUS pin, 5 V from an adapter or the OTG
    /// boost at BOOSTV (REG0A 7:4, 4.55 V + 64 mV a step) ([F_STAT_DIS], [F_BOOSTV],
    /// [TBL_BOOSTV]), 0 without either. Faults blinking STAT are not modelled.
    ///
    /// [F_STAT_DIS]: https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/power/supply/bq25890_charger.c#L210
    /// [F_BOOSTV]: https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/power/supply/bq25890_charger.c#L229
    /// [TBL_BOOSTV]: https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/power/supply/bq25890_charger.c#L349
    fn out(&self, name: &str) -> Option<super::Out> {
        use super::Out;
        Some(match name {
            "stat" => Out::Level(if self.charging() && self.regs[7] & 0x40 == 0 { Some(false) } else { None }),
            "vbus" => Out::Mv(if self.usb { 5000 } else if self.otg() && self.powered() { 4550 + 64 * (self.regs[0x0a] >> 4) as u32 } else { 0 }),
            _ => return None,
        })
    }
    fn out_names(&self) -> &'static [&'static str] { &["stat", "vbus"] }
    fn powered(&self) -> bool { self.input() || (self.cell.usable() && !self.batfet_off()) }
    fn advance(&mut self, now: u64, load_ma: f64) {
        self.load_ma = load_ma;
        let hours = now.saturating_sub(self.now) as f64 / NS_PER_HOUR;
        self.now = now;
        let net = self.charge_ma() - self.discharge_ma();
        self.cell.flow(net, hours);
        // the I2C watchdog: CHG_CONFIG and STAT_DIS back to their defaults
        let timeout_s = [0u64, 40, 80, 160][((self.regs[7] >> 4) & 3) as usize];
        if timeout_s != 0 && now.saturating_sub(self.watchdog_kicked) >= timeout_s * 1_000_000_000 {
            self.regs[3] = (self.regs[3] & !0x10) | (DEFAULTS[3] & 0x10);
            self.regs[7] = (self.regs[7] & !0x40) | (DEFAULTS[7] & 0x40);
            self.watchdog_kicked = now;
        }
        if self.regs[2] & 0x40 != 0 && self.last_conversion.is_none_or(|t| now.saturating_sub(t) >= 1_000_000_000) { self.convert(); }
    }
    fn key(&mut self, _down: bool) {}
    fn set_usb(&mut self, present: bool) { self.usb = present; }
    fn set_bus5v(&mut self, _present: bool) {}
    fn set_battery_present(&mut self, present: bool) { self.cell.present = present; }
    fn set_battery_level(&mut self, fraction: f64) { self.cell.set_level(fraction); }
    fn set_temperature(&mut self, celsius: f64) { self.temperature = celsius; }
    fn status(&self) -> PowerStatus {
        PowerStatus { chip: match self.variant { Variant::Sy6970 => "SY6970", Variant::Bq25896 => "BQ25896" }, on: self.powered(), usb: self.usb, bus5v: false, boost: self.otg(),
                      load_ma: self.load_ma, battery_present: self.cell.present, level: self.cell.level(), battery_mv: self.battery_mv(), charging: self.charging(),
                      charge_ma: self.charge_ma(), discharge_ma: self.discharge_ma() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn wr(c: &mut Sy6970, r: u8, v: u8) { c.start(false); c.write(r); c.write(v); c.stop(); }
    fn rd(c: &mut Sy6970, r: u8, n: usize) -> Vec<u8> { c.start(false); c.write(r); c.start(true); let v = (0..n).map(|_| c.read()).collect(); c.stop(); v }

    #[test]
    fn xpowerslib_init_and_adc_readings() {
        let mut c = Sy6970::new(Variant::Sy6970);
        c.set_battery_level(0.5);
        // initImpl: getChipID() = REG14 & 03h == SY6970_DEV_REV (0), then disableWatchdog
        assert_eq!(rd(&mut c, 0x14, 1)[0] & 0x03, 0x00);
        let r7 = rd(&mut c, 0x07, 1)[0];
        wr(&mut c, 0x07, r7 & 0xcf);
        assert_eq!(rd(&mut c, 0x0e, 1)[0], 0, "no conversion yet: getBattVoltage() is 0");
        // enableMeasure(CONTINUOUS): REG02 |= C0h
        let r2 = rd(&mut c, 0x02, 1)[0];
        wr(&mut c, 0x02, r2 | 0xc0);
        let vbat = (rd(&mut c, 0x0e, 1)[0] & 0x7f) as f64 * 20.0 + 2304.0;
        assert!((vbat - c.battery_mv()).abs() <= 10.0, "getBattVoltage {vbat}");
        let vbus = rd(&mut c, 0x11, 1)[0];
        assert_eq!((vbus & 0x7f) as u32 * 100 + 2600, 5000, "getVbusVoltage");
        let st = rd(&mut c, 0x0b, 1)[0];
        assert_eq!(((st >> 3) & 3, st & 0x04), (2, 0x04), "fast charge, power good");
        assert!((rd(&mut c, 0x12, 1)[0] & 0x7f) as f64 * 50.0 > 0.0, "getChargeCurrent");
    }

    #[test]
    fn esphome_tells_the_parts_apart_and_the_watchdog_reverts_charging() {
        let mut b = Sy6970::new(Variant::Bq25896);
        let s = Sy6970::new(Variant::Sy6970);
        assert_eq!(b.reg(0x14) & 0x38, 0x00, "BQ25896 PN");
        assert_eq!(s.reg(0x14) & 0x38, 0x08, "SY6970 PN");
        assert_eq!(b.reg(0x14) & 0x03, 0x02, "BQ25896 DEV_REV");
        // charging off, watchdog left at 40 s: after 40 s CHG_CONFIG is back on
        let r3 = rd(&mut b, 0x03, 1)[0];
        wr(&mut b, 0x03, r3 & !0x10);
        assert!(!b.charging());
        b.advance(41_000_000_000, 100.0);
        assert!(b.charging());
        // OTG on battery
        b.set_usb(false);
        let r3 = rd(&mut b, 0x03, 1)[0];
        wr(&mut b, 0x03, r3 | 0x20);
        assert_eq!(rd(&mut b, 0x0b, 1)[0] >> 5, 7);
        assert!(PowerChip::status(&b).boost);
    }

    #[test]
    fn stat_and_vbus_are_outputs() {
        use crate::power::Out;
        let mut c = Sy6970::new(Variant::Sy6970);
        c.set_battery_level(0.5);
        assert_eq!(c.out("stat"), Some(Out::Level(Some(false))), "charging: STAT low");
        assert_eq!(c.out("vbus"), Some(Out::Mv(5000)));
        let r7 = c.regs[7];
        wr(&mut c, 0x07, r7 | 0x40);
        assert_eq!(c.out("stat"), Some(Out::Level(None)), "STAT_DIS");
        c.set_usb(false);
        assert_eq!(c.out("vbus"), Some(Out::Mv(0)));
        let r3 = c.regs[3];
        wr(&mut c, 0x03, r3 | 0x20);
        assert_eq!(c.out("vbus"), Some(Out::Mv(4550 + 64 * 7)), "OTG boost at the default BOOSTV 0111b");
    }
}
