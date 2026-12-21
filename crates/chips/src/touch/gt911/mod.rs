//! Goodix GT9xx/GT1x capacitive touch controllers: the GT911 and, as a `Variant`, the GT1151.
//! I2C 0x5D or 0x14, 16-bit big-endian register addresses.
//!
//! From the reference drivers (pinned in the README):
//! - the address is latched from INT when reset ends: INT high gives 0x14, low 0x5D (esp-bsp
//!   `esp_lcd_touch_gt911.c` L121-L143, SensorLib `TouchDrvGT911.cpp` L341-L370); the board
//!   tells the chip the level it drives through `TouchPanel::int_driven`, and `Gt911At` puts
//!   the chip on the bus at both addresses, answering only the one it latched;
//! - product ID at 0x8140 ("911", or "1151" followed by patch, mask and sensor IDs for the
//!   GT1151, esp-bsp `esp_lcd_touch_gt1151.c` L243-L265), firmware version 0x8144, resolution
//!   0x8146/0x8148, vendor ID 0x814A (SensorLib `TouchDrvGT911.hpp` L360-L366);
//! - the configuration: 186 bytes from 0x8047 with an 8-bit two's-complement checksum and the
//!   "config fresh" byte last (GT911), 240 bytes from 0x8050 with a 16-bit big-endian checksum
//!   (GT1x); X/Y output maximum at offset 1/3, touch number at 5, the INT trigger in bits 1:0 of
//!   offset 6 (0 rising, 1 falling, 2 low level, 3 high level) (linux `goodix.c` L554-L626,
//!   L1059-L1064, SensorLib `setInterruptMode` L117-L146, `reloadConfig` L267-L285);
//! - command register 0x8040, 0x05 turns the screen off (linux `goodix.h` L30-L31);
//! - the report at 0x814E: bit 7 buffer ready, bit 4 have key, bits 3:0 the number of points;
//!   8-byte points from 0x814F (track ID, X, Y and size little-endian); the host writes 0 to
//!   0x814E when it has read the report (esp-bsp `esp_lcd_touch_gt911.c` L233-L300). SensorLib
//!   clears before reading the points, so clearing leaves the points readable. The GT1151 ends
//!   the report with two bytes that make the sum of status, points and footer zero (esp-bsp
//!   `esp_lcd_touch_gt1151.c` L124-L144).
//!
//! - touch keys: a report with bit 4 of 0x814E set carries no points, and the host reads the
//!   keys' values from 0x8093 on (esp-bsp `esp_lcd_touch_gt911.c` L24, L239-L258).
//!
//! Guesses (listed in the README): a key's value reads 1 while it is held and the key report
//! shows the values in place of the configuration bytes there; the default configuration (version 0x41, five points,
//! falling-edge INT, refresh 10 ms), the firmware and vendor IDs, a new report only after the
//! host cleared the last one, an INT pulse of 1 ms per report in the edge modes, INT held while
//! a report waits in the level modes, the address 0x5D when INT is not driven at reset, the
//! GT1151 footer (0 then the checksum), and the screen-off command silencing reports (no I2C
//! change) until reset. Coordinates are scaled from the panel to the configured output
//! maximum; the X2Y/mirroring bits of the configuration are not modelled.
use super::{Fingers, Irq, Reg16};
use esp_periph::i2c::I2cDevice;
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub enum Variant { Gt911, Gt1151 }

pub const ADDRESS: u8 = 0x5d;
pub const ADDRESS_BACKUP: u8 = 0x14;
const BASE: u16 = 0x8000;
const STATUS: u16 = 0x814e;
const COMMAND: u16 = 0x8040;
/// where esp-bsp reads the touch keys' values after a report with "have key" (esp_lcd_touch_gt911.c L24, L239-L258)
const KEY_VALUES: u16 = 0x8093;
const MAX_POINTS: usize = 10;
const PULSE_NS: u64 = 1_000_000;

impl Variant {
    fn config(self) -> (u16, usize) { match self { Variant::Gt911 => (0x8047, 186), Variant::Gt1151 => (0x8050, 240) } }
    /// The points the report has room for (esp-bsp: 5 for the GT911, 10 for the GT1151).
    fn max_points(self) -> usize { match self { Variant::Gt911 => 5, Variant::Gt1151 => 10 } }
}

#[derive(emu_snap::Snap)]
pub struct Gt911 {
    pub variant: Variant,
    /// 0x8000..0x8200
    mem: Vec<u8>,
    p: Reg16,
    fingers: Fingers<MAX_POINTS>,
    /// the panel the host's coordinates are in
    pub width: u16,
    pub height: u16,
    /// the output resolution of the module's factory configuration (the panel's unless a board
    /// says otherwise: `with_factory_output`)
    factory_out: (u16, u16),
    /// the address latched at the end of the last reset
    pub addr: u8,
    int_strap: Option<bool>,
    irq: Irq,
    next_scan: u64,
    /// a change the next report has to show
    pending: bool,
    pub in_reset: bool,
    pub screen_off: bool,
    /// the touch keys held (bit n = key n) and whether a change waits for a report
    keys: u8,
    key_pending: bool,
}

impl Gt911 {
    /// A chip on a panel of `width` × `height`, which its configuration reports as its
    /// resolution.
    pub fn new(variant: Variant, width: u16, height: u16) -> Self {
        let mut g = Gt911 { variant, mem: vec![0; 0x200], p: Reg16::default(), fingers: Fingers::default(), width, height, factory_out: (width, height), addr: ADDRESS,
                            int_strap: None, irq: Irq::default(), next_scan: 0, pending: false, in_reset: false, screen_off: false, keys: 0, key_pending: false };
        g.load_defaults();
        g
    }
    /// The module's configuration as it leaves its maker reports points in `width` × `height`
    /// (configuration 0x8048..0x804B and 0x8146..0x8149), whatever the panel's size: the points
    /// are scaled to it.
    pub fn with_factory_output(mut self, width: u16, height: u16) -> Self { self.factory_out = (width, height); self.load_defaults(); self }
    fn m(&mut self, r: u16) -> &mut u8 { &mut self.mem[(r - BASE) as usize & 0x1ff] }
    fn get(&self, r: u16) -> u8 {
        // a key report: the key values where esp-bsp reads them (guess, see `key`)
        if (KEY_VALUES..KEY_VALUES + 4).contains(&r) && self.key_report() { return (self.keys >> (r - KEY_VALUES) & 1) * 0x01; }
        if (BASE..BASE + 0x200).contains(&r) { self.mem[(r - BASE) as usize] } else { 0 }
    }
    fn key_report(&self) -> bool { self.mem[(STATUS - BASE) as usize] & 0x90 == 0x90 }
    fn load_defaults(&mut self) {
        let now = self.irq.now;
        self.mem = vec![0; 0x200];
        let (cfg, _) = self.variant.config();
        let (w, h) = self.factory_out;
        *self.m(cfg) = 0x41;                              // config version (guess)
        *self.m(cfg + 1) = w as u8; *self.m(cfg + 2) = (w >> 8) as u8;
        *self.m(cfg + 3) = h as u8; *self.m(cfg + 4) = (h >> 8) as u8;
        *self.m(cfg + 5) = self.variant.max_points() as u8;
        *self.m(cfg + 6) = 0x01;                          // falling edge (guess)
        if self.variant == Variant::Gt911 { *self.m(0x8056) = 0x05; } // refresh 5 + 5 ms (guess)
        self.seal_config();
        let id: &[u8] = match self.variant { Variant::Gt911 => b"911\0", Variant::Gt1151 => b"1151" };
        for (i, &b) in id.iter().enumerate() { *self.m(0x8140 + i as u16) = b; }
        match self.variant {
            Variant::Gt911 => {
                *self.m(0x8144) = 0x60; *self.m(0x8145) = 0x10;   // firmware 0x1060 (guess)
                *self.m(0x8146) = w as u8; *self.m(0x8147) = (w >> 8) as u8;
                *self.m(0x8148) = h as u8; *self.m(0x8149) = (h >> 8) as u8;
            }
            // patch ID 01 00 00, mask ID 0x5351 "SQ", sensor ID 0 (guesses)
            Variant::Gt1151 => for (i, &b) in [0x01u8, 0x00, 0x00, 0x53, 0x51, 0x00, 0x00].iter().enumerate() { *self.m(0x8144 + i as u16) = b; },
        }
        self.fingers.clear();
        self.irq = Irq { now, ..Irq::default() };
        self.pending = false;
        self.screen_off = false;
        self.keys = 0;
        self.key_pending = false;
    }
    /// Write the checksum over the configuration, as a host does before setting "fresh".
    fn checksum(&self) -> (usize, u16) {
        let (cfg, len) = self.variant.config();
        let c: Vec<u8> = (0..len as u16).map(|i| self.get(cfg + i)).collect();
        match self.variant {
            Variant::Gt911 => (len - 2, c[..len - 2].iter().fold(0u8, |a, &b| a.wrapping_add(b)).wrapping_neg() as u16),
            Variant::Gt1151 => (len - 3, (0..len - 3).step_by(2).fold(0u16, |a, i| a.wrapping_add(u16::from_be_bytes([c[i], c[i + 1]]))).wrapping_neg()),
        }
    }
    fn seal_config(&mut self) {
        let (cfg, _) = self.variant.config();
        let (at, sum) = self.checksum();
        let at = cfg + at as u16;
        match self.variant {
            Variant::Gt911 => { *self.m(at) = sum as u8; *self.m(at + 1) = 0; }
            Variant::Gt1151 => {
                // linux's 16-bit sum runs over words up to the one that holds the checksum's high
                // byte (goodix.c L590-L600 with an odd raw length): find the self-consistent value
                for h in 0..=255u8 {
                    *self.m(at) = h;
                    let (_, s) = self.checksum();
                    if (s >> 8) as u8 == h { *self.m(at + 1) = s as u8; break; }
                }
                *self.m(at + 2) = 0;
            }
        }
    }
    fn config_valid(&self) -> bool {
        let (cfg, _) = self.variant.config();
        let (at, sum) = self.checksum();
        let at = cfg + at as u16;
        match self.variant { Variant::Gt911 => self.get(at) as u16 == sum, Variant::Gt1151 => u16::from_be_bytes([self.get(at), self.get(at + 1)]) == sum }
    }
    fn cfg(&self, off: u16) -> u8 { self.get(self.variant.config().0 + off) }
    fn out_max(&self) -> (u16, u16) { (u16::from_le_bytes([self.cfg(1), self.cfg(2)]), u16::from_le_bytes([self.cfg(3), self.cfg(4)])) }
    fn trigger(&self) -> u8 { self.cfg(6) & 3 }
    fn period(&self) -> u64 { match self.variant { Variant::Gt911 => (5 + (self.get(0x8056) & 0x0f) as u64) * 1_000_000, Variant::Gt1151 => 10_000_000 } }
    fn ready(&self) -> bool { self.get(STATUS) & 0x80 != 0 }

    /// Put the current fingers into the report, if the host has collected the last one.
    fn report(&mut self) {
        if self.ready() || self.screen_off || self.in_reset { return; }
        let (mx, my) = self.out_max();
        let scale = |v: u16, panel: u16, max: u16| if max == 0 || panel <= 1 { v } else { (v as u32 * (max as u32 - 1) / (panel as u32 - 1)) as u16 };
        let limit = (self.cfg(5) & 0x0f).clamp(1, self.variant.max_points() as u8) as usize;
        if self.key_pending {
            // a report of the keys alone: status bit 4 "have key", no points
            self.key_pending = false;
            *self.m(STATUS) = 0x90;
            if self.trigger() < 2 { self.irq.pulse(PULSE_NS); }
            return;
        }
        let pts: Vec<(usize, u16, u16)> = self.fingers.down().take(limit).map(|(i, f)| (i, scale(f.x, self.width, mx), scale(f.y, self.height, my))).collect();
        for (k, &(id, x, y)) in pts.iter().enumerate() {
            let a = 0x814f + 8 * k as u16;
            for (j, b) in [id as u8, x as u8, (x >> 8) as u8, y as u8, (y >> 8) as u8, 0x20, 0x00, 0x00].into_iter().enumerate() { *self.m(a + j as u16) = b; }
        }
        let status = 0x80 | pts.len() as u8;
        *self.m(STATUS) = status;
        let end = 0x814f + 8 * pts.len() as u16;
        *self.m(end) = 0;
        if self.variant == Variant::Gt1151 {
            let sum = (STATUS..end + 1).fold(0u8, |a, r| a.wrapping_add(self.get(r)));
            *self.m(end + 1) = sum.wrapping_neg();
        }
        self.pending = false;
        if self.trigger() < 2 { self.irq.pulse(PULSE_NS); }
    }

    pub fn touch(&mut self, id: usize, x: u16, y: u16, down: bool) {
        if self.in_reset { return; }
        if self.fingers.set(id, x.min(self.width.saturating_sub(1)), y.min(self.height.saturating_sub(1)), down) && self.fingers.changed {
            self.fingers.changed = false;
            self.pending = true;
            self.report();
        }
    }
    /// Touch key `n` (0..3) of the panel pressed or released: the next report says "have key".
    pub fn key(&mut self, n: usize, down: bool) {
        if self.in_reset || n > 3 { return; }
        let keys = if down { self.keys | 1 << n } else { self.keys & !(1 << n) };
        if keys != self.keys { self.keys = keys; self.key_pending = true; self.report(); }
    }
    pub fn set_reset(&mut self, asserted: bool) {
        if self.in_reset && !asserted {
            self.load_defaults();
            // the address strap: INT high at the end of reset selects 0x14 (guess: undriven keeps 0x5D)
            self.addr = if self.int_strap == Some(true) { ADDRESS_BACKUP } else { ADDRESS };
        }
        self.in_reset = asserted;
    }
    pub fn int_driven(&mut self, level: Option<bool>) { self.int_strap = level; }
    /// The INT line: per the configured trigger, a pulse per report or a level while one waits.
    pub fn int_low(&self) -> bool {
        if self.in_reset { return false; }
        match self.trigger() {
            0 => !self.irq.low(),        // rising edge: idles low, pulses high
            1 => self.irq.low(),
            2 => self.ready(),
            _ => !self.ready(),
        }
    }
    pub fn advance(&mut self, now: u64) {
        self.irq.now = now;
        if now >= self.next_scan {
            self.next_scan = now + self.period();
            // "When touched, GT911 sends a pulse via INT pin in every scanning cycle to notify the
            // host to read coordinates" (datasheet §8.2): also while a report waits to be collected
            if self.fingers.any() && self.ready() && !self.screen_off && !self.in_reset && self.trigger() < 2 { self.irq.pulse(PULSE_NS); }
            else if self.fingers.any() || self.pending || self.key_pending { self.report(); }
        }
    }

    fn written(&mut self, r: u16, b: u8) {
        if !(BASE..BASE + 0x200).contains(&r) { return; }
        let (cfg, len) = self.variant.config();
        let fresh = cfg + len as u16 - 1;
        match r {
            0x8140..=0x814d => {}                             // identity: read-only
            STATUS => { *self.m(STATUS) = b; if b & 0x80 == 0 && self.pending { self.report(); } }
            COMMAND => { *self.m(r) = b; if b == 0x05 { self.screen_off = true; } }
            _ if r == fresh => {
                // "config fresh": a configuration with a good checksum takes effect
                if b == 1 && self.config_valid() { *self.m(r) = 0; } else { *self.m(r) = b; }
            }
            _ => *self.m(r) = b,
        }
    }
}

impl I2cDevice for Gt911 {
    fn start(&mut self, read: bool) -> bool { self.p.start(read); !self.in_reset }
    fn write(&mut self, b: u8) -> bool { if let Some(r) = self.p.write(b) { self.written(r, b); } true }
    fn read(&mut self) -> u8 { let r = self.p.next(); self.get(r) }
}

impl crate::TouchPanel for Gt911 {
    fn touch(&mut self, id: usize, x: u16, y: u16, down: bool) { Gt911::touch(self, id, x, y, down); }
    fn int_low(&self) -> bool { Gt911::int_low(self) }
    fn set_reset(&mut self, asserted: bool) { Gt911::set_reset(self, asserted); }
    fn touches(&self) -> Vec<(usize, u16, u16)> { self.fingers.touches() }
    fn advance(&mut self, now_ns: u64) { Gt911::advance(self, now_ns); }
    fn int_driven(&mut self, level: Option<bool>) { Gt911::int_driven(self, level); }
    fn key(&mut self, n: usize, down: bool) -> bool { Gt911::key(self, n, down); n < 4 }
}

/// The chip as it sits on the bus at one of its two addresses: it acknowledges only the
/// address it latched at reset. A board puts one of these at 0x5D and one at 0x14.
#[derive(emu_snap::Snap)]
pub struct Gt911At { pub chip: Arc<Mutex<Gt911>>, pub addr: u8 }
impl Gt911At {
    pub fn new(chip: &Arc<Mutex<Gt911>>, addr: u8) -> Self { Gt911At { chip: chip.clone(), addr } }
}
impl I2cDevice for Gt911At {
    fn start(&mut self, read: bool) -> bool {
        let mut c = self.chip.lock().unwrap();
        c.addr == self.addr && c.start(read)
    }
    fn write(&mut self, b: u8) -> bool { self.chip.lock().unwrap().write(b) }
    fn read(&mut self) -> u8 { self.chip.lock().unwrap().read() }
    fn stop(&mut self) { self.chip.lock().unwrap().stop() }
}

#[cfg(test)]
mod tests {
    /// The datasheet's §8.2; found with LovyanGFX's driver, which looks at INT before it reads.
    #[test]
    fn a_report_nobody_collects_keeps_pulsing_while_touched() {
        let mut t = super::Gt911::new(super::Variant::Gt911, 480, 800);
        t.touch(0, 10, 20, true);
        let mut pulses = 0;
        let mut low = t.int_low();
        for us in 0..100_000u64 { t.advance(us * 1000); if t.int_low() && !low { pulses += 1; } low = t.int_low(); }
        assert!((8..=10).contains(&pulses), "{pulses} in 100 ms at 10 ms a scan");
    }
    use super::*;
    use crate::touch::test_bus::{read, write};
    const MS: u64 = 1_000_000;
    fn rd(g: &mut impl I2cDevice, r: u16, n: usize) -> Vec<u8> { read(g, &r.to_be_bytes(), n).unwrap() }
    fn wr(g: &mut impl I2cDevice, r: u16, v: &[u8]) { let mut b = r.to_be_bytes().to_vec(); b.extend_from_slice(v); assert!(write(g, &b)); }

    #[test]
    fn esp_bsp_address_selection_and_read() {
        // esp_lcd_touch_gt911.c L121-L143: reset low, INT low, INT = 1 for 0x14, reset high
        let chip = Arc::new(Mutex::new(Gt911::new(Variant::Gt911, 800, 480)));
        let (mut at5d, mut at14) = (Gt911At::new(&chip, 0x5d), Gt911At::new(&chip, 0x14));
        {
            let mut c = chip.lock().unwrap();
            c.int_driven(Some(false)); c.set_reset(true);
            c.int_driven(Some(true)); c.set_reset(false);
        }
        assert!(read(&mut at5d, &[0x81, 0x40], 1).is_none(), "0x5D is not ours after INT high");
        // touch_gt911_read_cfg L415-L429: product ID, 3 bytes, and the config version
        assert_eq!(rd(&mut at14, 0x8140, 3), b"911");
        assert_eq!(rd(&mut at14, 0x8047, 1), [0x41]);
        // read_data L233-L300
        assert_eq!(rd(&mut at14, STATUS, 1)[0] & 0x80, 0, "nothing yet");
        chip.lock().unwrap().touch(0, 400, 240, true);
        chip.lock().unwrap().touch(1, 10, 470, true);
        assert_eq!(rd(&mut at14, STATUS, 1)[0], 0x81, "the first report waits until it is collected");
        wr(&mut at14, STATUS, &[0]);
        let s = rd(&mut at14, STATUS, 1)[0];
        assert_eq!(s & 0x8f, 0x82, "ready, two points");
        let p = rd(&mut at14, STATUS + 1, 16);
        wr(&mut at14, STATUS, &[0]);
        assert_eq!((p[0], u16::from_le_bytes([p[1], p[2]]), u16::from_le_bytes([p[3], p[4]])), (0, 400, 240));
        assert_eq!((p[8], u16::from_le_bytes([p[9], p[10]]), u16::from_le_bytes([p[11], p[12]])), (1, 10, 470));
        // the other reset level gives the other address
        { let mut c = chip.lock().unwrap(); c.int_driven(Some(false)); c.set_reset(true); c.set_reset(false); }
        assert!(read(&mut at14, &[0x81, 0x40], 1).is_none());
        assert_eq!(rd(&mut at5d, 0x8140, 3), b"911");
    }

    /// esp-bsp read_data L239-L258: a report with "have key", the keys from 0x8093, then clear.
    #[test]
    fn esp_bsp_touch_keys() {
        let mut g = Gt911::new(Variant::Gt911, 320, 240);
        let cfg = rd(&mut g, KEY_VALUES, 4);
        g.key(0, true);
        assert_eq!(rd(&mut g, STATUS, 1), [0x90]);
        assert_eq!(rd(&mut g, KEY_VALUES, 4), [1, 0, 0, 0]);
        wr(&mut g, STATUS, &[0]);
        assert_eq!(rd(&mut g, KEY_VALUES, 4), cfg, "the configuration shows again");
        g.key(0, false);
        assert_eq!(rd(&mut g, STATUS, 1), [0x90]);
        assert_eq!(rd(&mut g, KEY_VALUES, 4), [0, 0, 0, 0], "released");
        wr(&mut g, STATUS, &[0]);
    }

    #[test]
    fn a_factory_configuration_of_another_size_scales_the_points() {
        // a 1024 x 600 glass whose module is configured for 800 x 480
        let mut g = Gt911::new(Variant::Gt911, 1024, 600).with_factory_output(800, 480);
        let r = rd(&mut g, 0x8048, 4);
        assert_eq!((u16::from_le_bytes([r[0], r[1]]), u16::from_le_bytes([r[2], r[3]])), (800, 480));
        g.advance(0);
        g.touch(0, 1023, 300, true);
        let p = rd(&mut g, 0x814f, 8);
        assert_eq!((u16::from_le_bytes([p[1], p[2]]), u16::from_le_bytes([p[3], p[4]])), (799, 239));
    }

    #[test]
    fn sensorlib_init_and_clear_before_points() {
        // TouchDrvGT911.cpp initImpl L393-L420: product ID as a number, resolution, touch number,
        // trigger mode; getTouchPoints L74-L103 reads the status, clears, then reads the points
        let mut g = Gt911::new(Variant::Gt911, 320, 480);
        g.set_reset(true); g.set_reset(false);
        let id: String = rd(&mut g, 0x8140, 4).iter().take_while(|&&b| b != 0).map(|&b| b as char).collect();
        assert_eq!(id.parse::<u32>().unwrap(), 911);
        let r = rd(&mut g, 0x8146, 4);
        assert_eq!((u16::from_le_bytes([r[0], r[1]]), u16::from_le_bytes([r[2], r[3]])), (320, 480));
        assert_eq!(rd(&mut g, 0x804c, 1)[0] & 0x0f, 5);
        assert_eq!(rd(&mut g, 0x804d, 1)[0] & 3, 1, "falling edge");
        g.advance(0);
        g.touch(0, 100, 200, true);
        assert!(g.int_low(), "a report pulses INT");
        let n = rd(&mut g, STATUS, 1)[0];
        wr(&mut g, STATUS, &[0]);
        assert_eq!(n & 0x0f, 1);
        let p = rd(&mut g, 0x814f, 8);
        assert_eq!((u16::from_le_bytes([p[1], p[2]]), u16::from_le_bytes([p[3], p[4]])), (100, 200), "points survive the clear");
        g.advance(2 * MS);
        assert!(!g.int_low());
        g.advance(11 * MS);
        assert_eq!(rd(&mut g, STATUS, 1)[0], 0x81, "a held finger is reported every scan");
        assert!(g.int_low());
        wr(&mut g, STATUS, &[0]);
        g.touch(0, 0, 0, false);
        assert_eq!(rd(&mut g, STATUS, 1)[0], 0x80, "the lift is a report with no points");
    }

    #[test]
    fn config_reload_changes_trigger_and_resolution() {
        // SensorLib setInterruptMode + reloadConfig L117-L146, L267-L285: write 0x804D, read the
        // 184 bytes, write the checksum to 0x80FF and 1 to 0x8100
        let mut g = Gt911::new(Variant::Gt911, 480, 272);
        wr(&mut g, 0x804d, &[0x02]);                     // low level
        wr(&mut g, 0x8048, &[0xe0, 0x01, 0x10, 0x01]);   // 480 x 272 stays, rewritten
        let cfg = rd(&mut g, 0x8047, 184);
        let sum = cfg.iter().fold(0u8, |a, &b| a.wrapping_add(b));
        wr(&mut g, 0x80ff, &[(!sum).wrapping_add(1)]);
        wr(&mut g, 0x8100, &[0x01]);
        assert_eq!(rd(&mut g, 0x8100, 1), [0], "taken");
        g.touch(0, 5, 5, true);
        assert!(g.int_low());
        wr(&mut g, STATUS, &[0]);
        assert!(!g.int_low(), "low level lasts until the clear");
        // linux goodix_check_cfg_8: a wrong checksum is not taken
        wr(&mut g, 0x80ff, &[0x00]); wr(&mut g, 0x8100, &[0x01]);
        assert_eq!(rd(&mut g, 0x8100, 1), [1]);
    }

    #[test]
    fn gt1151_product_id_and_checksummed_report() {
        // esp_lcd_touch_gt1151.c read_product_id L243-L265: 11 bytes, non-zero sum, alphanumeric,
        // sensor ID not 0xFF; read_data L124-L144: count, then 1 + 8n + 2 bytes summing to zero
        let mut g = Gt911::new(Variant::Gt1151, 1024, 600);
        let id = rd(&mut g, 0x8140, 11);
        assert_ne!(id.iter().fold(0u8, |a, &b| a.wrapping_add(b)), 0);
        assert!(id[..3].iter().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit()) && id[10] != 0xff);
        assert_eq!(&id[..4], b"1151");
        g.touch(3, 1000, 590, true);
        let n = (rd(&mut g, STATUS, 1)[0] & 0x0f) as usize;
        assert_eq!(n, 1);
        let buf = rd(&mut g, STATUS, 1 + 8 * n + 2);
        wr(&mut g, STATUS, &[0]);
        assert_eq!(buf.iter().fold(0u8, |a, &b| a.wrapping_add(b)), 0);
        assert_eq!((buf[1] & 0x0f, u16::from_le_bytes([buf[2], buf[3]]), u16::from_le_bytes([buf[4], buf[5]])), (3, 1000, 590));
        // linux goodix_check_cfg_16 over the 240-byte block at 0x8050
        let cfg = rd(&mut g, 0x8050, 240);
        let s = (0..237).step_by(2).fold(0u16, |a, i| a.wrapping_add(u16::from_be_bytes([cfg[i], cfg[i + 1]])));
        assert_eq!(s.wrapping_neg(), u16::from_be_bytes([cfg[237], cfg[238]]));
    }
}
