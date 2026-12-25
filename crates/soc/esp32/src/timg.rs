//! Timer group of the classic ESP32: two 64-bit general timers and the LAC timer on APB with
//! prescaler and alarm, the watchdog's registers, and the RTC clock calibration the startup code
//! polls. ESP-IDF's `esp_timer` runs on TIMG0's LAC timer, FreeRTOS's run-time statistics and
//! most user code on T0 / T1.
//!
//! Layout (soc/timer_group_reg.h): T0 at 0x00, T1 at 0x24, WDT at 0x48, RTCCALICFG at 0x68,
//! LACT at 0x70, INT_ENA / RAW / ST / CLR at 0x98..0xa4 with bits T0, T1, WDT, LACT.
use emu_core::ClockDomain;
use esp_periph::{Device, RegRam, WriteEffect, RTC_SLOW_HZ, XTAL_HZ};

#[derive(Default, Clone, Copy, emu_snap::Snap)]
pub struct Timer { pub config: u32, pub count: u64, pub latch: u64, pub alarm: u64, pub load: u64, prescale_acc: u64 }

impl Timer {
    fn divider(&self) -> u64 { let d = ((self.config >> 13) & 0xffff) as u64; match d { 0 => 65536, 1 => 2, d => d } }
    fn enabled(&self) -> bool { self.config & (1 << 31) != 0 }
    fn increasing(&self) -> bool { self.config & (1 << 30) != 0 }
    fn alarm_enabled(&self) -> bool { self.config & (1 << 10) != 0 }
    /// Counter steps until the alarm fires, 0 when it fires at once. An alarm enabled when the
    /// counter has already reached (or passed) its value fires at once: "If an alarm value is set
    /// and the timer has already reached this value, the alarm is triggered immediately" (ESP-IDF
    /// timer documentation for this chip); esp-rtos arms a wake-up that is already due exactly so,
    /// counter reloaded to 0, alarm 0. A counter 100000 steps before its overflow has not passed
    /// an alarm at 100000: it wraps and reaches it (ESP-IDF's `gptimer_overflow` test). Where
    /// "passed" ends is a guess: half the counter's range, as on the later chips (esp-periph
    /// `timg`, whose TRMs give a table; this chip's does not).
    fn steps_to_alarm(&self) -> u64 {
        let (ahead, behind) = (self.alarm.wrapping_sub(self.count), self.count.wrapping_sub(self.alarm));
        let (ahead, behind) = if self.increasing() { (ahead, behind) } else { (behind, ahead) };
        if behind < 1 << 63 { 0 } else { ahead }
    }
    /// Advance by `apb` ticks; true when the alarm was reached.
    fn tick(&mut self, apb: u64) -> bool {
        if !self.enabled() { return false; }
        let div = self.divider();
        self.prescale_acc += apb;
        let mut steps = self.prescale_acc / div;
        self.prescale_acc %= div;
        if steps == 0 { return false; }
        let inc = self.increasing();
        let mut fired = false;
        if self.alarm_enabled() {
            if let Some(d) = Some(self.steps_to_alarm()).filter(|&d| d <= steps) {
                fired = true;
                steps -= d;
                // autoreload restarts from `load`; either way the remaining steps count on, and
                // ALARM_EN clears when the alarm fires (the driver re-arms it), so there is no second crossing
                self.count = if self.config & (1 << 29) != 0 { self.load } else { self.alarm };
                self.config &= !(1 << 10);
            }
        }
        self.count = if inc { self.count.wrapping_add(steps) } else { self.count.wrapping_sub(steps) };
        fired
    }
    /// APB ticks until the alarm, if it is armed and ahead.
    fn until_alarm(&self) -> Option<u64> {
        if !self.enabled() || !self.alarm_enabled() { return None; }
        // reached or passed already: due at the next step of the prescaler
        let steps = self.steps_to_alarm().max(1);
        Some((steps.saturating_mul(self.divider())).saturating_sub(self.prescale_acc).max(1))
    }
    fn read(&self, o: u32) -> u32 {
        match o { 0x00 => self.config, 0x04 => self.latch as u32, 0x08 => (self.latch >> 32) as u32, 0x10 => self.alarm as u32, 0x14 => (self.alarm >> 32) as u32,
                  0x18 => self.load as u32, 0x1c => (self.load >> 32) as u32, _ => { esp_periph::mmio::unmodelled(); 0 } }
    }
    fn write(&mut self, o: u32, v: u32) {
        match o {
            0x00 => self.config = v,
            0x04 => self.latch = (self.latch & !0xffff_ffff) | v as u64,
            0x08 => self.latch = (self.latch & 0xffff_ffff) | ((v as u64) << 32),
            0x0c => self.latch = self.count,                                  // UPDATE: latch the counter for reading
            0x10 => self.alarm = (self.alarm & !0xffff_ffff) | v as u64,
            0x14 => self.alarm = (self.alarm & 0xffff_ffff) | ((v as u64) << 32),
            0x18 => self.load = (self.load & !0xffff_ffff) | v as u64,
            0x1c => self.load = (self.load & 0xffff_ffff) | ((v as u64) << 32),
            0x20 => { self.count = self.load; self.prescale_acc = 0; }        // LOAD
            _ => esp_periph::mmio::unmodelled(),
        }
    }
}

#[derive(emu_snap::Snap)]
pub struct TimerGroup {
    ram: RegRam,
    /// T0, T1, LACT
    pub t: [Timer; 3],
    pub int_raw: u32,
    pub int_ena: u32,
    /// the watchdog, WDTCONFIG0..WDTWPROTECT at 0x48..0x64 (`esp_periph::mwdt`)
    pub wdt: esp_periph::mwdt::Mwdt,
    /// a watchdog stage reset the chip (true: the system, false: the CPU), for the SoC to take
    pub wdt_reset: Option<bool>,
}

impl Default for TimerGroup { fn default() -> Self { Self::new() } }

impl TimerGroup {
    pub fn new() -> Self {
        let mut g = TimerGroup { ram: RegRam::new(), t: [Timer::default(); 3], int_raw: 0, int_ena: 0, wdt: Default::default(), wdt_reset: None };
        for t in &mut g.t { t.config = 0x6000_2000; }                         // increasing, autoreload, divider 1
        // RTC_CALI_START_CYCLING at reset: one period of the 8.5 MHz oscillator / 256 is measured over
        // and over, which the ROM takes the crystal's frequency from
        g.ram.write(0x68, 0x1_3000);
        g
    }
    fn slot(off: u32) -> Option<(usize, u32)> {
        match off { 0x00..=0x20 => Some((0, off)), 0x24..=0x44 => Some((1, off - 0x24)), 0x70 => Some((2, 0)), 0x78..=0x94 => Some((2, off - 0x74)), _ => None }
    }
    pub fn read(&mut self, off: u32) -> u32 {
        if let Some((i, o)) = Self::slot(off) { return self.t[i].read(o); }
        match off {
            // RTCCALICFG: the measurement is ready as soon as it is started
            0x68 => self.ram.read(off) | (1 << 15),
            // RTCCALICFG1: XTAL cycles counted over RTC_CALI_MAX periods of the clock RTC_CALI_CLK_SEL
            // picks: the RTC slow clock, the 8.5 MHz oscillator / 256, or the 32.768 kHz crystal
            0x6c => {
                let cfg = self.ram.read(0x68);
                let hz = match (cfg >> 13) & 3 { 1 => 8_500_000 / 256, 2 => 32_768, _ => RTC_SLOW_HZ };
                ((((cfg >> 16) & 0x7fff) as u64 * XTAL_HZ / hz) as u32) << 7
            }
            0x48..=0x64 => self.wdt.read(off - 0x48).unwrap_or(0),
            0x98 => self.int_ena, 0x9c => self.raw(), 0xa0 => self.raw() & self.int_ena,
            0xf8 => 0x1604_290,
            _ => self.ram.fallback_read(off),
        }
    }
    pub fn write(&mut self, off: u32, v: u32) {
        if let Some((i, o)) = Self::slot(off) { self.t[i].write(o, v); return; }
        match off {
            0x48..=0x64 => { self.wdt.write(off - 0x48, v); }
            0x98 => self.int_ena = v,
            0xa4 => { self.int_raw &= !v; if v & (1 << 2) != 0 { self.wdt.int_raw = false; } }
            0x68 => self.ram.write(off, v),                                   // RTCCALICFG: used by the read of RTCCALICFG1
            _ => self.ram.fallback_write(off, v),
        }
    }
    pub fn tick(&mut self, apb: u64) {
        for (i, bit) in [(0usize, 0u32), (1, 1), (2, 3)] {
            if self.t[i].tick(apb) { self.int_raw |= 1 << bit; }
        }
        if let Some(system) = self.wdt.tick(apb) { self.wdt_reset.get_or_insert(system); }
    }
    /// INT_RAW: T0, T1, the watchdog (bit 2), LACT.
    fn raw(&self) -> u32 { self.int_raw | (self.wdt.int_raw as u32) << 2 }
}

impl Device for TimerGroup {
    fn read(&mut self, off: u32) -> u32 { TimerGroup::read(self, off) }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { TimerGroup::write(self, off, v); WriteEffect::NONE }
    /// Sources in table order: T0, T1, WDT, LACT. A timer's level interrupt is switched by
    /// LEVEL_INT_EN in its own CONFIG register and reaches the interrupt matrix whether or not its
    /// INT_ENA bit is set: esp-hal never writes INT_ENA on this chip ("the int_ena register is
    /// ineffective - interrupts fire even without int_ena enabling them") and its timers work on
    /// silicon. ESP-IDF sets both, so either condition raises the line here.
    fn irq_sources(&self) -> u64 {
        let level = |i: usize, bit: u32| if self.t[i].config & (1 << 11) != 0 { 1u32 << bit } else { 0 };
        let wdt_level = if self.wdt.config[0] & (1 << 21) != 0 { 1 << 2 } else { 0 };   // WDT_LEVEL_INT_EN
        (self.raw() & (self.int_ena | level(0, 0) | level(1, 1) | level(2, 3) | wdt_level) & 0xf) as u64
    }
    fn clock(&self) -> Option<ClockDomain> { Some(ClockDomain::Apb) }
    fn tick(&mut self, apb: u64) { TimerGroup::tick(self, apb) }
    fn has_deadline(&self) -> bool { true }
    fn next_deadline(&self) -> Option<u64> { self.t.iter().filter_map(Timer::until_alarm).chain(self.wdt.apb_ticks_until().map(|t| t.max(1))).min() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_counter_near_its_end_wraps_before_it_reaches_the_alarm() {
        // ESP-IDF's test `gptimer_overflow`: reload 100000 steps before the end, alarm at 100000
        let mut t = Timer { config: (1 << 31) | (1 << 30) | (1 << 29) | (1 << 10) | (80 << 13), count: u64::MAX - 100_000, alarm: 100_000, load: u64::MAX - 100_000, ..Default::default() };
        assert_eq!(t.until_alarm(), Some(200_001 * 80));
        assert!(!t.tick(200_000 * 80));
        assert!(t.tick(80));
        assert_eq!(t.count, u64::MAX - 100_000);
    }

    #[test]
    fn the_lac_timer_counts_latches_and_raises_its_level_interrupt() {
        let mut g = TimerGroup::new();
        g.write(0x70, (1 << 31) | (1 << 30) | (40 << 13));                    // enable, count up, 80 MHz / 40 = 2 MHz
        g.tick(80_000);
        g.write(0x80, 1);
        assert_eq!(g.read(0x78), 2000, "1 ms at 2 MHz");
        g.write(0x84, 3000); g.write(0x88, 0);
        g.write(0x70, (1 << 31) | (1 << 30) | (40 << 13) | (1 << 10) | (1 << 11));
        g.write(0x98, 1 << 3);
        assert_eq!(Device::next_deadline(&g), Some(1000 * 40));
        g.tick(39_999);
        assert_eq!(g.irq_sources(), 0);
        g.tick(1);
        assert_eq!(g.irq_sources(), 1 << 3);
        assert_eq!(g.read(0x70) & (1 << 10), 0, "alarm enable cleared by the hardware");
        g.write(0xa4, 1 << 3);
        assert_eq!(g.irq_sources(), 0);
        g.write(0x80, 1);
        assert_eq!(g.read(0x78), 3000, "no autoreload: counting continues from the alarm value");
    }

    #[test]
    fn an_alarm_armed_at_or_behind_the_counter_fires_at_once_and_level_int_en_is_enough() {
        // esp-rtos / esp-hal: counter reloaded to 0, alarm 0, LEVEL_INT_EN but no INT_ENA
        let mut g = TimerGroup::new();
        g.write(0x18, 0); g.write(0x1c, 0); g.write(0x20, 1);
        g.write(0x10, 0); g.write(0x14, 0);
        g.write(0x00, (1 << 31) | (1 << 30) | (2 << 13) | (1 << 11) | (1 << 10));
        assert!(Device::next_deadline(&g).is_some(), "the alarm is a deadline although no step is left to it");
        g.tick(2);
        assert_eq!(g.irq_sources(), 1, "fired on the first step, and reached the matrix without INT_ENA");
        assert_eq!(g.read(0x00) & (1 << 10), 0);
        g.write(0xa4, 1);
        // the counter runs on; an alarm value now behind it fires as soon as it is enabled
        g.tick(2 * 500);
        g.write(0x10, 100);
        g.write(0x00, (1 << 31) | (1 << 30) | (2 << 13) | (1 << 11) | (1 << 10));
        g.tick(2);
        assert_eq!(g.irq_sources(), 1);
        // without LEVEL_INT_EN and without INT_ENA the raw bit stays inside the block
        g.write(0xa4, 1);
        g.write(0x00, (1 << 31) | (1 << 30) | (2 << 13) | (1 << 10));
        g.tick(2);
        assert_eq!((g.int_raw & 1, g.irq_sources()), (1, 0));
    }

    #[test]
    fn t0_reloads_and_the_calibration_reports_the_slow_clock() {
        let mut g = TimerGroup::new();
        g.write(0x18, 100); g.write(0x20, 1);
        g.write(0x10, 110);
        g.write(0x00, (1 << 31) | (1 << 30) | (1 << 29) | (2 << 13) | (1 << 10));
        g.tick(2 * 25);
        g.write(0x0c, 1);
        assert_eq!((g.read(0x04), g.int_raw & 1), (115, 1), "ten steps to the alarm, reload, fifteen more");
        g.write(0x68, (1 << 31) | (100 << 16));
        assert_ne!(g.read(0x68) & (1 << 15), 0);
        assert_eq!(g.read(0x6c) >> 7, (100 * XTAL_HZ / RTC_SLOW_HZ) as u32);
    }
}
