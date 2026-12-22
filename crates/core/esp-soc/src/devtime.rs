//! Lazy device time for a bus whose devices the machine would otherwise tick at every round.
//!
//! The machine calls `SocBus::tick` after each round of a few dozen instructions. A bus that
//! keeps a `DeviceTime` collects those cycles instead and delivers them to its device models in
//! one call (`take`) only when something could happen: at the next deadline the bus derives from
//! its devices after each delivery (`set_budget`), before any register access, and at the round
//! after an access or a host edit (`touch`). Between two deliveries no device changes anything
//! a register, an interrupt line, memory or the board shows, so the machine sees exactly what
//! per-round delivery would show, provided that
//! - every device's time is additive (two deliveries of a and b cycles do what one of a + b
//!   does), and
//! - every deadline is the round at which the device would act, or earlier (never later).
//!
//! A deadline of 0 delivers at the next round, which is what a bus uses for a device that is
//! busy in a way it cannot predict. `M5EMU_EAGER_DEVICES` (or `set_lazy(false)`) delivers every
//! round, which is what the lockstep test compares a lazy machine with.
#[derive(emu_snap::Snap)]
pub struct DeviceTime {
    pending: u64,
    budget: u64,
    lazy: bool,
    /// the board's next deadline as the last budget counted it
    board: Option<u64>,
    /// the timers' next deadline as the last budget counted it, from the last delivery
    timer: u64,
}
/// A deadline nearer than this is asked of the devices, for the cycle.
const NEAR: u64 = 4096;

impl Default for DeviceTime { fn default() -> Self { Self::new() } }

impl DeviceTime {
    pub fn new() -> Self { DeviceTime { pending: 0, budget: 0, board: None, timer: 0, lazy: std::env::var_os("M5EMU_EAGER_DEVICES").is_none() } }
    /// Off: deliver at every round (the reference the lazy mode must agree with).
    pub fn set_lazy(&mut self, on: bool) { self.lazy = on; }
    pub fn lazy(&self) -> bool { self.lazy }
    /// A round of `cycles` passed: true when they must be delivered now.
    #[inline(always)]
    pub fn tick(&mut self, cycles: u64) -> bool {
        self.pending += cycles;
        !self.lazy || self.pending >= self.budget
    }
    /// The cycles not delivered yet, now delivered.
    #[inline(always)]
    pub fn take(&mut self) -> u64 { std::mem::take(&mut self.pending) }
    pub fn pending(&self) -> u64 { self.pending }
    /// After a delivery: the next one is due once `cycles` more have passed (0: the next round).
    #[inline(always)]
    pub fn set_budget(&mut self, cycles: u64) { self.budget = cycles; }
    /// The board's next deadline (`BoardModel::next_deadline`), asked for a new budget.
    pub fn set_board(&mut self, at: Option<u64>) { self.board = at; }
    /// The board's next deadline without asking it, which the machine would at every round; asked
    /// again (`live`) while something may have changed since the last budget.
    #[inline(always)]
    pub fn board(&self, live: impl FnOnce() -> Option<u64>) -> Option<u64> { if self.budget == 0 { live() } else { self.board } }
    /// The timers' next deadline (`Dispatch::cycles_until_deadline`), asked for a new budget.
    pub fn set_timer(&mut self, cycles: u32) { self.timer = if cycles == u32::MAX { u64::MAX } else { cycles as u64 }; }
    /// Cycles until the timers' next deadline, `None` without one. While it is far and nothing was
    /// touched since the last budget no device is asked: asking each at every round of a sleeping
    /// chip is most of what such a chip costs.
    #[inline(always)]
    pub fn timer(&self, live: impl FnOnce() -> u32) -> Option<u64> {
        if self.budget != 0 {
            if self.timer == u64::MAX { return None; }
            let left = self.timer.saturating_sub(self.pending);
            if left > NEAR { return Some(left); }
        }
        match live() { u32::MAX => None, cycles => Some(cycles.max(1) as u64) }
    }
    /// A register access or a host edit changed device state: deliver at the next round.
    #[inline(always)]
    pub fn touch(&mut self) { self.budget = 0; }
    /// Cycles until the next delivery is due (at least 1).
    pub fn until_due(&self) -> u64 { self.budget.saturating_sub(self.pending).max(1) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn delivers_at_the_budget_or_after_a_touch() {
        let mut t = DeviceTime { pending: 0, budget: 0, lazy: true, board: None, timer: 0 };
        assert!(t.tick(64));
        assert_eq!(t.take(), 64);
        t.set_budget(150);
        assert!(!t.tick(64) && !t.tick(64));
        assert_eq!(t.until_due(), 22);
        assert!(t.tick(64));
        assert_eq!(t.take(), 192);
        t.set_budget(1000);
        assert!(!t.tick(64));
        t.touch();
        assert!(t.tick(64));
        assert_eq!(t.take(), 128);
        t.set_lazy(false);
        t.set_budget(1000);
        assert!(t.tick(64));
    }
}
