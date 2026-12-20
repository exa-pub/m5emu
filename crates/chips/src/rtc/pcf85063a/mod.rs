//! NXP PCF85063A real-time clock (I2C 0x51) and its smaller sibling PCF85063TP, from the Linux
//! driver and SensorLib (both pinned in the README):
//!
//! - Control_1 00h (EXT_TEST b7, STOP b5, 12_24 b1, CAP_SEL b0; writing 58h is the software
//!   reset), Control_2 01h (AIE b7, AF b6, MI b5, HMI b4, TF b3, COF 2:0), Offset 02h,
//!   RAM_byte 03h, BCD calendar 04h..0Ah with the oscillator-stop flag OS in bit 7 of the
//!   seconds ([rtc-pcf85063.c L38-L72]); in 12-hour mode bit 5 of the hours is PM
//!   ([ESPHome pcf85063.h L11-L17]).
//! - The A part only: second/minute/hour/day/weekday alarm 0Bh..0Fh (bit 7 AEN = 1 disables the
//!   field), timer value 10h and timer mode 11h (TCF 4:3 = 4096 / 64 / 1 / 1/60 Hz, TE b2,
//!   TIE b1, TI_TP b0) ([rtc-pcf85063.c L60-L73], [L259-L263]). The TP ends at 0Ah
//!   (`max_register` 0x0a against 0x11 in [rtc-pcf85063.c L735-L749]).
//! - AF and TF are cleared by writing 0 and kept by writing 1 ([rtc-pcf85063.c L316-L330]).
//! - SensorLib probes by setting and clearing bit 7 of the RAM byte ([SensorPCF85063.hpp L498-L543]).
//!
//! INT (open drain, active low) is asserted while AF with AIE, or TF with TIE, is set.
//!
//! Guesses, not read off a datasheet: the register pointer wraps from the last register to 00h;
//! the software reset puts the calendar at 2000-01-01 00:00:00 with OS set, the alarms
//! disabled and the timer mode at 18h; MI / HMI set TF each minute / half-minute and assert INT
//! on their own; the pulse mode TI_TP is modelled as the level mode; the offset register does
//! not change the rate.
//!
//! [rtc-pcf85063.c L38-L72]: https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/rtc/rtc-pcf85063.c#L38-L72
//! [rtc-pcf85063.c L60-L73]: https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/rtc/rtc-pcf85063.c#L60-L73
//! [L259-L263]: https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/rtc/rtc-pcf85063.c#L259-L263
//! [rtc-pcf85063.c L735-L749]: https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/rtc/rtc-pcf85063.c#L735-L749
//! [rtc-pcf85063.c L316-L330]: https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/rtc/rtc-pcf85063.c#L316-L330
//! [ESPHome pcf85063.h L11-L17]: https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/pcf85063/pcf85063.h#L11-L17
//! [SensorPCF85063.hpp L498-L543]: https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/time/pcf85063/SensorPCF85063.hpp#L498-L543
use super::{START_UNIX, Clock, Fields};
use crate::{bcd, unbcd, RegPtr};
use esp_periph::i2c::I2cDevice;

#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub enum Variant {
    /// alarm and countdown timer, registers 00h..11h
    Pcf85063a,
    /// calendar only, registers 00h..0Ah
    Pcf85063tp,
}

#[derive(emu_snap::Snap)]
pub struct Pcf85063a {
    pub variant: Variant,
    pub ctrl1: u8,
    pub ctrl2: u8,
    pub offset: u8,
    pub ram: u8,
    /// alarm second, minute, hour, day, weekday
    pub alarm: [u8; 5],
    pub timer_value: u8,
    pub timer_mode: u8,
    /// the oscillator-stop flag OS: set by a power loss, cleared by writing the seconds
    pub oscillator_stopped: bool,
    clock: Clock,
    p: RegPtr,
    timer_left: f64,
    second_seen: i64,
}

impl Default for Pcf85063a { fn default() -> Self { Self::new() } }

impl Pcf85063a {
    /// A PCF85063A that has been keeping the host's time (UTC).
    pub fn new() -> Self { Self::with_variant(Variant::Pcf85063a, START_UNIX) }
    pub fn at_unix(unix: i64) -> Self { Self::with_variant(Variant::Pcf85063a, unix) }
    pub fn with_variant(variant: Variant, unix: i64) -> Self {
        let clock = Clock::at_unix(unix);
        let second_seen = clock.seconds();
        Pcf85063a { variant, ctrl1: 0, ctrl2: 0, offset: 0, ram: 0, alarm: [0x80; 5], timer_value: 0, timer_mode: 0x18, oscillator_stopped: false,
                    clock, p: RegPtr::default(), timer_left: 0.0, second_seen }
    }
    fn last_reg(&self) -> u8 { if self.variant == Variant::Pcf85063a { 0x11 } else { 0x0a } }
    fn twelve_hour(&self) -> bool { self.ctrl1 & 0x02 != 0 }
    fn hour_reg(&self, h: i64) -> u8 {
        if !self.twelve_hour() { return bcd(h as u32); }
        let h12 = if h % 12 == 0 { 12 } else { h % 12 };
        bcd(h12 as u32) | if h >= 12 { 0x20 } else { 0 }
    }
    fn hour_from_reg(&self, v: u8) -> i64 {
        if !self.twelve_hour() { return unbcd(v & 0x3f) as i64; }
        (unbcd(v & 0x1f) as i64 % 12) + if v & 0x20 != 0 { 12 } else { 0 }
    }
    /// The INT pin (open drain, active low).
    pub fn int_low(&self) -> bool {
        let c = self.ctrl2;
        let timer_int = self.variant == Variant::Pcf85063a && self.timer_mode & 0x02 != 0;
        (c & 0x80 != 0 && c & 0x40 != 0) || (c & 0x08 != 0 && (timer_int || c & 0x30 != 0))
    }
    fn software_reset(&mut self) {
        let (variant, now) = (self.variant, self.clock.now());
        *self = Self::with_variant(variant, super::SECS_2000);
        self.clock.advance(now);
        self.clock.set_seconds(0);
        self.second_seen = 0;
        self.oscillator_stopped = true;
    }

    pub fn advance(&mut self, now: u64) {
        let dt = now.saturating_sub(self.clock.now()) as f64 / 1e9;
        self.clock.advance(now);
        if self.variant == Variant::Pcf85063a && self.timer_mode & 0x04 != 0 && self.timer_value != 0 && !self.clock.stopped() {
            let hz = [4096.0, 64.0, 1.0, 1.0 / 60.0][((self.timer_mode >> 3) & 3) as usize];
            self.timer_left -= dt * hz;
            if self.timer_left <= 0.0 {
                self.ctrl2 |= 0x08;
                self.timer_left += self.timer_value as f64;
                if self.timer_left <= 0.0 { self.timer_left = self.timer_value as f64; }
            }
        }
        // second-by-second events: minute / half-minute interrupts and the alarm
        let s = self.clock.seconds();
        if s != self.second_seen {
            let from = self.second_seen.max(s - 120);
            self.second_seen = s;
            for t in (from + 1)..=s {
                if (self.ctrl2 & 0x20 != 0 && t.rem_euclid(60) == 0) || (self.ctrl2 & 0x10 != 0 && t.rem_euclid(30) == 0) { self.ctrl2 |= 0x08; }
                let alarm_on = self.variant == Variant::Pcf85063a && self.alarm.iter().any(|a| a & 0x80 == 0);
                if alarm_on && self.alarm_matches(&self.clock.fields_at(t)) { self.ctrl2 |= 0x40; }
            }
        }
    }
    fn alarm_matches(&self, f: &Fields) -> bool {
        let a = self.alarm;
        (a[0] & 0x80 != 0 || unbcd(a[0] & 0x7f) as i64 == f.second)
            && (a[1] & 0x80 != 0 || unbcd(a[1] & 0x7f) as i64 == f.minute)
            && (a[2] & 0x80 != 0 || a[2] & 0x3f == self.hour_reg(f.hour) & 0x3f)
            && (a[3] & 0x80 != 0 || unbcd(a[3] & 0x3f) as i64 == f.day)
            && (a[4] & 0x80 != 0 || (a[4] & 7) as i64 == f.weekday)
    }

    fn reg(&self, r: u8) -> u8 {
        let f = self.clock.fields();
        match r {
            0x00 => self.ctrl1,
            0x01 => self.ctrl2,
            0x02 => self.offset,
            0x03 => self.ram,
            0x04 => bcd(f.second as u32) | if self.oscillator_stopped { 0x80 } else { 0 },
            0x05 => bcd(f.minute as u32),
            0x06 => self.hour_reg(f.hour),
            0x07 => bcd(f.day as u32),
            0x08 => f.weekday as u8,
            0x09 => bcd(f.month as u32),
            0x0a => bcd(f.year.rem_euclid(100) as u32),
            0x0b..=0x0f => self.alarm[(r - 0x0b) as usize],
            0x10 => if self.timer_mode & 0x04 != 0 { self.timer_left.ceil().clamp(0.0, 255.0) as u8 } else { self.timer_value },
            0x11 => self.timer_mode,
            _ => 0,
        }
    }
    fn set_reg(&mut self, r: u8, v: u8) {
        match r {
            0x00 => {
                if v == 0x58 { self.software_reset(); return; }
                self.clock.set_stopped(v & 0x20 != 0);
                self.ctrl1 = v & 0xa7;
            }
            0x01 => { let keep = self.ctrl2 & v & 0x48; self.ctrl2 = (v & 0xb7) | keep; }
            0x02 => self.offset = v,
            0x03 => self.ram = v,
            0x04..=0x0a => {
                let mut f: Fields = self.clock.fields();
                match r {
                    0x04 => { f.second = unbcd(v & 0x7f) as i64; self.oscillator_stopped = v & 0x80 != 0; }
                    0x05 => f.minute = unbcd(v & 0x7f) as i64,
                    0x06 => f.hour = self.hour_from_reg(v),
                    0x07 => f.day = unbcd(v & 0x3f) as i64,
                    0x08 => f.weekday = (v & 7) as i64,
                    0x09 => f.month = unbcd(v & 0x1f) as i64,
                    _ => f.year = 2000 + unbcd(v) as i64,
                }
                self.clock.set_fields(f);
                self.second_seen = self.clock.seconds();
            }
            0x0b..=0x0f => self.alarm[(r - 0x0b) as usize] = v,
            0x10 => { self.timer_value = v; self.timer_left = v as f64; }
            0x11 => { if v & 0x04 != 0 && self.timer_mode & 0x04 == 0 { self.timer_left = self.timer_value as f64; } self.timer_mode = v & 0x1f; }
            _ => {}
        }
    }
    fn step(&mut self) { self.p.ptr = if self.p.ptr >= self.last_reg() { 0 } else { self.p.ptr + 1 }; }
}

impl I2cDevice for Pcf85063a {
    fn start(&mut self, read: bool) -> bool { self.p.start(read); true }
    fn write(&mut self, b: u8) -> bool {
        match self.p.write(b) {
            None => { if self.p.ptr > self.last_reg() { self.p.ptr = 0; } }
            Some(r) => { self.set_reg(r, b); self.step(); }
        }
        true
    }
    fn read(&mut self) -> u8 { let v = self.reg(self.p.ptr); self.step(); v }
}

impl super::RealTimeClock for Pcf85063a {
    fn set_unix(&mut self, unix: i64) { self.clock.set_unix(unix); self.second_seen = self.clock.seconds(); self.oscillator_stopped = false; }
    fn unix(&self) -> i64 { self.clock.unix() }
    fn advance(&mut self, now: u64) { Pcf85063a::advance(self, now); }
    fn int_low(&self) -> bool { Pcf85063a::int_low(self) }
}

#[cfg(test)]
mod tests {
    use super::super::{days_from_civil, RealTimeClock, SECS_2000};
    use super::*;
    fn wr(c: &mut Pcf85063a, r: u8, data: &[u8]) { c.start(false); c.write(r); for &b in data { c.write(b); } c.stop(); }
    fn rd(c: &mut Pcf85063a, r: u8, n: usize) -> Vec<u8> { c.start(false); c.write(r); c.start(true); let v = (0..n).map(|_| c.read()).collect(); c.stop(); v }
    fn unix(y: i64, mo: i64, d: i64, h: i64, mi: i64, s: i64) -> i64 { SECS_2000 + (days_from_civil(y, mo, d) - days_from_civil(2000, 1, 1)) * 86_400 + h * 3600 + mi * 60 + s }

    #[test]
    fn sensorlib_probe_and_linux_set_and_read_time() {
        let mut c = Pcf85063a::at_unix(unix(2026, 12, 14, 9, 30, 0));
        // SensorPCF85063::initImpl: bit 7 of the RAM byte sets and clears, then 24-hour mode and start
        let ram = rd(&mut c, 0x03, 1)[0];
        wr(&mut c, 0x03, &[ram | 0x80]);
        assert_eq!(rd(&mut c, 0x03, 1)[0] & 0x80, 0x80);
        wr(&mut c, 0x03, &[ram & 0x7f]);
        assert_eq!(rd(&mut c, 0x03, 1)[0] & 0x80, 0);
        assert_eq!(rd(&mut c, 0x00, 1)[0] & 0x22, 0, "24-hour mode, running");
        // pcf85063_rtc_set_time: STOP, the calendar in one burst from 04h, release STOP
        wr(&mut c, 0x00, &[0x20]);
        wr(&mut c, 0x04, &[0x56, 0x34, 0x12, 0x29, 4, 0x02, 0x24]);      // 2024-02-29 12:34:56, Thursday
        c.advance(5_000_000_000);
        assert_eq!(rd(&mut c, 0x04, 1)[0], 0x56, "stopped");
        wr(&mut c, 0x00, &[0x00]);
        c.advance(9_000_000_000);
        // pcf85063_rtc_read_time / ESPHome: one read of 04h..0Ah, OS clear
        assert_eq!(rd(&mut c, 0x04, 7), [0x00, 0x35, 0x12, 0x29, 4, 0x02, 0x24]);
        assert_eq!(c.unix(), unix(2024, 2, 29, 12, 35, 0));
        // ESPHome reads 00h..0Ah in one go
        assert_eq!(rd(&mut c, 0x00, 11).len(), 11);
    }

    #[test]
    fn twelve_hour_mode_and_power_loss() {
        let mut c = Pcf85063a::at_unix(unix(2026, 1, 1, 15, 0, 0));
        wr(&mut c, 0x00, &[0x02]);
        assert_eq!(rd(&mut c, 0x06, 1)[0], 0x23, "3 PM: bit 5 and BCD 03");
        wr(&mut c, 0x06, &[0x12]);                                          // 12 AM
        assert_eq!(c.clock.fields().hour, 0);
        wr(&mut c, 0x00, &[0x58]);                                          // software reset
        assert_eq!(rd(&mut c, 0x04, 1)[0] & 0x80, 0x80, "OS until the seconds are written");
        wr(&mut c, 0x04, &[0x00]);
        assert_eq!(rd(&mut c, 0x04, 1)[0] & 0x80, 0);
    }

    #[test]
    fn alarm_and_timer_raise_int_and_flags_clear_by_writing_zero() {
        let mut c = Pcf85063a::at_unix(unix(2026, 1, 1, 10, 0, 0));
        // pcf85063_set_timer_1hz: TE off, value 1, clear TF keeping AF, TCF 1 Hz | TIE | TI_TP | TE
        wr(&mut c, 0x11, &[0x18]);
        wr(&mut c, 0x10, &[1]);
        wr(&mut c, 0x01, &[0x40]);
        wr(&mut c, 0x11, &[0x17]);
        c.advance(500_000_000);
        assert!(!c.int_low());
        c.advance(1_100_000_000);
        assert!(c.int_low(), "TF after one second");
        // the irq handler writes TF 0, AF 1
        wr(&mut c, 0x01, &[0x40]);
        assert!(!c.int_low());
        wr(&mut c, 0x11, &[0x18]);
        // pcf85063_rtc_set_alarm: 10:00:30 on day 1, weekday not matched, then AIE
        wr(&mut c, 0x0b, &[0x30, 0x00, 0x10, 0x01, 0x80]);
        wr(&mut c, 0x01, &[0x80 | 0x40 | 0x08]);
        c.advance(29_000_000_000);
        assert!(!c.int_low());
        c.advance(31_000_000_000);
        assert!(c.int_low());
        assert_eq!(rd(&mut c, 0x01, 1)[0] & 0x40, 0x40);
        wr(&mut c, 0x01, &[0x80 | 0x08]);
        assert!(!c.int_low(), "AF cleared");
    }

    #[test]
    fn the_tp_has_no_alarm_registers() {
        let mut c = Pcf85063a::with_variant(Variant::Pcf85063tp, unix(2026, 1, 1, 0, 0, 0));
        let all = rd(&mut c, 0x0a, 2);
        assert_eq!(all[1], 0x00, "the pointer wrapped from 0Ah to Control_1");
    }
}
