//! Timer group: two 54-bit timers with prescaler and alarm, the watchdog (`mwdt`), and the
//! calibration of the slow clocks against the crystal (RTCCALICFG). Which clock the timers and the
//! watchdog count is chosen in the group's own registers on the S3 and C3 (T0_USE_XTAL,
//! WDT_USE_XTAL) and in the chip's clock registers on the others, whose SoC crates say so with
//! `set_timer_clock` and `set_wdt_clock`.
use crate::device::{Device, WriteEffect};
use crate::regram::RegRam;
use crate::{APB_HZ, RTC_SLOW_HZ, XTAL_HZ};
use emu_core::ClockDomain;

// ------------------------------------------------------------------ Timer group (T0/T1 + WDT + RTC calibration)
#[derive(emu_snap::Snap)]
pub struct TimerGroup {
    ram: RegRam,
    pub t: [Timer; 2],
    pub int_raw: u32, pub int_ena: u32,
    /// WDTCONFIG0..WDTWPROTECT at 0x48..0x64
    pub wdt: crate::mwdt::Mwdt,
    /// its bit in INT_RAW/ST/ENA/CLR: 2 after T0 and T1, 1 on the C3 and C6, which have one timer
    wdt_bit: u32,
    /// a watchdog stage reset the chip (true: the system, false: the CPU), for the SoC to take
    pub wdt_reset: Option<bool>,
    /// T0_USE_XTAL and WDT_USE_XTAL choose between APB and the crystal (S3 and C3)
    own_select: bool,
    /// the rate of the ticks the group receives (`ClockDomain::Apb`: a quarter of the P4's CPU
    /// clock, not its APB clock)
    pub tick_hz: u64,
    /// the crystal, which the calibration counts in
    pub xtal_hz: u64,
    /// the frequencies behind RTC_CALI_CLK_SEL, 0 for a clock the board does not have: the RTC
    /// slow clock, RC_FAST divided by 256, a 32 kHz crystal (reset: the S3's and C3's)
    pub cal_hz: [u64; 4],
}

/// RC_FAST, `SOC_CLK_RC_FAST_FREQ_APPROX` of every chip from the S3 on (ESP-IDF v5.5
/// `soc/*/include/soc/clk_tree_defs.h`).
pub const RC_FAST_HZ: u64 = 17_500_000;
/// Timer clocks are kept in units of 100 kHz, which every source divides evenly.
const CLOCK_UNIT: u64 = 100_000;
#[derive(Default, Clone, Copy, emu_snap::Snap)]
pub struct Timer { pub config: u32, pub count: u64, pub latch: u64, pub alarm: u64, pub load: u64,
                   /// source clocks since the last step, times the group's tick rate in CLOCK_UNITs
                   pub prescale_acc: u64,
                   /// the source clock in CLOCK_UNITs, 0 while it is gated
                   clock: u64 }
impl TimerGroup {
    /// The S3's group: two timers, the clocks chosen in its own registers.
    pub fn new() -> Self { Self::with_wdt(2, (1, 1)).with_own_clock_select() }
    /// A group whose watchdog interrupt is bit `wdt_bit` of INT_RAW (the SVDs' INT_RAW_TIMERS) and
    /// whose watchdog clock runs `ratio.0 / ratio.1` times as fast as the APB-domain ticks
    /// (`mwdt::Mwdt::with_ratio`).
    pub fn with_wdt(wdt_bit: u32, ratio: (u64, u64)) -> Self { TimerGroup { ram: { let mut r = RegRam::new(); r.write(0x80, 0xffff_ff98); r }, t: [Timer::at_reset(); 2], int_raw: 0, int_ena: 0, wdt: crate::mwdt::Mwdt::with_ratio(ratio.0, ratio.1), wdt_bit, wdt_reset: None, own_select: false, tick_hz: APB_HZ, xtal_hz: XTAL_HZ, cal_hz: [RTC_SLOW_HZ, RC_FAST_HZ / 256, 0, RTC_SLOW_HZ] } }
    /// T0_USE_XTAL (TxCONFIG bit 9) and WDT_USE_XTAL (WDTCONFIG0 bit 21) select the crystal
    /// instead of APB (S3 and C3 `timer_group_reg.h`).
    pub fn with_own_clock_select(mut self) -> Self { self.own_select = true; self.wdt.set_ratio(1, 1); self }
    /// Timer `i` counts a clock of `hz` (0: gated).
    pub fn set_timer_clock(&mut self, i: usize, hz: u64) { self.t[i].clock = hz / CLOCK_UNIT; }
    /// The watchdog's prescaler counts a clock of `hz` (0: gated).
    pub fn set_wdt_clock(&mut self, hz: u64) { self.wdt.set_ratio(hz / CLOCK_UNIT, self.tick_hz / CLOCK_UNIT); }
    /// A finished calibration: RTC_CALI_VALUE, the crystal clocks in RTC_CALI_MAX periods of the
    /// clock measured, or `None` when that clock does not run and the measurement times out.
    fn calibration(&self) -> Option<u32> {
        let cfg = self.ram.read(0x68);
        let hz = self.cal_hz[(cfg >> 13 & 3) as usize];
        (hz != 0).then(|| (u64::from(cfg >> 16 & 0x7fff) * self.xtal_hz / hz) as u32 & 0x1ff_ffff)
    }
    fn raw(&self) -> u32 { self.int_raw | (self.wdt.int_raw as u32) << self.wdt_bit }
    pub fn tick(&mut self, apb_ticks: u64) {
        let tick = self.tick_hz / CLOCK_UNIT;
        for i in 0..2 {
            let t = &mut self.t[i];
            if t.config & (1 << 31) == 0 { continue; }   // TIMG_T0_EN
            if t.clock == 0 { continue; }
            let div = t.divider() * tick;
            t.prescale_acc += apb_ticks * t.clock;
            let mut steps = t.prescale_acc / div;
            t.prescale_acc %= div;
            // the comparator does not wait for the prescaler: an alarm the counter has already
            // passed fires at once
            if steps == 0 && !(t.config & (1 << 10) != 0 && t.steps_to_alarm() == 0) { continue; }
            let inc = t.config & (1 << 30) != 0;   // TIMG_T0_INCREASE
            if t.config & (1 << 10) != 0 {   // TIMG_T0_ALARM_EN
                let d = t.steps_to_alarm();
                if d <= steps {
                    self.int_raw |= 1 << i;
                    steps -= d;
                    // the alarm clears ALARM_EN, with or without auto-reload (the driver re-arms it),
                    // so the steps left count on from `load` or past the alarm without a second alarm
                    t.count = if t.config & (1 << 29) != 0 { t.load } else if d == 0 { t.count } else { t.alarm };
                    t.config &= !(1 << 10);
                }
            }
            t.count = if inc { t.count.wrapping_add(steps) } else { t.count.wrapping_sub(steps) } & COUNT_MASK;
        }
        if let Some(system) = self.wdt.tick(apb_ticks) { self.wdt_reset.get_or_insert(system); }
    }
    pub fn read(&mut self, off: u32) -> u32 {
        let (i, o) = if off < 0x24 { (0usize, off) } else if off < 0x48 { (1usize, off - 0x24) } else { (2, off) };
        if i < 2 {
            let t = &self.t[i];
            return match o { 0x0 => t.config, 0x4 => t.latch as u32, 0x8 => (t.latch >> 32) as u32, 0x10 => t.alarm as u32, 0x14 => (t.alarm >> 32) as u32, 0x18 => t.load as u32, 0x1c => (t.load >> 32) as u32, _ => { crate::mmio::unmodelled(); 0 } };
        }
        match off {
            // RTCCALICFG: a measurement is over at once, RDY with its result or CFG2's TIMEOUT
            0x68 => (self.ram.read(off) & !(1 << 15)) | (self.calibration().is_some() as u32) << 15,
            0x6c => self.calibration().map_or(0, |v| v << 7),                            // RTCCALICFG1.VALUE
            0x80 => (self.ram.read(off) & !1) | self.calibration().is_none() as u32,     // RTCCALICFG2.TIMEOUT
            0x48..=0x64 => self.wdt.read(off - 0x48).unwrap_or(0),
            0x70 => self.int_ena, 0x74 => self.raw(), 0x78 => self.raw() & self.int_ena,
            0xf8 => 0x2006191,
            _ => self.ram.fallback_read(off),
        }
    }
    pub fn write(&mut self, off: u32, v: u32) {
        let (i, o) = if off < 0x24 { (0usize, off) } else if off < 0x48 { (1usize, off - 0x24) } else { (2, off) };
        if i < 2 {
            let t = &mut self.t[i];
            match o {
                0x0 => { t.config = v; if self.own_select { t.clock = if v & (1 << 9) != 0 { XTAL_HZ } else { APB_HZ } / CLOCK_UNIT; } }
                0xc => t.latch = t.count,
                0x10 => t.alarm = (t.alarm & !0xffff_ffff) | v as u64, 0x14 => t.alarm = (t.alarm & 0xffff_ffff) | ((v as u64 & 0x3fffff) << 32),
                0x18 => t.load = (t.load & !0xffff_ffff) | v as u64, 0x1c => t.load = (t.load & 0xffff_ffff) | ((v as u64 & 0x3fffff) << 32),
                0x20 => t.count = t.load,
                _ => crate::mmio::unmodelled(),
            }
            return;
        }
        match off {
            0x48..=0x64 => {
                self.wdt.write(off - 0x48, v);
                if self.own_select { self.set_wdt_clock(if self.wdt.config[0] & (1 << 21) != 0 { XTAL_HZ } else { APB_HZ }); }
            }
            0x80 => self.ram.write(off, v & !7),                                         // TIMEOUT is read-only, bits 2:1 reserved
            0x70 => self.int_ena = v,
            0x7c => { self.int_raw &= !v; if v & (1 << self.wdt_bit) != 0 { self.wdt.int_raw = false; } }
            _ => self.ram.fallback_write(off, v),
        }
    }
}

/// The 54-bit counter of the timers on the ESP32-S3 and later.
const COUNT_MASK: u64 = (1 << 54) - 1;

impl Timer {
    /// TxCONFIG at reset: counting up, auto-reload, divider 1 (0x6000_2000 in every chip's SVD).
    pub fn at_reset() -> Timer { Timer { config: 0x6000_2000, clock: APB_HZ / CLOCK_UNIT, ..Default::default() } }
    /// The prescaler: 0 divides by 65536, 1 and 2 by 2 (S3 TRM v1.8 §12.2.1; C6 TRM v1.2 §14.3.1).
    pub fn divider(&self) -> u64 { match (self.config >> 13) & 0xffff { 0 => 65536, 1 => 2, d => d as u64 } }
    /// Counter steps until the alarm fires, 0 when it fires at once. S3 TRM v1.8 §12.2.3 and table
    /// 12.2-1 (the same in C3 §11.2.3, C6 §14.3.3, P4 §18.3.3, C5 §15.4.3): counting up, an alarm
    /// value at or behind the counter by less than 2^53 fires immediately, one ahead of it by up to
    /// 2^53 fires when the counter reaches it, and one more than 2^53 behind after the counter
    /// wraps; counting down, the mirror image.
    pub fn steps_to_alarm(&self) -> u64 {
        let up = self.config & (1 << 30) != 0;
        let (ahead, behind) = if up { (self.alarm.wrapping_sub(self.count), self.count.wrapping_sub(self.alarm)) } else { (self.count.wrapping_sub(self.alarm), self.alarm.wrapping_sub(self.count)) };
        if behind & COUNT_MASK < 1 << 53 { 0 } else { ahead & COUNT_MASK }
    }
}
impl Default for TimerGroup { fn default() -> Self { Self::new() } }

impl Device for TimerGroup {
    fn read(&mut self, off: u32) -> u32 { TimerGroup::read(self, off) }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { TimerGroup::write(self, off, v); WriteEffect::NONE }
    /// Sources in table order: T0, T1, WDT.
    fn irq_sources(&self) -> u64 {
        let wdt = self.wdt.int_raw && self.int_ena & (1 << self.wdt_bit) != 0;
        (self.int_raw & self.int_ena & 3 & !(1 << self.wdt_bit)) as u64 | (wdt as u64) << 2
    }
    fn clock(&self) -> Option<ClockDomain> { Some(ClockDomain::Apb) }
    fn tick(&mut self, apb_ticks: u64) { TimerGroup::tick(self, apb_ticks) }
    /// APB ticks until the earliest armed alarm.
    fn has_deadline(&self) -> bool { true }
    fn next_deadline(&self) -> Option<u64> {
        let mut best: Option<u64> = self.wdt.apb_ticks_until().map(|t| t.max(1));
        for t in &self.t {
            if t.config & (1 << 31) == 0 || t.config & (1 << 10) == 0 { continue; }
            if t.clock == 0 { continue; }
            let steps = t.steps_to_alarm();
            let apb = if steps == 0 { 1 } else { steps.saturating_mul(t.divider() * (self.tick_hz / CLOCK_UNIT)).saturating_sub(t.prescale_acc).div_ceil(t.clock).max(1) };
            best = Some(best.map_or(apb, |b| b.min(apb)));
        }
        best
    }
}

#[cfg(test)]
mod tests {
    //! Alarm semantics against the S3 TRM v1.8 §12.2 (table 12.2-1), shared by C3, C6, P4 and C5.
    use super::*;
    const EN: u32 = 1 << 31;
    const UP: u32 = 1 << 30;
    const AUTORELOAD: u32 = 1 << 29;
    const ALARM_EN: u32 = 1 << 10;
    fn div(d: u32) -> u32 { d << 13 }

    fn group(config: u32, count: u64, alarm: u64) -> TimerGroup {
        let mut g = TimerGroup::new();
        g.t[0] = Timer { config, count, alarm, ..Timer::at_reset() };
        g
    }

    #[test]
    fn an_alarm_at_the_count_fires() {
        let mut g = group(EN | UP | ALARM_EN | div(2), 0, 0);
        g.tick(2);
        assert_eq!(g.int_raw & 1, 1);
        assert_eq!(g.t[0].config & ALARM_EN, 0, "the alarm clears ALARM_EN");
    }

    #[test]
    fn an_alarm_behind_the_count_fires_at_once() {
        let mut g = group(EN | UP | ALARM_EN | div(2), 1000, 10);
        assert_eq!(g.t[0].steps_to_alarm(), 0);
        g.tick(2);
        assert_eq!(g.int_raw & 1, 1);
        // counting down, an alarm above the count is behind it
        let mut g = group(EN | ALARM_EN | div(2), 10, 1000);
        g.tick(2);
        assert_eq!(g.int_raw & 1, 1);
    }

    #[test]
    fn an_alarm_ahead_fires_when_the_count_reaches_it() {
        let mut g = group(EN | UP | ALARM_EN | div(2), 0, 100);
        g.tick(198);
        assert_eq!(g.int_raw, 0);
        assert_eq!(g.t[0].count, 99);
        g.tick(2);
        assert_eq!(g.int_raw & 1, 1);
        assert_eq!(g.t[0].count, 100);
    }

    #[test]
    fn an_alarm_more_than_2_pow_53_behind_waits_for_the_wrap() {
        let count = (1u64 << 53) + 5;
        let g = group(EN | UP | ALARM_EN | div(2), count, 4);
        // VALUE - ALARM >= 2^53: fires after the counter wraps and reaches ALARM
        assert_eq!(g.t[0].steps_to_alarm(), (1u64 << 54) - count + 4);
    }

    #[test]
    fn auto_reload_fires_once_until_re_armed() {
        let mut g = group(EN | UP | AUTORELOAD | ALARM_EN | div(2), 0, 10);
        g.tick(2 * 25);
        assert_eq!(g.int_raw & 1, 1);
        assert_eq!(g.t[0].count, 15, "reloaded from 0 at the alarm, then 15 more steps");
        assert_eq!(g.t[0].config & ALARM_EN, 0);
        g.int_raw = 0;
        g.tick(2 * 100);
        assert_eq!(g.int_raw, 0, "no second alarm without ALARM_EN");
        g.t[0].config |= ALARM_EN;   // the driver re-arms in its interrupt handler
        g.t[0].count = 0;
        g.tick(2 * 10);
        assert_eq!(g.int_raw & 1, 1);
    }

    #[test]
    fn divider_zero_is_65536_and_one_is_two() {
        assert_eq!(group(div(0), 0, 0).t[0].divider(), 65536);
        assert_eq!(group(div(1), 0, 0).t[0].divider(), 2);
        assert_eq!(group(div(2), 0, 0).t[0].divider(), 2);
        assert_eq!(group(div(80), 0, 0).t[0].divider(), 80);
    }

    /// ESP-IDF's `gptimer_one_shot_alarm` restarts a stopped timer past its alarm and finds the
    /// interrupt taken when `gptimer_start` returns, well before the 1 us step is over.
    #[test]
    fn a_due_alarm_does_not_wait_for_the_prescaler() {
        let mut g = group(EN | UP | ALARM_EN | div(80), 50, 10);
        assert_eq!(g.next_deadline(), Some(1));
        g.tick(1);
        assert_eq!((g.int_raw & 1, g.t[0].count), (1, 50));
    }

    #[test]
    fn the_timer_counts_the_clock_chosen_for_it() {
        let mut g = group(EN | UP | ALARM_EN | div(40), 0, 1000);
        g.set_timer_clock(0, 40_000_000);          // 1 MHz from the crystal
        assert_eq!(g.next_deadline(), Some(80_000));
        g.tick(80_000);
        assert_eq!((g.int_raw & 1, g.t[0].count), (1, 1000));
        g.set_timer_clock(0, 0);
        g.tick(80_000);
        assert_eq!(g.t[0].count, 1000, "a gated timer stands still");
        // T0_USE_XTAL, where the group has it
        let mut g = TimerGroup::new();
        g.write(0x0, EN | UP | div(40) | 1 << 9);
        g.tick(80_000);
        assert_eq!(g.t[0].count, 1000);
    }

    /// `rtc_clk_cal` (ESP-IDF `esp_hw_support/port/esp32c6/rtc_time.c`): the crystal's clocks in N
    /// periods of the clock measured; a clock that is not there times out.
    #[test]
    fn a_calibration_measures_the_selected_clock() {
        let mut g = TimerGroup::new();
        g.write(0x68, 1 << 31 | 100 << 16);
        assert_eq!((g.read(0x68) >> 15 & 1, g.read(0x6c) >> 7), (1, (100 * XTAL_HZ / RTC_SLOW_HZ) as u32));
        g.write(0x68, 1 << 31 | 100 << 16 | 1 << 13);
        assert_eq!(g.read(0x6c) >> 7, (100 * XTAL_HZ / (RC_FAST_HZ / 256)) as u32);
        g.write(0x68, 1 << 31 | 100 << 16 | 2 << 13);
        assert_eq!((g.read(0x68) >> 15 & 1, g.read(0x80) & 1), (0, 1), "no 32 kHz crystal");
    }

    #[test]
    fn the_deadline_is_the_step_that_reaches_the_alarm() {
        let g = group(EN | UP | ALARM_EN | div(4), 0, 10);
        assert_eq!(g.next_deadline(), Some(40));
    }
}
