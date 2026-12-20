//! Real-time clocks. Each chip implements `RealTimeClock`, through which the host sets the time.
pub mod bm8563;
pub mod pcf85063a;
pub mod pcf8563;
pub mod rx8130ce;

/// The host-facing side of a real-time clock.
pub trait RealTimeClock: emu_snap::Snap {
    fn set_unix(&mut self, unix: i64);
    fn unix(&self) -> i64;
    fn advance(&mut self, now: u64);
    /// The INT output (open drain, active low) is pulled low: a board's wiring brings it to a pin.
    fn int_low(&self) -> bool { false }
}
emu_snap::snap_dyn!(dyn RealTimeClock, dyn RealTimeClock + Send);

/// 2000-01-01 as a Unix time.
pub(crate) const SECS_2000: i64 = 946_684_800;

pub(crate) fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}
pub(crate) fn civil_from_days(z: i64) -> (i64, i64, i64) {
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
/// The time a clock chip's `new()` starts at: 2000-01-01 00:00:00. No chip reads the host's
/// clock, so that a run repeats; the board sets its clock to the world's epoch before the run
/// (`Board::with_rtc`, the `rtc` board command, docs/world/README.md).
pub(crate) const START_UNIX: i64 = SECS_2000;

/// Calendar fields as the BCD registers of a clock chip hold them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub(crate) struct Fields { pub year: i64, pub month: i64, pub day: i64, pub weekday: i64, pub hour: i64, pub minute: i64, pub second: i64 }

/// The time-keeping core the clock chips share: the calendar registers as last written, and
/// the whole seconds counted on emulated time since. Fields written one by one are kept as
/// written until the next second ticks (a burst may pass through a date like 02-29 of the old
/// year); the weekday counts on its own, as the chips' weekday registers do (firmware writes
/// it; the chip only increments it at midnight).
#[derive(Clone, Debug, emu_snap::Snap)]
pub(crate) struct Clock {
    /// the calendar at `set_at`
    raw: Fields,
    set_at: u64,
    now: u64,
    stopped: bool,
}
fn to_seconds(f: &Fields) -> i64 {
    let days = days_from_civil(f.year, f.month.clamp(1, 12), f.day.clamp(1, 31)) - days_from_civil(2000, 1, 1);
    days * 86_400 + f.hour.clamp(0, 23) * 3600 + f.minute.clamp(0, 59) * 60 + f.second.clamp(0, 59)
}
fn from_seconds(s: i64) -> Fields {
    let (days, rem) = (s.div_euclid(86_400), s.rem_euclid(86_400));
    let (year, month, day) = civil_from_days(days + days_from_civil(2000, 1, 1));
    Fields { year, month, day, weekday: (days + 6).rem_euclid(7), hour: rem / 3600, minute: rem / 60 % 60, second: rem % 60 }    // 2000-01-01 was a Saturday
}
impl Clock {
    pub fn at_unix(unix: i64) -> Self { Clock { raw: from_seconds(unix - SECS_2000), set_at: 0, now: 0, stopped: false } }
    fn elapsed(&self) -> i64 { if self.stopped { 0 } else { (self.now.saturating_sub(self.set_at) / 1_000_000_000) as i64 } }
    /// Seconds since 2000-01-01 00:00:00.
    pub fn seconds(&self) -> i64 { to_seconds(&self.raw) + self.elapsed() }
    pub fn now(&self) -> u64 { self.now }
    pub fn advance(&mut self, now: u64) { self.now = now; }
    pub fn unix(&self) -> i64 { self.seconds() + SECS_2000 }
    /// Set from the host: the weekday follows the date again.
    pub fn set_unix(&mut self, unix: i64) { self.set_seconds(unix - SECS_2000); }
    /// The count restarts at a whole second now (setting the time resets the prescaler).
    pub fn set_seconds(&mut self, s: i64) { self.raw = from_seconds(s); self.set_at = self.now; }
    /// Hold or release the divider chain; released, the next second ticks a full second later.
    pub fn set_stopped(&mut self, stop: bool) { if stop != self.stopped { self.raw = self.fields(); self.set_at = self.now; self.stopped = stop; } }
    pub fn stopped(&self) -> bool { self.stopped }
    pub fn fields(&self) -> Fields { self.fields_at(self.seconds()) }
    /// The calendar at `s` seconds since 2000, counting on from the registers as written.
    pub fn fields_at(&self, s: i64) -> Fields {
        let base = to_seconds(&self.raw);
        if s == base { return self.raw; }
        let mut f = from_seconds(s);
        f.weekday = (self.raw.weekday + s.div_euclid(86_400) - base.div_euclid(86_400)).rem_euclid(7);
        f
    }
    /// Write the calendar; the next second ticks a full second from now.
    pub fn set_fields(&mut self, f: Fields) { self.raw = f; self.set_at = self.now; }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_weekday_counts_on_from_what_was_written() {
        let mut c = Clock::at_unix(SECS_2000);
        assert_eq!(c.fields().weekday, 6, "2000-01-01 was a Saturday");
        let f = Fields { year: 2026, month: 12, day: 14, weekday: 3, hour: 23, minute: 59, second: 59 };
        c.set_fields(f);
        assert_eq!(c.fields(), f);
        c.advance(1_000_000_000);
        let g = c.fields();
        assert_eq!((g.day, g.weekday, g.hour), (15, 4, 0), "weekday 3 written for a Monday counts on to 4");
        c.set_stopped(true);
        c.advance(5_000_000_000);
        assert_eq!(c.fields(), g);
        c.set_stopped(false);
        c.advance(6_500_000_000);
        assert_eq!(c.fields().second, 1);
    }
}
