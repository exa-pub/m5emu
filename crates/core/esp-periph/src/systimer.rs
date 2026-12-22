//! System timer: two 52-bit units at 16 MHz, three comparators (esp_timer and the FreeRTOS tick).
use crate::device::{Device, WriteEffect};
use emu_core::ClockDomain;

// ------------------------------------------------------------------ System timer (16 MHz, 2 units, 3 comparators)
#[derive(emu_snap::Snap)]
pub struct Systimer {
    /// one-shot alarm armed by COMPx_LOAD; fires when the unit counter reaches the target, at once
    /// for a target already passed (`due`: esp_timer arms targets in the past to fire "now")
    pub armed: [bool; 3],
    pub conf: u32,
    pub unit: [u64; 2], pub unit_latch: [u64; 2], pub load: [u64; 2],
    pub target: [u64; 3], pub target_conf: [u32; 3], pub period_start: [u64; 3],
    pub int_ena: u32, pub int_raw: u32,
    /// counts per tick of the clock domain, as a fraction, and its remainder: 1, except where the CPU
    /// clock is no multiple of 16 MHz (the P4's 360 MHz)
    rate: (u64, u64), ticks_acc: u64,
}
/// The 52-bit counters.
const MASK: u64 = (1 << 52) - 1;

/// Whether a comparator with target `target` fires at count `now`: at the target and, when the
/// target is set behind the counter, at once if it is behind by less than 2^51 - 1, otherwise only
/// after the counter wraps and reaches it (S3 TRM v1.8 §11.4.2, table 11.4-2 "Trigger Point"; the
/// same in C3 §10.4.2, C6 §13.4.2, P4 §17.5.2, C5 §14.5.2).
fn due(now: u64, target: u64) -> bool { now.wrapping_sub(target) & MASK < (1 << 51) - 1 }

/// Counter ticks until a comparator with target `target` fires, 0 if it is due.
fn ticks_to(now: u64, target: u64) -> u64 { if due(now, target) { 0 } else { target.wrapping_sub(now) & MASK } }

impl Systimer {
    /// CONF at reset 0x4600_0000 (every chip's SVD): unit 0 counts from reset.
    pub fn new() -> Self { Systimer { conf: 0x4600_0000, unit: [0; 2], unit_latch: [0; 2], load: [0; 2], target: [0; 3], target_conf: [0; 3], period_start: [0; 3], int_ena: 0, int_raw: 0, rate: (1, 1), ticks_acc: 0, armed: [false; 3] } }
    /// A timer that counts `num` for every `den` ticks it is given.
    pub fn with_rate(mut self, num: u64, den: u64) -> Self { self.rate = (num, den); self }
    pub fn tick(&mut self, ticks: u64) {
        let (num, den) = self.rate;
        let total = self.ticks_acc + ticks * num;
        self.ticks_acc = total % den;
        let ticks = total / den;
        for u in 0..2 {
            if self.conf & (1 << (30 - u as u32)) != 0 { self.unit[u] = (self.unit[u] + ticks) & ((1u64 << 52) - 1); }
        }
        for t in 0..3 {
            if self.conf & (1 << (24 + t as u32)) == 0 { continue; }
            let unit = ((self.target_conf[t] >> 31) & 1) as usize;
            let now = self.unit[unit];
            if self.target_conf[t] & (1 << 30) != 0 {
                let period = (self.target_conf[t] & 0x03ff_ffff) as u64;
                if period == 0 { continue; }
                let next = (self.period_start[t] + period) & MASK;
                if due(now, next) {
                    // the next target is the previous one plus the period, never the counter: alarms
                    // missed within this delivery of ticks fall in one, as on silicon in consecutive cycles
                    let missed = (now.wrapping_sub(next) & MASK) / period;
                    self.period_start[t] = (next + missed * period) & MASK;
                    self.int_raw |= 1 << t;
                }
            } else if self.armed[t] && due(now, self.target[t]) {
                self.armed[t] = false;
                self.int_raw |= 1 << t;
            }
        }
    }
    pub fn read(&mut self, off: u32) -> u32 {
        match off {
            0x0 => self.conf,
            0x4 | 0x8 => 1 << 29,
            0xc => (self.load[0] >> 32) as u32, 0x10 => self.load[0] as u32,
            0x14 => (self.load[1] >> 32) as u32, 0x18 => self.load[1] as u32,
            0x1c => (self.target[0] >> 32) as u32, 0x20 => self.target[0] as u32,
            0x24 => (self.target[1] >> 32) as u32, 0x28 => self.target[1] as u32,
            0x2c => (self.target[2] >> 32) as u32, 0x30 => self.target[2] as u32,
            0x34 => self.target_conf[0], 0x38 => self.target_conf[1], 0x3c => self.target_conf[2],
            0x40 => (self.unit_latch[0] >> 32) as u32, 0x44 => self.unit_latch[0] as u32,
            0x48 => (self.unit_latch[1] >> 32) as u32, 0x4c => self.unit_latch[1] as u32,
            0x64 => self.int_ena, 0x68 => self.int_raw, 0x70 => self.int_raw & self.int_ena,
            // TARGETx_LO_RO / HI_RO: the real target, in period mode the next one
            0x74 | 0x7c | 0x84 => self.real_target(((off - 0x74) / 8) as usize) as u32,
            0x78 | 0x80 | 0x88 => (self.real_target(((off - 0x78) / 8) as usize) >> 32) as u32,
            0xfc => 0x2006171,
            _ => { crate::mmio::unmodelled(); 0 }
        }
    }
    pub fn write(&mut self, off: u32, v: u32) {
        match off {
            0x0 => self.conf = v,
            0x4 => if v & (1 << 30) != 0 { self.unit_latch[0] = self.unit[0]; },
            0x8 => if v & (1 << 30) != 0 { self.unit_latch[1] = self.unit[1]; },
            0xc => self.load[0] = (self.load[0] & 0xffff_ffff) | ((v as u64 & 0xfffff) << 32), 0x10 => self.load[0] = (self.load[0] & !0xffff_ffff) | v as u64,
            0x14 => self.load[1] = (self.load[1] & 0xffff_ffff) | ((v as u64 & 0xfffff) << 32), 0x18 => self.load[1] = (self.load[1] & !0xffff_ffff) | v as u64,
            0x1c => self.target[0] = (self.target[0] & 0xffff_ffff) | ((v as u64 & 0xfffff) << 32), 0x20 => self.target[0] = (self.target[0] & !0xffff_ffff) | v as u64,
            0x24 => self.target[1] = (self.target[1] & 0xffff_ffff) | ((v as u64 & 0xfffff) << 32), 0x28 => self.target[1] = (self.target[1] & !0xffff_ffff) | v as u64,
            0x2c => self.target[2] = (self.target[2] & 0xffff_ffff) | ((v as u64 & 0xfffff) << 32), 0x30 => self.target[2] = (self.target[2] & !0xffff_ffff) | v as u64,
            0x34 => self.target_conf[0] = v, 0x38 => self.target_conf[1] = v, 0x3c => self.target_conf[2] = v,
            0x50 | 0x54 | 0x58 => { let t = ((off - 0x50) / 4) as usize; let unit = ((self.target_conf[t] >> 31) & 1) as usize; self.period_start[t] = self.unit[unit]; self.armed[t] = true; }
            0x5c => self.unit[0] = self.load[0], 0x60 => self.unit[1] = self.load[1],
            0x64 => self.int_ena = v & 7, 0x6c => self.int_raw &= !v,
            _ => crate::mmio::unmodelled(),
        }
    }
    /// The value comparator `t` compares with: its target, or in period mode the previous alarm
    /// (or the count at COMPx_LOAD) plus the period.
    pub fn real_target(&self, t: usize) -> u64 {
        if self.target_conf[t] & (1 << 30) != 0 { (self.period_start[t] + (self.target_conf[t] & 0x03ff_ffff) as u64) & MASK } else { self.target[t] }
    }
    pub fn irq(&self, t: usize) -> bool { self.int_raw & self.int_ena & (1 << t) != 0 }
}

impl Device for Systimer {
    fn read(&mut self, off: u32) -> u32 { Systimer::read(self, off) }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { Systimer::write(self, off, v); WriteEffect::NONE }
    fn irq_sources(&self) -> u64 { (0..3).fold(0, |m, t| m | ((self.irq(t) as u64) << t)) }
    fn clock(&self) -> Option<ClockDomain> { Some(ClockDomain::Systimer) }
    fn tick(&mut self, ticks: u64) { Systimer::tick(self, ticks) }
    /// Systimer ticks until the earliest armed comparator fires.
    fn has_deadline(&self) -> bool { true }
    fn next_deadline(&self) -> Option<u64> {
        let mut best: Option<u64> = None;
        for t in 0..3 {
            if self.conf & (1 << (24 + t as u32)) == 0 { continue; }
            let unit = ((self.target_conf[t] >> 31) & 1) as usize;
            let now = self.unit[unit];
            let ticks = if self.target_conf[t] & (1 << 30) != 0 {
                let period = (self.target_conf[t] & 0x03ff_ffff) as u64;
                if period == 0 { continue; }
                ticks_to(now, (self.period_start[t] + period) & MASK)
            } else if self.armed[t] { ticks_to(now, self.target[t]) } else { continue };
            // a stopped unit reaches nothing, but what is due fires
            if ticks != 0 && self.conf & (1 << (30 - unit as u32)) == 0 { continue; }
            best = Some(best.map_or(ticks, |b| b.min(ticks)));
        }
        // domain ticks until the counter has moved by that much
        let (num, den) = self.rate;
        best.map(|counts| (counts * den).saturating_sub(self.ticks_acc).div_ceil(num))
    }
}

impl Default for Systimer { fn default() -> Self { Self::new() } }

#[cfg(test)]
mod tests {
    //! Comparator semantics against the S3 TRM v1.8 §11.4.2 (table 11.4-2), shared by C3, C6, P4, C5.
    use super::*;
    const UNIT0_WORK: u32 = 1 << 30;
    fn comp_en(t: u32) -> u32 { 1 << (24 + t) }
    const PERIOD_MODE: u32 = 1 << 30;

    fn timer(conf: u32) -> Systimer { let mut s = Systimer::new(); s.conf = conf; s.int_ena = 7; s }

    #[test]
    fn a_target_already_passed_fires_at_once() {
        let mut s = timer(UNIT0_WORK | comp_en(0));
        s.unit[0] = 1000;
        s.write(0x20, 10);          // TARGET0_LO behind the counter
        s.write(0x50, 1);           // COMP0_LOAD
        assert_eq!(s.next_deadline(), Some(0));
        s.tick(1);
        assert!(s.irq(0));
    }

    #[test]
    fn a_target_2_pow_51_behind_waits_for_the_wrap() {
        let mut s = timer(UNIT0_WORK | comp_en(0));
        s.unit[0] = (1 << 51) + 100;
        s.target[0] = 0;
        s.armed[0] = true;
        s.tick(1);
        assert!(!s.irq(0));
        assert_eq!(s.next_deadline(), Some((1u64 << 52) - (1 << 51) - 101));
    }

    #[test]
    fn a_target_ahead_fires_when_reached() {
        let mut s = timer(UNIT0_WORK | comp_en(0));
        s.write(0x20, 100);
        s.write(0x50, 1);
        s.tick(99);
        assert!(!s.irq(0));
        s.tick(1);
        assert!(s.irq(0));
    }

    #[test]
    fn period_mode_targets_advance_by_the_period() {
        let mut s = timer(UNIT0_WORK | comp_en(0));
        s.write(0x34, PERIOD_MODE | 100);
        s.write(0x50, 1);           // t1 = 0
        s.tick(100);
        assert!(s.irq(0));
        assert_eq!(s.real_target(0), 200);
        s.write(0x6c, 1);
        s.tick(250);                // count 350: the alarms at 200 and 300 fall in one delivery
        assert!(s.irq(0));
        assert_eq!(s.real_target(0), 400);
    }

    #[test]
    fn period_mode_keeps_its_target_when_the_counter_is_loaded_backwards() {
        let mut s = timer(UNIT0_WORK | comp_en(0));
        s.write(0x34, PERIOD_MODE | 100);
        s.unit[0] = 1_000_000;
        s.write(0x50, 1);           // t1 = 1_000_000: next alarm at 1_000_100
        s.write(0x10, 5);           // UNIT0_LOAD_LO
        s.write(0x5c, 1);           // UNIT0_LOAD: the counter goes back to 5
        s.tick(1);
        assert!(!s.irq(0), "a target ahead after the load is not due");
        assert_eq!(s.real_target(0), 1_000_100);
        assert_eq!(s.next_deadline(), Some(1_000_100 - 6));
    }

    #[test]
    fn a_rate_below_one_loses_no_count_and_names_its_deadline() {
        let mut s = Systimer::new().with_rate(44, 45);
        for _ in 0..1000 { s.tick(9); }
        assert_eq!(s.unit[0], 8800);
        s.write(0x20, 8900);
        s.write(0x50, 1);
        s.write(0x0, 0x4700_0000);
        let left = s.next_deadline().unwrap();
        s.tick(left - 1);
        assert_eq!(s.int_raw & 1, 0);
        s.tick(1);
        assert_eq!(s.int_raw & 1, 1);
    }
}
