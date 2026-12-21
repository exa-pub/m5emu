//! Texas Instruments BQ27220 single-cell fuel gauge (I2C 0x55), from SensorLib, ESPHome and
//! M5Unified (pinned in the README):
//!
//! - Standard commands are 16-bit words, little end first, at even addresses: AtRate 02h,
//!   temperature 06h (0.1 K), voltage 08h (mV), BatteryStatus 0Ah, current 0Ch (mA, signed),
//!   remaining capacity 10h, full-charge capacity 12h (mAh), time to empty 16h (min, FFFFh
//!   when not discharging), time to full 18h, cycle count 2Ah, state of charge 2Ch (%),
//!   state of health 2Eh, charging voltage 30h, charging current 32h, OperationStatus 3Ah,
//!   design capacity 3Ch ([GaugeBQ27220.hpp L1344-L1381], [ESPHome bq27220.cpp L14-L26]).
//!   SensorLib reads 54 bytes from 02h in one burst ([L679-L690]); M5Unified reads its current
//!   from 14h ([BQ27220_Class.inl L61]), modelled as the average current.
//! - Subcommands are written to 00h, little end first; their reply is echoed at 3Eh/3Fh and
//!   comes in the MAC data buffer 40h..5Fh with its checksum 60h and length 61h; SensorLib
//!   waits until 00h reads FFA5h ([GaugeBQ27220.hpp L1063-L1125]). DEVICE_NUMBER (0001h)
//!   answers 0220h ([ESPHome bq27220.cpp L28-L42], [GaugeBQ27220.hpp L1283-L1306]).
//! - BatteryStatus: DSG b0, BATTPRES b3, FC b9, FD b15; OperationStatus: SEC 2:1 (1 full
//!   access, 2 unsealed, 3 sealed), INITCOMP b5, CFGUPDATE b10 ([GaugeBQ27220.hpp L116-L177],
//!   [L40-L70], [L634-L639]).
//!
//! The gauge counts what flows through its own cell model (`PowerChip`, for a board where it is
//! the only power part), or what a board's charger model reports (`follow`).
//!
//! The default unseal key is 0414h then 3672h ([GaugeBQ27220.hpp L1129-L1142]).
//!
//! - Data memory: an address of 9000h and up written to 3Eh/3Fh (as one write, or a byte to each
//!   as SensorLib does, [L1243-L1271]) brings the 32 bytes from there into the MAC buffer;
//!   bytes written after the address or to 40h.. replace them, and MACDataSum (60h) with
//!   MACDataLen (61h, the data plus 4) stores them when the sum is 0FFh minus the low byte of the
//!   sum of the address and data bytes. Values are big-endian. Design Capacity (929Fh) is what
//!   DesignCapacity() (3Ch) reports, Full Charge Capacity (929Dh) what FullChargeCapacity() (12h)
//!   does (SensorLib's `setNewCapacity`). Waveshare's ESP32-S3-Touch-LCD-1.85B BSP reads its battery
//!   profile from there, writes what differs inside CFGUPDATE and reads it back to check.
//!
//! Guesses: the firmware and hardware versions (0102h…, 00A0h) are made up; the security level
//! starts sealed, goes to unsealed after the default unseal key and to full access after two
//! FFFFh words (an unprogrammed full-access key); data memory holds zeros but for the design and
//! full-charge capacities (929Fh, 929Dh: the cell's) and takes writes while unsealed, in or out
//! of CFGUPDATE; the subcommand checksum is the one's complement of the byte sum of the
//! subcommand and its data; cycle count 0, health 100 %.
//!
//! [L1243-L1271]: https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/gauge/ti/GaugeBQ27220.hpp#L1243-L1271
//!
//! [GaugeBQ27220.hpp L1344-L1381]: https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/gauge/ti/GaugeBQ27220.hpp#L1344-L1381
//! [L679-L690]: https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/gauge/ti/GaugeBQ27220.hpp#L679-L690
//! [GaugeBQ27220.hpp L1063-L1125]: https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/gauge/ti/GaugeBQ27220.hpp#L1063-L1125
//! [GaugeBQ27220.hpp L1283-L1306]: https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/gauge/ti/GaugeBQ27220.hpp#L1283-L1306
//! [GaugeBQ27220.hpp L116-L177]: https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/gauge/ti/GaugeBQ27220.hpp#L116-L177
//! [GaugeBQ27220.hpp L1129-L1142]: https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/gauge/ti/GaugeBQ27220.hpp#L1129-L1142
//! [L40-L70]: https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/gauge/ti/GaugeBQ27220.hpp#L40-L70
//! [L634-L639]: https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/gauge/ti/GaugeBQ27220.hpp#L634-L639
//! [ESPHome bq27220.cpp L14-L26]: https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/bq27220/bq27220.cpp#L14-L26
//! [ESPHome bq27220.cpp L28-L42]: https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/bq27220/bq27220.cpp#L28-L42
//! [BQ27220_Class.inl L61]: https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/power/BQ27220_Class.inl#L61
use crate::power::{Cell, PowerChip, PowerStatus, NS_PER_HOUR};
use crate::RegPtr;
use esp_periph::i2c::I2cDevice;

/// Where data memory starts, and the capacities in it (TI BQ27220 TRM, data memory table;
/// SensorLib `BQ27220_ROM_DESIGN_CAPACITY` 929Fh, `BQ27220_ROM_FULL_CHARGE_CAPACITY` 929Dh).
const DM_START: u16 = 0x9000;
const DM_DESIGN_CAPACITY: u16 = 0x929f;
const DM_FULL_CHARGE_CAPACITY: u16 = 0x929d;

#[derive(emu_snap::Snap)]
pub struct Bq27220 {
    pub cell: Cell,
    /// when the gauge runs its own cell: an adapter feeds a charger in front of it
    pub usb: bool,
    pub charge_set_ma: f64,
    pub load_ma: f64,
    pub temperature: f64,
    /// current into the cell now, mA (negative while discharging)
    pub current_ma: f64,
    pub battery_mv: f64,
    /// SEC field of OperationStatus
    pub security: u8,
    cfg_update: bool,
    control: u16,
    mac_cmd: u16,
    mac: [u8; 32],
    mac_len: u8,
    keys: Vec<u16>,
    /// data memory, by address (big-endian values)
    dm: std::collections::BTreeMap<u16, u8>,
    /// the MACDataSum written for a data memory block, waiting for MACDataLen
    dm_sum: Option<u8>,
    p: RegPtr,
    written: Vec<u8>,
    now: u64,
}
impl Default for Bq27220 { fn default() -> Self { Self::new(Cell::new(1000.0, 0.7)) } }

impl Bq27220 {
    pub fn new(cell: Cell) -> Self {
        let mut g = Bq27220 { cell, usb: false, charge_set_ma: 500.0, load_ma: 80.0, temperature: 25.0, current_ma: 0.0, battery_mv: 0.0, security: 3, cfg_update: false,
                              control: 0, mac_cmd: 0, mac: [0; 32], mac_len: 0, keys: Vec::new(), dm: Default::default(), dm_sum: None, p: RegPtr::default(), written: Vec::new(), now: 0 };
        let cap = (g.cell.capacity_mah.round() as u16).to_be_bytes();
        for (a, v) in [(DM_DESIGN_CAPACITY, cap), (DM_FULL_CHARGE_CAPACITY, cap)] { g.dm.insert(a, v[0]); g.dm.insert(a + 1, v[1]); }
        g.follow(&g.cell.clone(), 0.0, g.load_ma);
        g
    }
    /// Take the state of a cell a board's charger model keeps, with the current into it.
    pub fn follow(&mut self, cell: &Cell, charge_ma: f64, discharge_ma: f64) {
        self.cell = *cell;
        self.current_ma = charge_ma - discharge_ma;
        self.battery_mv = cell.mv(charge_ma, discharge_ma, 4200.0);
    }
    fn own_flows(&self) -> (f64, f64) {
        let charge = if self.usb && self.cell.present && self.cell.level() < 0.999 { self.cell.taper(self.charge_set_ma) } else { 0.0 };
        let discharge = if !self.usb && self.cell.usable() { self.load_ma } else { 0.0 };
        (charge, discharge)
    }
    fn word(&self, r: u8) -> u16 {
        // the gauge counts in the capacity its data memory gives it (929Dh), whatever the cell holds
        let fcc = u16::from_be_bytes([self.dm_byte(DM_FULL_CHARGE_CAPACITY), self.dm_byte(DM_FULL_CHARGE_CAPACITY + 1)]) as f64;
        let rm = (fcc * self.cell.level()).round();
        let present = self.cell.present;
        match r {
            0x00 => self.control,
            0x06 | 0x28 => ((self.temperature + 273.15) * 10.0).round() as u16,
            0x08 => if present { self.battery_mv.round() as u16 } else { 0 },
            0x0a => {
                let mut s = 0u16;
                if self.current_ma <= 0.0 { s |= 0x0001; }
                if present { s |= 0x0008; }
                if present && self.cell.level() >= 0.999 { s |= 0x0200; }
                if present && self.cell.level() <= 0.0 { s |= 0x8000; }
                s
            }
            0x0c | 0x14 => (self.current_ma.round() as i16) as u16,
            0x10 => if present { rm as u16 } else { 0 },
            0x12 => fcc as u16,
            0x3c => u16::from_be_bytes([self.dm_byte(DM_DESIGN_CAPACITY), self.dm_byte(DM_DESIGN_CAPACITY + 1)]),
            0x16 => if self.current_ma < 0.0 { (rm / -self.current_ma * 60.0).min(65534.0) as u16 } else { 0xffff },
            0x18 => if self.current_ma > 0.0 { ((fcc - rm).max(0.0) / self.current_ma * 60.0).min(65534.0) as u16 } else { 0xffff },
            0x2a => 0,
            0x2c => if present { (self.cell.level() * 100.0).round() as u16 } else { 0 },
            0x2e => 100,
            0x30 => 4200,
            0x32 => self.charge_set_ma.round() as u16,
            0x3a => (self.security as u16) << 1 | 0x0020 | if self.cfg_update { 0x0400 } else { 0 },
            0x3e => self.mac_cmd,
            _ => 0,
        }
    }
    fn byte(&self, a: u8) -> u8 {
        match a {
            0x40..=0x5f => self.mac[(a - 0x40) as usize],
            0x60 => { let mut s = (self.mac_cmd as u8).wrapping_add((self.mac_cmd >> 8) as u8); for &b in &self.mac[..self.mac_len as usize] { s = s.wrapping_add(b); } !s }
            0x61 => self.mac_len + 4,
            _ => self.word(a & !1).to_le_bytes()[(a & 1) as usize],
        }
    }
    fn dm_byte(&self, a: u16) -> u8 { self.dm.get(&a).copied().unwrap_or(0) }
    /// 3Eh/3Fh hold a complete address: a data memory block is brought into the MAC buffer.
    fn mac_address(&mut self, a: u16) {
        self.mac_cmd = a;
        self.dm_sum = None;
        if a >= DM_START {
            let block: Vec<u8> = (0..32).map(|i| self.dm_byte(a.wrapping_add(i))).collect();
            self.reply(&block);
        }
    }
    /// MACDataLen after MACDataSum: store the block if its checksum holds.
    fn dm_commit(&mut self, len: u8) {
        let Some(sum) = self.dm_sum.take() else { return };
        let a = self.mac_cmd;
        if a < DM_START || !(4..=36).contains(&len) || self.security > 2 { return; }
        let data = self.mac[..(len - 4) as usize].to_vec();
        let total = data.iter().fold((a as u8).wrapping_add((a >> 8) as u8), |s, &b| s.wrapping_add(b));
        if sum != 0xff - total { return; }
        for (i, &b) in data.iter().enumerate() { self.dm.insert(a.wrapping_add(i as u16), b); }
    }
    fn reply(&mut self, data: &[u8]) { self.mac = [0; 32]; self.mac[..data.len()].copy_from_slice(data); self.mac_len = data.len() as u8; }
    fn subcommand(&mut self, c: u16) {
        self.mac_cmd = c;
        match c {
            0x0001 => self.reply(&[0x20, 0x02]),
            0x0002 => self.reply(&[0x02, 0x01, 0x00, 0x00]),
            0x0003 => self.reply(&[0xa0, 0x00]),
            0x0030 => { self.security = 3; self.reply(&[]); }
            0x0090 => { self.cfg_update = true; self.reply(&[]); }
            0x0091 | 0x0092 => { self.cfg_update = false; self.reply(&[]); }
            _ => self.reply(&[]),
        }
        // the security keys: two words in a row
        self.keys.push(c);
        if self.keys.len() >= 2 {
            let n = self.keys.len();
            let (a, b) = (self.keys[n - 2], self.keys[n - 1]);
            if a == b && a == 0xffff && self.security == 2 { self.security = 1; self.keys.clear(); }
            else if (a, b) == (0x0414, 0x3672) && self.security == 3 { self.security = 2; self.keys.clear(); }
        }
        if self.keys.len() > 4 { self.keys.remove(0); }
        self.control = 0xffa5;
    }
    fn commit_write(&mut self) {
        let written = std::mem::take(&mut self.written);
        let Some((&r, data)) = written.split_first() else { return };
        match (r, data.len()) {
            (0x00, 2) => self.subcommand(u16::from_le_bytes([data[0], data[1]])),
            (0x3e, 1) => self.mac_cmd = (self.mac_cmd & 0xff00) | data[0] as u16,
            (0x3f, 1) => self.mac_address((self.mac_cmd & 0x00ff) | (data[0] as u16) << 8),
            (0x3e, n) if n >= 2 => {
                self.mac_address(u16::from_le_bytes([data[0], data[1]]));
                for (i, &b) in data[2..].iter().take(32).enumerate() { self.mac[i] = b; }
            }
            (0x40..=0x5f, _) => for (i, &b) in data.iter().enumerate() { if let Some(m) = self.mac.get_mut((r - 0x40) as usize + i) { *m = b; } },
            (0x60, n) if n >= 1 => { self.dm_sum = Some(data[0]); if n >= 2 { self.dm_commit(data[1]); } }
            (0x61, 1..) => self.dm_commit(data[0]),
            _ => {}
        }
    }
}

impl I2cDevice for Bq27220 {
    fn start(&mut self, read: bool) -> bool {
        self.commit_write();
        self.written.clear();
        self.p.start(read);
        true
    }
    fn write(&mut self, b: u8) -> bool { self.p.write(b); self.written.push(b); true }
    fn read(&mut self) -> u8 { let v = self.byte(self.p.ptr); self.p.ptr = self.p.ptr.wrapping_add(1); v }
    fn stop(&mut self) { self.commit_write(); self.written.clear(); }
}

impl PowerChip for Bq27220 {
    fn powered(&self) -> bool { self.usb || self.cell.usable() }
    fn advance(&mut self, now: u64, load_ma: f64) {
        self.load_ma = load_ma;
        let hours = now.saturating_sub(self.now) as f64 / NS_PER_HOUR;
        self.now = now;
        let (c, d) = self.own_flows();
        self.cell.flow(c - d, hours);
        let cell = self.cell;
        self.follow(&cell, c, d);
    }
    fn key(&mut self, _down: bool) {}
    fn set_usb(&mut self, present: bool) { self.usb = present; }
    fn set_bus5v(&mut self, _present: bool) {}
    fn set_battery_present(&mut self, present: bool) { self.cell.present = present; }
    fn set_battery_level(&mut self, fraction: f64) { self.cell.set_level(fraction); let cell = self.cell; let (c, d) = self.own_flows(); self.follow(&cell, c, d); }
    fn set_temperature(&mut self, celsius: f64) { self.temperature = celsius; }
    fn status(&self) -> PowerStatus {
        let (c, d) = self.own_flows();
        PowerStatus { chip: "BQ27220", on: self.powered(), usb: self.usb, bus5v: false, boost: false, load_ma: self.load_ma, battery_present: self.cell.present,
                      level: self.cell.level(), battery_mv: self.battery_mv, charging: c > 0.0, charge_ma: c, discharge_ma: d }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rd(g: &mut Bq27220, r: u8, n: usize) -> Vec<u8> { g.start(false); g.write(r); g.start(true); let v = (0..n).map(|_| g.read()).collect(); g.stop(); v }
    fn wr(g: &mut Bq27220, r: u8, d: &[u8]) { g.start(false); g.write(r); for &b in d { g.write(b); } g.stop(); }
    fn w16(g: &mut Bq27220, r: u8) -> u16 { let b = rd(g, r, 2); u16::from_le_bytes([b[0], b[1]]) }

    #[test]
    fn esphome_setup_and_update() {
        let mut g = Bq27220::new(Cell::new(1500.0, 0.5));
        g.follow(&Cell::new(1500.0, 0.5), 0.0, 120.0);
        // setup(): DEVICE_NUMBER to 00h, 2 ms, MAC data at 40h
        wr(&mut g, 0x00, &[0x01, 0x00]);
        assert_eq!(w16(&mut g, 0x40), 0x0220);
        assert!((w16(&mut g, 0x08) as f64 - Cell::new(1500.0, 0.5).mv(0.0, 120.0, 4200.0)).abs() < 1.0, "voltage, mV");
        assert_eq!(w16(&mut g, 0x0c) as i16, -120, "current, signed mA");
        assert_eq!(w16(&mut g, 0x2c), 50, "state of charge");
        assert!((w16(&mut g, 0x06) as f32 * 0.1 - 273.15 - 25.0).abs() < 0.1);
        assert_eq!((w16(&mut g, 0x10), w16(&mut g, 0x12)), (750, 1500));
        assert_eq!(w16(&mut g, 0x16), 375, "750 mAh at 120 mA");
        assert_eq!(w16(&mut g, 0x2e), 100);
    }

    #[test]
    fn sensorlib_init_and_refresh() {
        let mut g = Bq27220::default();
        // sendSubCommand(DEVICE_NUMBER, wait): {00h, 01h, 00h}, poll 00h for FFA5h, MAC data
        wr(&mut g, 0x00, &[0x01, 0x00]);
        assert_eq!(w16(&mut g, 0x00), 0xffa5);
        assert_eq!(rd(&mut g, 0x40, 2), [0x20, 0x02]);
        wr(&mut g, 0x00, &[0x02, 0x00]);
        assert_eq!(rd(&mut g, 0x40, 4).len(), 4, "firmware version");
        // refresh(): 54 bytes from 02h, words little end first
        let b = rd(&mut g, 0x02, 54);
        let at = |a: usize| u16::from_le_bytes([b[a - 2], b[a - 1]]);
        assert_eq!(at(0x2c), 70);
        assert_eq!(at(0x0a) & 0x0008, 0x0008, "BATTPRES");
        // M5Unified: echo at 3Eh then the data
        wr(&mut g, 0x00, &[0x01, 0x00]);
        assert_eq!(rd(&mut g, 0x3e, 4), [0x01, 0x00, 0x20, 0x02]);
        assert_eq!((w16(&mut g, 0x3a) >> 1) & 3, 3, "sealed");
        // SensorLib unsealDevice: the default key, 0414h then 3672h; unsealFullAccess: FFFFh twice
        wr(&mut g, 0x00, &[0x14, 0x04]);
        wr(&mut g, 0x00, &[0x72, 0x36]);
        assert_eq!((w16(&mut g, 0x3a) >> 1) & 3, 2, "unsealed");
        wr(&mut g, 0x00, &[0xff, 0xff]);
        wr(&mut g, 0x00, &[0xff, 0xff]);
        assert_eq!((w16(&mut g, 0x3a) >> 1) & 3, 1, "full access");
    }

    /// Waveshare's 1.85B BSP: unseal, CFGUPDATE, the address and value in one write to 3Eh,
    /// sum and length to 60h, then the read-back of the address.
    #[test]
    fn data_memory_keeps_what_a_checked_block_write_stores() {
        let mut g = Bq27220::new(Cell::new(500.0, 0.8));
        wr(&mut g, 0x3e, &[0x9f, 0x92]);
        assert_eq!(rd(&mut g, 0x3e, 4), [0x9f, 0x92, 0x01, 0xf4], "design capacity, big-endian");
        wr(&mut g, 0x3e, &[0x6d, 0x92, 0x0e, 0x10]);
        wr(&mut g, 0x60, &[0xff - (0x6du8.wrapping_add(0x92).wrapping_add(0x0e).wrapping_add(0x10)), 6]);
        wr(&mut g, 0x3e, &[0x6d, 0x92]);
        assert_eq!(rd(&mut g, 0x40, 2), [0, 0], "sealed: not stored");
        wr(&mut g, 0x00, &[0x14, 0x04]);
        wr(&mut g, 0x00, &[0x72, 0x36]);
        wr(&mut g, 0x00, &[0x90, 0x00]);
        wr(&mut g, 0x3e, &[0x6d, 0x92, 0x0e, 0x10]);
        wr(&mut g, 0x60, &[0x00, 6]);
        wr(&mut g, 0x3e, &[0x6d, 0x92]);
        assert_eq!(rd(&mut g, 0x40, 2), [0, 0], "a wrong sum stores nothing");
        // SensorLib: a byte to 3Eh and to 3Fh, the data at 40h, then 60h and 61h
        wr(&mut g, 0x3e, &[0x9f]);
        wr(&mut g, 0x3f, &[0x92]);
        wr(&mut g, 0x40, &[0x03, 0xe8]);
        wr(&mut g, 0x60, &[0xff - (0x9fu8.wrapping_add(0x92).wrapping_add(0x03).wrapping_add(0xe8))]);
        wr(&mut g, 0x61, &[6]);
        assert_eq!(w16(&mut g, 0x3c), 1000, "DesignCapacity() follows data memory");
        wr(&mut g, 0x3e, &[0x6d, 0x92, 0x0e, 0x10]);
        wr(&mut g, 0x60, &[0xff - (0x6du8.wrapping_add(0x92).wrapping_add(0x0e).wrapping_add(0x10)), 6]);
        wr(&mut g, 0x3e, &[0x6d, 0x92]);
        assert_eq!(rd(&mut g, 0x40, 2), [0x0e, 0x10]);
    }

    #[test]
    fn its_own_cell_charges_from_usb() {
        let mut g = Bq27220::new(Cell::new(1000.0, 0.5));
        g.set_usb(true);
        g.advance(NS_PER_HOUR as u64 / 4, 100.0);
        assert!(w16(&mut g, 0x0c) as i16 > 0);
        assert_eq!(w16(&mut g, 0x0a) & 1, 0, "not DSG");
        assert_eq!(w16(&mut g, 0x16), 0xffff);
        assert!(w16(&mut g, 0x2c) > 50);
    }
}
