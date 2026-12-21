//! BM8563 real-time clock (I2C 0x51), register-compatible with the PCF8563: BCD calendar,
//! alarm, countdown timer, and the INT output they share. The clock runs on emulated time from
//! the moment it was last set; a fresh chip starts at 2000-01-01 until the
//! board sets it. The weekday counts on from what was written, as the register does.
use super::{Clock, Fields, START_UNIX};
use crate::{bcd, unbcd, RegPtr};
use esp_periph::i2c::I2cDevice;

#[derive(emu_snap::Snap)]
pub struct Bm8563 {
    pub regs: [u8; 16],
    p: RegPtr,
    clock: Clock,
    /// countdown timer state: remaining source-clock ticks as a fraction
    timer_left: f64,
    minute_seen: i64,
    /// the oscillator-stop flag (VL): set until firmware writes the seconds register
    pub voltage_low: bool,
}

impl Default for Bm8563 { fn default() -> Self { Self::new() } }

impl Bm8563 {
    /// A clock that has been keeping the host's time (UTC).
    pub fn new() -> Self {
        Self::at_unix(START_UNIX)
    }
    pub fn at_unix(unix: i64) -> Self {
        let mut regs = [0u8; 16];
        regs[0x09] = 0x80; regs[0x0a] = 0x80; regs[0x0b] = 0x80; regs[0x0c] = 0x80;   // alarms disabled
        regs[0x0d] = 0x80; regs[0x0e] = 0x03;
        let clock = Clock::at_unix(unix);
        let minute_seen = clock.seconds().div_euclid(60);
        Bm8563 { regs, p: RegPtr::default(), clock, timer_left: 0.0, minute_seen, voltage_low: false }
    }
    pub fn set_unix(&mut self, unix: i64) { self.clock.set_unix(unix); self.seen(); }
    pub fn unix(&self) -> i64 { self.clock.unix() }
    /// The time was set: the alarm compares from the next minute the clock counts to.
    fn seen(&mut self) { self.minute_seen = self.clock.seconds().div_euclid(60); }
    /// The INT pin (open drain, active low): alarm or timer flag with its enable.
    pub fn int_low(&self) -> bool { let c = self.regs[1]; (c & 0x08 != 0 && c & 0x02 != 0) || (c & 0x04 != 0 && c & 0x01 != 0) }

    pub fn advance(&mut self, now: u64) {
        let dt = now.saturating_sub(self.clock.now()) as f64 / 1e9;
        self.clock.advance(now);
        // countdown timer: TE, source 4096 / 64 / 1 / (1/60) Hz, flag TF when it reaches zero, then reloads
        if self.regs[0x0e] & 0x80 != 0 && self.regs[0x0f] != 0 {
            let hz = [4096.0, 64.0, 1.0, 1.0 / 60.0][(self.regs[0x0e] & 3) as usize];
            self.timer_left -= dt * hz;
            if self.timer_left <= 0.0 { self.regs[1] |= 0x04; self.timer_left += self.regs[0x0f] as f64; if self.timer_left <= 0.0 { self.timer_left = self.regs[0x0f] as f64; } }
        }
        // alarm: AF is set when the clock counts to a minute where every enabled field matches
        let minute = self.clock.seconds().div_euclid(60);
        if minute != self.minute_seen {
            let from = self.minute_seen.max(minute - 1440);
            self.minute_seen = minute;
            for m in (from + 1)..=minute { if self.alarm_matches(&self.clock.fields_at(m * 60)) { self.regs[1] |= 0x08; } }
        }
    }
    fn alarm_matches(&self, f: &Fields) -> bool {
        let a = &self.regs[0x09..0x0d];
        let field = |r: u8, v: i64, mask: u8| r & 0x80 != 0 || unbcd(r & mask) as i64 == v;
        a.iter().any(|r| r & 0x80 == 0) && field(a[0], f.minute, 0x7f) && field(a[1], f.hour, 0x3f) && field(a[2], f.day, 0x3f) && field(a[3], f.weekday, 0x07)
    }

    fn reg(&self, r: u8) -> u8 {
        let f = self.clock.fields();
        match r & 0x0f {
            0x02 => bcd(f.second as u32) | (if self.voltage_low { 0x80 } else { 0 }),
            0x03 => bcd(f.minute as u32),
            0x04 => bcd(f.hour as u32),
            0x05 => bcd(f.day as u32),
            0x06 => f.weekday as u8,
            0x07 => bcd(f.month as u32) | (if f.year < 2000 { 0x80 } else { 0 }),
            0x08 => bcd((f.year.rem_euclid(100)) as u32),
            0x0f => if self.regs[0x0e] & 0x80 != 0 { self.timer_left.ceil().clamp(0.0, 255.0) as u8 } else { self.regs[0x0f] },
            x => self.regs[x as usize],
        }
    }
    fn set_reg(&mut self, r: u8, v: u8) {
        let r = r & 0x0f;
        match r {
            0x02..=0x08 => {
                let mut f = self.clock.fields();
                match r {
                    0x02 => { f.second = unbcd(v & 0x7f) as i64; self.voltage_low = false; }
                    0x03 => f.minute = unbcd(v & 0x7f) as i64,
                    0x04 => f.hour = unbcd(v & 0x3f) as i64,
                    0x05 => f.day = unbcd(v & 0x3f) as i64,
                    0x06 => f.weekday = (v & 7) as i64,
                    0x07 => { f.month = unbcd(v & 0x1f) as i64; f.year = f.year.rem_euclid(100) + if v & 0x80 != 0 { 1900 } else { 2000 }; }
                    _ => f.year = f.year - f.year.rem_euclid(100) + unbcd(v) as i64,
                }
                self.clock.set_fields(f);
                self.seen();
            }
            0x01 => {
                // AF and TF can only be cleared by writing 0; the enables are plain bits
                let flags = self.regs[1] & 0x0c & v;
                self.regs[1] = (v & 0x13) | flags;
            }
            0x00 => { self.clock.set_stopped(v & 0x20 != 0); self.regs[0] = v & 0xa8; }
            0x0f => { self.regs[0x0f] = v; self.timer_left = v as f64; }
            0x0e => { self.regs[0x0e] = v & 0x83; if v & 0x80 != 0 { self.timer_left = self.regs[0x0f] as f64; } }
            _ => self.regs[r as usize] = v,
        }
    }
}

impl I2cDevice for Bm8563 {
    fn start(&mut self, read: bool) -> bool { self.p.start(read); true }
    fn write(&mut self, b: u8) -> bool {
        if let Some(r) = self.p.write(b) { self.set_reg(r, b); self.p.ptr = self.p.ptr.wrapping_add(1) & 0x0f; }
        true
    }
    fn read(&mut self) -> u8 { let v = self.reg(self.p.ptr); self.p.ptr = self.p.ptr.wrapping_add(1) & 0x0f; v }
}

#[cfg(test)]
mod tests {
    use super::super::days_from_civil;
    use super::*;
    fn wr(c: &mut Bm8563, r: u8, data: &[u8]) { c.start(false); I2cDevice::write(c, r); for &b in data { I2cDevice::write(c, b); } }
    fn rd(c: &mut Bm8563, r: u8, n: usize) -> Vec<u8> { c.start(false); I2cDevice::write(c, r); c.start(true); (0..n).map(|_| I2cDevice::read(c)).collect() }

    #[test]
    fn calendar_round_trips_and_runs() {
        // 2026-12-08 15:04:05 UTC, a Tuesday
        let mut c = Bm8563::at_unix(days_from_civil(2026, 12, 8) * 86_400 + 15 * 3600 + 4 * 60 + 5);
        assert_eq!(rd(&mut c, 0x02, 7), [0x05, 0x04, 0x15, 0x08, 2, 0x12, 0x26]);
        c.advance(56_000_000_000);
        assert_eq!(rd(&mut c, 0x02, 2), [0x01, 0x05]);
        wr(&mut c, 0x02, &[0x58, 0x59, 0x23, 0x28, 0x03, 0x02, 0x24]);       // 2024-02-28 23:59:58
        c.advance(59_000_000_000);
        assert_eq!(rd(&mut c, 0x02, 7), [0x01, 0x00, 0x00, 0x29, 4, 0x02, 0x24], "leap day, a Thursday");
    }

    /// M5Unified's setDateTime (PCF8563_Class.inl) writes the seven registers in one burst: the
    /// day arrives while the month is still the old one. Found by tests/driver-oracle.
    #[test]
    fn a_day_the_old_month_does_not_have_is_kept() {
        let mut c = Bm8563::at_unix(days_from_civil(2028, 2, 29) * 86_400);
        wr(&mut c, 0x02, &[0x58, 0x59, 0x23, 0x30, 0x03, 0x12, 0x99]);
        assert_eq!(rd(&mut c, 0x02, 7), [0x58, 0x59, 0x23, 0x30, 0x03, 0x12, 0x99]);
        c.advance(3_000_000_000);
        assert_eq!(rd(&mut c, 0x02, 7), [0x01, 0x00, 0x00, 0x31, 0x04, 0x12, 0x99]);
    }

    #[test]
    fn timer_and_alarm_raise_int_and_flags_clear_by_writing_zero() {
        let mut c = Bm8563::at_unix(days_from_civil(2026, 1, 1) * 86_400 + 10 * 3600);
        wr(&mut c, 0x0e, &[0x82, 3]);                                     // 1 Hz, 3 ticks
        wr(&mut c, 0x01, &[0x01]);                                        // TIE
        c.advance(2_000_000_000);
        assert!(!c.int_low());
        c.advance(3_100_000_000);
        assert!(c.int_low());
        wr(&mut c, 0x01, &[0x01]);
        assert!(!c.int_low(), "TF cleared");
        wr(&mut c, 0x0e, &[0x00]);
        wr(&mut c, 0x09, &[0x01, 0x80, 0x80, 0x80]);                      // alarm at minute 01
        wr(&mut c, 0x01, &[0x02]);
        c.advance(70_000_000_000);
        assert!(c.int_low());
        assert_eq!(rd(&mut c, 0x01, 1)[0] & 0x08, 0x08);
    }
}

impl crate::RealTimeClock for Bm8563 {
    fn set_unix(&mut self, unix: i64) { Bm8563::set_unix(self, unix); }
    fn unix(&self) -> i64 { Bm8563::unix(self) }
    fn advance(&mut self, now: u64) { Bm8563::advance(self, now); }
    fn int_low(&self) -> bool { Bm8563::int_low(self) }
}
