//! BM8563 real-time clock (I2C 0x51), register-compatible with the PCF8563: BCD calendar,
//! alarm, countdown timer, and the INT output they share. The clock runs on emulated time from
//! the moment it was last set; a fresh chip starts at the host's wall clock, as a board whose
//! backup cell kept the time would.
use crate::{bcd, unbcd, RegPtr};
use esp_periph::i2c::I2cDevice;

pub struct Bm8563 {
    pub regs: [u8; 16],
    p: RegPtr,
    /// seconds since 2000-01-01 00:00:00 at `set_at`
    base: i64,
    set_at: u64,
    now: u64,
    /// countdown timer state: remaining source-clock ticks as a fraction
    timer_left: f64,
    alarm_minute_seen: i64,
    /// the oscillator-stop flag (VL): set until firmware writes the seconds register
    pub voltage_low: bool,
}

const SECS_2000: i64 = 946_684_800;   // 2000-01-01 as a Unix time

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + if m <= 2 { 1 } else { 0 }, m, d)
}

impl Default for Bm8563 { fn default() -> Self { Self::new() } }

impl Bm8563 {
    /// A clock that has been keeping the host's time (UTC).
    pub fn new() -> Self {
        let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(SECS_2000);
        Self::at_unix(unix)
    }
    pub fn at_unix(unix: i64) -> Self {
        let mut regs = [0u8; 16];
        regs[0x09] = 0x80; regs[0x0a] = 0x80; regs[0x0b] = 0x80; regs[0x0c] = 0x80;   // alarms disabled
        regs[0x0d] = 0x80; regs[0x0e] = 0x03;
        Bm8563 { regs, p: RegPtr::default(), base: unix - SECS_2000, set_at: 0, now: 0, timer_left: 0.0, alarm_minute_seen: -1, voltage_low: false }
    }
    pub fn set_unix(&mut self, unix: i64) { self.base = unix - SECS_2000; self.set_at = self.now; }
    pub fn unix(&self) -> i64 { self.seconds() + SECS_2000 }
    fn seconds(&self) -> i64 {
        if self.regs[0] & 0x20 != 0 { return self.base; }          // STOP: the divider chain is held
        self.base + (self.now.saturating_sub(self.set_at) / 1_000_000_000) as i64
    }
    /// (year, month, day, weekday, hour, minute, second)
    pub fn calendar(&self) -> (i64, i64, i64, i64, i64, i64, i64) {
        let s = self.seconds();
        let (days, rem) = (s.div_euclid(86_400), s.rem_euclid(86_400));
        let (y, m, d) = civil_from_days(days + days_from_civil(2000, 1, 1));
        (y, m, d, (days + 6).rem_euclid(7), rem / 3600, rem / 60 % 60, rem % 60)     // 2000-01-01 was a Saturday
    }
    /// The INT pin (open drain, active low): alarm or timer flag with its enable.
    pub fn int_low(&self) -> bool { let c = self.regs[1]; (c & 0x08 != 0 && c & 0x02 != 0) || (c & 0x04 != 0 && c & 0x01 != 0) }

    pub fn advance(&mut self, now: u64) {
        let dt = now.saturating_sub(self.now) as f64 / 1e9;
        self.now = now;
        // countdown timer: TE, source 4096 / 64 / 1 / (1/60) Hz, flag TF when it reaches zero, then reloads
        if self.regs[0x0e] & 0x80 != 0 && self.regs[0x0f] != 0 {
            let hz = [4096.0, 64.0, 1.0, 1.0 / 60.0][(self.regs[0x0e] & 3) as usize];
            self.timer_left -= dt * hz;
            if self.timer_left <= 0.0 { self.regs[1] |= 0x04; self.timer_left += self.regs[0x0f] as f64; if self.timer_left <= 0.0 { self.timer_left = self.regs[0x0f] as f64; } }
        }
        // alarm: every enabled field matches, checked once per minute
        let (_, _, d, wd, h, mi, _) = self.calendar();
        let minute = self.seconds().div_euclid(60);
        if minute != self.alarm_minute_seen {
            self.alarm_minute_seen = minute;
            let a = &self.regs[0x09..0x0d];
            let field = |r: u8, v: i64, mask: u8| r & 0x80 != 0 || unbcd(r & mask) as i64 == v;
            let any = a.iter().any(|r| r & 0x80 == 0);
            if any && field(a[0], mi, 0x7f) && field(a[1], h, 0x3f) && field(a[2], d, 0x3f) && (a[3] & 0x80 != 0 || (a[3] & 7) as i64 == wd) { self.regs[1] |= 0x08; }
        }
    }

    fn reg(&self, r: u8) -> u8 {
        let (y, m, d, wd, h, mi, s) = self.calendar();
        match r & 0x0f {
            0x02 => bcd(s as u32) | (if self.voltage_low { 0x80 } else { 0 }),
            0x03 => bcd(mi as u32),
            0x04 => bcd(h as u32),
            0x05 => bcd(d as u32),
            0x06 => wd as u8,
            0x07 => bcd(m as u32) | (if y < 2000 { 0x80 } else { 0 }),
            0x08 => bcd((y.rem_euclid(100)) as u32),
            0x0f => if self.regs[0x0e] & 0x80 != 0 { self.timer_left.ceil().clamp(0.0, 255.0) as u8 } else { self.regs[0x0f] },
            x => self.regs[x as usize],
        }
    }
    fn set_reg(&mut self, r: u8, v: u8) {
        let r = r & 0x0f;
        match r {
            0x02..=0x08 => {
                let (mut y, mut m, mut d, _, mut h, mut mi, mut s) = self.calendar();
                match r {
                    0x02 => { s = unbcd(v & 0x7f) as i64; self.voltage_low = false; }
                    0x03 => mi = unbcd(v & 0x7f) as i64,
                    0x04 => h = unbcd(v & 0x3f) as i64,
                    0x05 => d = unbcd(v & 0x3f) as i64,
                    0x06 => {}                                                       // weekday follows the date
                    0x07 => { m = unbcd(v & 0x1f) as i64; y = if v & 0x80 != 0 { 1900 + y.rem_euclid(100) } else { 2000 + y.rem_euclid(100) }; }
                    _ => y = y - y.rem_euclid(100) + unbcd(v) as i64,
                }
                let days = days_from_civil(y, m.clamp(1, 12), d.clamp(1, 31)) - days_from_civil(2000, 1, 1);
                self.base = days * 86_400 + h.min(23) * 3600 + mi.min(59) * 60 + s.min(59);
                self.set_at = self.now;
            }
            0x01 => {
                // AF and TF can only be cleared by writing 0; the enables are plain bits
                let flags = self.regs[1] & 0x0c & v;
                self.regs[1] = (v & 0x13) | flags;
            }
            0x00 => { let stop = v & 0x20 != 0; if stop != (self.regs[0] & 0x20 != 0) { self.base = self.seconds(); self.set_at = self.now; } self.regs[0] = v & 0xa8; }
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
}
