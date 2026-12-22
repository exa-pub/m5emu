//! The CPU clock against the machine's time base. Emulated time (`SocBus::cycles`) counts at a
//! fixed rate, `Soc::CPU_HZ` (the fastest the chip's CPU runs); the cores count CPU cycles at the
//! frequency firmware selects in the clock registers. A bus converts what the cores spent into
//! time when it ticks, and the machine converts the time left until an event into the CPU cycles
//! it may run meanwhile. At the base frequency both are the same number and nothing is converted.

/// Converts CPU cycles at `hz` into time at `base_hz`, carrying the remainder, so that a CPU at
/// 160 MHz against a 240 MHz base advances time by exactly 3 for every 2 cycles.
#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub struct CpuClock {
    base_hz: u64,
    hz: u64,
    /// time per cycle as the reduced fraction `num / den`
    num: u64,
    den: u64,
    /// time not yet given out, in units of 1 / den
    rem: u64,
}

fn gcd(a: u64, b: u64) -> u64 { if b == 0 { a } else { gcd(b, a % b) } }

impl CpuClock {
    pub fn new(base_hz: u64) -> Self { CpuClock { base_hz, hz: base_hz, num: 1, den: 1, rem: 0 } }
    pub fn hz(&self) -> u64 { self.hz }
    pub fn mhz(&self) -> u32 { (self.hz / 1_000_000) as u32 }
    /// Switch to `hz`; returns whether it changed. The remainder carried so far is dropped: it is
    /// less than one CPU cycle.
    pub fn set_hz(&mut self, hz: u64) -> bool {
        let hz = hz.clamp(1, self.base_hz);
        if hz == self.hz { return false; }
        let g = gcd(self.base_hz, hz);
        *self = CpuClock { base_hz: self.base_hz, hz, num: self.base_hz / g, den: hz / g, rem: 0 };
        true
    }
    /// Time that `cycles` CPU cycles take.
    #[inline(always)]
    pub fn time_of(&mut self, cycles: u32) -> u64 {
        if self.num == self.den { return cycles as u64; }
        let t = cycles as u64 * self.num + self.rem;
        self.rem = t % self.den;
        t / self.den
    }
    /// CPU cycles that fit in `time`, rounded up so that a positive time is at least one cycle.
    #[inline(always)]
    pub fn cycles_in(&self, time: u64) -> u64 {
        if self.num == self.den { return time; }
        let c = (time as u128 * self.den as u128).div_ceil(self.num as u128);
        c.min(u64::MAX as u128) as u64
    }
}

/// `hz` over the divider `integer + num / den` of a clock register, `den` 0 meaning no fraction.
pub fn divided(hz: u64, integer: u32, num: u32, den: u32) -> u64 {
    if den == 0 || num == 0 { return hz / integer.max(1) as u64; }
    hz * den as u64 / (integer as u64 * den as u64 + num as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn slower_clocks_take_more_time_per_cycle() {
        let mut c = CpuClock::new(240_000_000);
        assert_eq!(c.time_of(100), 100);
        assert!(c.set_hz(80_000_000));
        assert_eq!(c.time_of(100), 300);
        assert_eq!(c.cycles_in(300), 100);
        assert_eq!(c.cycles_in(301), 101, "rounded up");
        assert!(c.set_hz(160_000_000));
        // 3 time units for every 2 cycles, the half carried
        assert_eq!((c.time_of(1), c.time_of(1), c.time_of(1), c.time_of(1)), (1, 2, 1, 2));
        assert_eq!(c.cycles_in(u64::MAX), u64::MAX / 3 * 2);
        assert!(!c.set_hz(160_000_000));
        assert!(c.set_hz(400_000_000) && c.hz() == 240_000_000, "never faster than the base");
    }
}
