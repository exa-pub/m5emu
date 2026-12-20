//! Epson RX8130CE real-time clock with backup switch (I2C 0x32), from the Linux driver,
//! ESPHome and M5Unified (pinned in the README):
//!
//! - BCD calendar 10h..16h; the weekday 13h is one bit per day, not BCD
//!   ([rtc-ds1307.c L311-L314]); alarm minute 17h, hour 18h, week-or-day 19h (bit 7 = AE,
//!   1 disables the field; WADA, bit 3 of the extension register, selects day of month)
//!   ([rtc-ds1307.c L117-L129], [RX8130_Class.inl L248-L318]).
//! - Countdown timer 1Ah/1Bh (16 bits, little end first), extension 1Ch (TSEL 2:0 = 4096 / 64 /
//!   1 / 1/60 / 1/3600 Hz, WADA b3, TE b4), flags 1Dh (VLF b1, AF b3, TF b4; written 0 clears,
//!   1 keeps), control 0 1Eh (STOP b6, TIE b4, AIE b3), control 1 1Fh (CHGEN b5, INIEN b4)
//!   ([RX8130_Class.inl L10-L56], [L143-L246], [ESPHome rx8130.cpp L8-L24]).
//! - User RAM 20h..23h ([rtc-ds1307.c L1036-L1046]), digital offset 30h.
//! - VLF says the supply fell so low that the time may be wrong; it stays set until written
//!   0 ([rtc-ds1307.c L216-L227], [L420-L426]).
//!
//! /IRQ (open drain, active low) is asserted while AF with AIE, or TF with TIE, is set.
//!
//! Guesses: the update interrupt (UF, UIE) is not modelled; the alarm is checked once a
//! minute, at the minute's start; registers other than the ones above are plain memory; the
//! timer reloads from 1Ah/1Bh after reaching zero.
//!
//! [rtc-ds1307.c L311-L314]: https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/rtc/rtc-ds1307.c#L311-L314
//! [rtc-ds1307.c L117-L129]: https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/rtc/rtc-ds1307.c#L117-L129
//! [rtc-ds1307.c L1036-L1046]: https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/rtc/rtc-ds1307.c#L1036-L1046
//! [rtc-ds1307.c L216-L227]: https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/rtc/rtc-ds1307.c#L216-L227
//! [L420-L426]: https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/rtc/rtc-ds1307.c#L420-L426
//! [RX8130_Class.inl L10-L56]: https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/rtc/RX8130_Class.inl#L10-L56
//! [L143-L246]: https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/rtc/RX8130_Class.inl#L143-L246
//! [RX8130_Class.inl L248-L318]: https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/rtc/RX8130_Class.inl#L248-L318
//! [ESPHome rx8130.cpp L8-L24]: https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/rx8130/rx8130.cpp#L8-L24
use super::{START_UNIX, Clock};
use crate::{bcd, unbcd, RegPtr};
use esp_periph::i2c::I2cDevice;

#[derive(emu_snap::Snap)]
pub struct Rx8130ce {
    /// registers that are plain memory (alarm, timer reload, extension, controls, RAM, offset)
    pub regs: [u8; 64],
    /// voltage-loss flag VLF
    pub voltage_lost: bool,
    clock: Clock,
    p: RegPtr,
    timer_left: f64,
    minute_seen: i64,
}

impl Default for Rx8130ce { fn default() -> Self { Self::new() } }

const FLAG: usize = 0x1d;

impl Rx8130ce {
    /// A clock that has been keeping the host's time (UTC) on its backup supply.
    pub fn new() -> Self { Self::at_unix(START_UNIX) }
    pub fn at_unix(unix: i64) -> Self {
        let mut regs = [0u8; 64];
        regs[0x17] = 0x80; regs[0x18] = 0x80; regs[0x19] = 0x80;
        let clock = Clock::at_unix(unix);
        let minute_seen = clock.seconds().div_euclid(60);
        Rx8130ce { regs, voltage_lost: false, clock, p: RegPtr::default(), timer_left: 0.0, minute_seen }
    }
    fn timer_reload(&self) -> u16 { u16::from_le_bytes([self.regs[0x1a], self.regs[0x1b]]) }
    /// The /IRQ pin (open drain, active low).
    pub fn int_low(&self) -> bool {
        let (f, c) = (self.regs[FLAG], self.regs[0x1e]);
        (f & 0x08 != 0 && c & 0x08 != 0) || (f & 0x10 != 0 && c & 0x10 != 0)
    }
    pub fn advance(&mut self, now: u64) {
        let dt = now.saturating_sub(self.clock.now()) as f64 / 1e9;
        self.clock.advance(now);
        let ext = self.regs[0x1c];
        if ext & 0x10 != 0 && self.timer_reload() != 0 {
            let hz = match ext & 7 { 0 => 4096.0, 1 => 64.0, 2 => 1.0, 3 => 1.0 / 60.0, _ => 1.0 / 3600.0 };
            self.timer_left -= dt * hz;
            if self.timer_left <= 0.0 {
                self.regs[FLAG] |= 0x10;
                self.timer_left += self.timer_reload() as f64;
                if self.timer_left <= 0.0 { self.timer_left = self.timer_reload() as f64; }
            }
        }
        let minute = self.clock.seconds().div_euclid(60);
        if minute != self.minute_seen {
            self.minute_seen = minute;
            let a = [self.regs[0x17], self.regs[0x18], self.regs[0x19]];
            if a.iter().any(|r| r & 0x80 == 0) {
                let f = self.clock.fields();
                let day_ok = a[2] & 0x80 != 0
                    || if ext & 0x08 != 0 { unbcd(a[2] & 0x3f) as i64 == f.day } else { a[2] & (1 << f.weekday) != 0 };
                if (a[0] & 0x80 != 0 || unbcd(a[0] & 0x7f) as i64 == f.minute) && (a[1] & 0x80 != 0 || unbcd(a[1] & 0x3f) as i64 == f.hour) && day_ok {
                    self.regs[FLAG] |= 0x08;
                }
            }
        }
    }
    fn reg(&self, r: u8) -> u8 {
        let f = self.clock.fields();
        match r {
            0x10 => bcd(f.second as u32),
            0x11 => bcd(f.minute as u32),
            0x12 => bcd(f.hour as u32),
            0x13 => 1 << f.weekday,
            0x14 => bcd(f.day as u32),
            0x15 => bcd(f.month as u32),
            0x16 => bcd(f.year.rem_euclid(100) as u32),
            0x1a | 0x1b if self.regs[0x1c] & 0x10 != 0 => (self.timer_left.ceil().clamp(0.0, 65535.0) as u16).to_le_bytes()[(r - 0x1a) as usize],
            0x1d => self.regs[FLAG] | if self.voltage_lost { 0x02 } else { 0 },
            _ => self.regs[(r & 0x3f) as usize],
        }
    }
    fn set_reg(&mut self, r: u8, v: u8) {
        match r {
            0x10..=0x16 => {
                let mut f = self.clock.fields();
                match r {
                    0x10 => f.second = unbcd(v & 0x7f) as i64,
                    0x11 => f.minute = unbcd(v & 0x7f) as i64,
                    0x12 => f.hour = unbcd(v & 0x3f) as i64,
                    0x13 => if v & 0x7f != 0 { f.weekday = (v & 0x7f).trailing_zeros() as i64 },
                    0x14 => f.day = unbcd(v & 0x3f) as i64,
                    0x15 => f.month = unbcd(v & 0x1f) as i64,
                    _ => f.year = 2000 + unbcd(v) as i64,
                }
                self.clock.set_fields(f);
                self.minute_seen = self.clock.seconds().div_euclid(60);
            }
            0x1a | 0x1b => { self.regs[r as usize] = v; self.timer_left = self.timer_reload() as f64; }
            0x1c => { if v & 0x10 != 0 && self.regs[0x1c] & 0x10 == 0 { self.timer_left = self.timer_reload() as f64; } self.regs[0x1c] = v; }
            0x1d => {
                // W0C: a 0 clears the flag, a 1 leaves it
                if v & 0x02 == 0 { self.voltage_lost = false; }
                self.regs[FLAG] &= v & 0x38 | !0x38;
            }
            0x1e => { self.clock.set_stopped(v & 0x40 != 0); self.regs[0x1e] = v; }
            _ => self.regs[(r & 0x3f) as usize] = v,
        }
    }
}

impl I2cDevice for Rx8130ce {
    fn start(&mut self, read: bool) -> bool { self.p.start(read); true }
    fn write(&mut self, b: u8) -> bool {
        if let Some(r) = self.p.write(b) { self.set_reg(r, b); self.p.ptr = r.wrapping_add(1); }
        true
    }
    fn read(&mut self) -> u8 { let r = self.p.ptr; self.p.ptr = r.wrapping_add(1); self.reg(r) }
}

impl super::RealTimeClock for Rx8130ce {
    fn set_unix(&mut self, unix: i64) { self.clock.set_unix(unix); self.minute_seen = self.clock.seconds().div_euclid(60); self.voltage_lost = false; }
    fn unix(&self) -> i64 { self.clock.unix() }
    fn advance(&mut self, now: u64) { Rx8130ce::advance(self, now); }
    fn int_low(&self) -> bool { Rx8130ce::int_low(self) }
}

#[cfg(test)]
mod tests {
    use super::super::{days_from_civil, RealTimeClock, SECS_2000};
    use super::*;
    fn wr(c: &mut Rx8130ce, r: u8, data: &[u8]) { c.start(false); c.write(r); for &b in data { c.write(b); } c.stop(); }
    fn rd(c: &mut Rx8130ce, r: u8, n: usize) -> Vec<u8> { c.start(false); c.write(r); c.start(true); let v = (0..n).map(|_| c.read()).collect(); c.stop(); v }
    fn unix(y: i64, mo: i64, d: i64, h: i64, mi: i64, s: i64) -> i64 { SECS_2000 + (days_from_civil(y, mo, d) - days_from_civil(2000, 1, 1)) * 86_400 + h * 3600 + mi * 60 + s }

    #[test]
    fn esphome_setup_write_and_read_time() {
        let mut c = Rx8130ce::at_unix(unix(2026, 1, 1, 0, 0, 0));
        c.voltage_lost = true;
        // RX8130Component::setup: offset 0, extension 0, keep VLF, control 0 = 0, control 1 = 30h, STOP off
        wr(&mut c, 0x30, &[0x00]);
        wr(&mut c, 0x1c, &[0x00]);
        let flags = rd(&mut c, 0x1d, 1)[0];
        assert_eq!(flags & 0x02, 0x02, "VLF");
        wr(&mut c, 0x1d, &[flags & 0x02]);
        wr(&mut c, 0x1e, &[0x00]);
        wr(&mut c, 0x1f, &[0x30]);
        wr(&mut c, 0x1e, &[0x00]);
        // write_time: STOP, 7 bytes from 10h, flags 0, STOP off
        wr(&mut c, 0x1e, &[0x40]);
        wr(&mut c, 0x10, &[0x59, 0x59, 0x23, 1 << 1, 0x14, 0x12, 0x26]);   // 2026-12-14 23:59:59, Monday
        wr(&mut c, 0x1d, &[0x00]);
        wr(&mut c, 0x1e, &[0x00]);
        assert_eq!(rd(&mut c, 0x1d, 1)[0] & 0x02, 0, "the time is valid again");
        c.advance(1_000_000_000);
        // M5Unified getDateTime: 7 bytes from 10h; the weekday a single bit
        assert_eq!(rd(&mut c, 0x10, 7), [0x00, 0x00, 0x00, 1 << 2, 0x15, 0x12, 0x26]);
        assert_eq!(c.unix(), unix(2026, 12, 15, 0, 0, 0));
    }

    #[test]
    fn m5unified_timer_and_alarm_irq() {
        let mut c = Rx8130ce::at_unix(unix(2026, 1, 1, 10, 0, 0));
        // setTimerIRQ(2000 ms) at 64 Hz: TSEL, clear TF, TIE, count 128, verify, TE
        let ext = rd(&mut c, 0x1c, 1)[0];
        wr(&mut c, 0x1c, &[(ext & !0x17) | 0x01]);
        wr(&mut c, 0x1d, &[0xaf]);
        wr(&mut c, 0x1e, &[0x10]);
        wr(&mut c, 0x1a, &[128, 0]);
        assert_eq!(rd(&mut c, 0x1a, 2), [128, 0]);
        wr(&mut c, 0x1c, &[0x11]);
        c.advance(1_900_000_000);
        assert!(!c.int_low());
        c.advance(2_100_000_000);
        assert!(c.int_low());
        assert_eq!(rd(&mut c, 0x1d, 1)[0] & 0x18, 0x10, "getIRQstatus sees TF");
        wr(&mut c, 0x1d, &[0xa7]);                                         // clearIRQ
        assert!(!c.int_low());
        wr(&mut c, 0x1c, &[0x01]);
        // setAlarmIRQ at 10:01 on day 1: AIE off, WADA on, 17h..19h, clear AF, AIE on
        wr(&mut c, 0x1e, &[0x00]);
        wr(&mut c, 0x1c, &[0x09]);
        wr(&mut c, 0x17, &[0x01, 0x10, 0x01]);
        wr(&mut c, 0x1d, &[0xb7]);
        wr(&mut c, 0x1e, &[0x08]);
        c.advance(40_000_000_000);
        assert!(!c.int_low());
        c.advance(62_000_000_000);
        assert!(c.int_low());
        assert_eq!(rd(&mut c, 0x1d, 1)[0] & 0x08, 0x08);
    }
}
