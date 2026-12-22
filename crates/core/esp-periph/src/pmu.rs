//! Sleep of the chips with a PMU (C5, C6, P4, S31): the request, its rejection and the wake-up of
//! `PMU_SLP_WAKEUP_*` and `PMU_HP_INT_*` (`soc/pmu_reg.h`; `pmu_sleep_start` in ESP-IDF's
//! `esp_hw_support/port/<chip>/pmu_sleep.c` drives them), and the alarms of the LP timer that end
//! most sleeps (`soc/lp_timer_reg.h`, the S31's `rtc_timer_reg.h`).
//!
//! While the chip sleeps, its SoC holds the CPUs and gives time to the RTC domain only.
//! Light sleep loses nothing, whatever power domains it turns off: software that powered down the CPU
//! or the peripherals finds them as they were instead of restoring them, as after a rejected sleep. On
//! the P4 and S31 the CPUs start again from the ROM, since ESP-IDF's two cores wait for each other to
//! have done so. A
//! sleep that powers down the domain ESP-IDF turns off in deep sleep only (HP_AON on the C5 and C6,
//! the HP memory on the P4, HP_ALIVE on the S31) ends in a reset with cause DEEPSLEEP.
use crate::{Device, Gpio, RegRam, WriteEffect};

/// LP_CLKRST_RESET_CAUSE after a wake-up from deep sleep (`RESET_REASON_CORE_DEEP_SLEEP`).
pub const RST_DEEPSLEEP: u32 = 5;
/// The same after a light sleep that powered the CPUs down alone (`RESET_REASON_CPU_PMU_PWR_DOWN`, S31).
pub const RST_CPU_PWR_DOWN: u32 = 6;

/// Where a chip's PMU has the registers, and which bit each wake-up source has in WAKEUP_ENA
/// (`pmu_bit_defs.h`).
#[derive(Clone, Copy, emu_snap::Snap)]
pub struct PmuLayout {
    /// PMU_HP_SLEEP_DIG_POWER, and the power-down bit in it that only a deep sleep has
    /// (`PMU_SLEEP_POWER_CONFIG_DEFAULT` in `pmu_param.h` with the flags of `deep_sleep_start`)
    pub dig_power: u32, pub deep: u32,
    /// the power-down bits that take the CPUs, where a light sleep then ends in the ROM
    pub cpus: u32,
    /// PMU_SLP_WAKEUP_CNTL0 (SLEEP_REQ 31), _STATUS0 (WAKEUP_CAUSE), HP_INT_RAW
    pub cntl0: u32, pub status0: u32, pub int_raw: u32,
    /// SLP_REJECT_EN: its register and bit
    pub reject_en: (u32, u32),
    /// PMU_CPU_SW_STALL on the chips with two cores
    pub stall: u32,
    pub lp_timer: u32, pub gpio: u32, pub ext1: u32, pub uart: [u32; 2], pub wifi: u32,
}
pub const PMU_C6: PmuLayout = PmuLayout { dig_power: 0x68, deep: 1 << 30, cpus: 0, cntl0: 0x120, status0: 0x140, int_raw: 0x15c, reject_en: (0x124, 1 << 31), stall: u32::MAX,
    lp_timer: 1 << 4, gpio: 1 << 2, ext1: 1 << 1, uart: [1 << 6, 1 << 7], wifi: 1 << 3 | 1 << 5 };
pub const PMU_C5: PmuLayout = PmuLayout { cntl0: 0x124, status0: 0x144, int_raw: 0x160, reject_en: (0x128, 1 << 31), ..PMU_C6 };
pub const PMU_P4: PmuLayout = PmuLayout { dig_power: 0x68, deep: 1 << 23, cpus: 1 << 31, cntl0: 0x120, status0: 0x144, int_raw: 0x164, reject_en: (0x124, 1 << 31), stall: 0x200,
    lp_timer: 1 << 13, gpio: 1 << 2, ext1: 1 << 12, uart: [1 << 8, 1 << 7], wifi: 0 };
pub const PMU_S31: PmuLayout = PmuLayout { dig_power: 0x80, deep: 1 << 21, cpus: 1 << 29 | 1 << 31, cntl0: 0x150, status0: 0x170, int_raw: 0x18c, reject_en: (0x150, 1 << 30), stall: 0x1ec,
    wifi: 1 << 22 | 1 << 23, ..PMU_P4 };

const SLEEP_REJECT_INT: u32 = 1 << 30;
const SOC_WAKEUP_INT: u32 = 1 << 31;

#[derive(emu_snap::Snap)]
pub struct Pmu {
    ram: RegRam,
    pub layout: PmuLayout,
    /// SLEEP_REQ came and the SoC has not looked at the wake-up sources yet
    requested: bool,
    pub asleep: bool,
    int_raw: u32,
    wakeup_cause: u32,
    reject_cause: u32,
    /// a light sleep that powered the TOP domain down has ended, and the CPUs with it (the chips
    /// with two cores; the others go on, see above): the SoC takes it and starts them from the ROM
    pub cpus_lost: bool,
}

impl Pmu {
    pub fn new(layout: PmuLayout) -> Self { Pmu { ram: RegRam::new(), layout, requested: false, asleep: false, int_raw: 0, wakeup_cause: 0, reject_cause: 0, cpus_lost: false } }
    /// The reset of the digital core: awake, and no core stalled (a guess for the case of a core
    /// that stalled core 0 and restarted the chip, which must boot).
    pub fn digital_reset(&mut self) { self.asleep = false; self.requested = false; if self.layout.stall != u32::MAX { self.ram.write(self.layout.stall, 0); } }
    /// The sources a sleep would wake up by.
    pub fn enabled(&self) -> u32 { self.ram.read(self.layout.cntl0 + 8) }
    /// A register the SoC looks at itself.
    pub fn reg(&self, off: u32) -> u32 { self.ram.read(off) }
    pub fn requested(&self) -> bool { self.requested }
    /// The chip sleeps or is about to: the SoC is to call `step`.
    pub fn busy(&self) -> bool { self.requested || self.asleep }
    /// Take a sleep request, or a wake-up, with the sources that are active now (bits as in
    /// WAKEUP_ENA). True when a deep sleep ended: the chip resets with cause DEEPSLEEP.
    pub fn step(&mut self, active: u32) -> bool {
        let l = self.layout;
        if std::mem::take(&mut self.requested) {
            let rejects = if self.ram.read(l.reject_en.0) & l.reject_en.1 != 0 { self.ram.read(l.cntl0 + 4) & 0x7fff_ffff } else { 0 };
            if active & rejects != 0 {
                self.reject_cause = active & rejects;
                self.int_raw |= SLEEP_REJECT_INT;
                return false;
            }
            self.asleep = true;
        }
        let woken = active & self.enabled();
        if !self.asleep || woken == 0 { return false; }
        self.asleep = false;
        self.wakeup_cause = woken;
        self.int_raw |= SOC_WAKEUP_INT;
        let down = self.ram.read(l.dig_power);
        self.cpus_lost = down & l.deep == 0 && down & l.cpus != 0;
        down & l.deep != 0
    }
}

impl Device for Pmu {
    fn read(&mut self, off: u32) -> u32 {
        let l = self.layout;
        match off {
            o if o == l.status0 => self.wakeup_cause,
            o if o == l.status0 + 4 => self.reject_cause,
            o if o == l.int_raw => self.int_raw,
            o if o == l.int_raw + 4 => self.int_raw & self.ram.read(l.int_raw + 8),
            o if o == l.int_raw + 8 || o == l.dig_power || o == l.stall || (l.cntl0..=l.cntl0 + 8).contains(&o) => self.ram.read(o),
            _ => self.ram.fallback_read(off),
        }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        let l = self.layout;
        match off {
            o if o == l.cntl0 => { self.requested |= v & (1 << 31) != 0; self.ram.write(o, v & !(1 << 31)); }
            o if o == l.cntl0 + 0x10 && v & (1 << 31) != 0 => { self.reject_cause = 0; self.ram.fallback_write(o, v & !(1 << 31)); }   // CNTL4.SLP_REJECT_CAUSE_CLR
            o if o == l.int_raw + 0xc => self.int_raw &= !v,
            o if o == l.int_raw || o == l.int_raw + 4 || o == l.status0 || o == l.status0 + 4 => {}
            o if o == l.int_raw + 8 || o == l.dig_power || o == l.stall || (l.cntl0..=l.cntl0 + 8).contains(&o) => self.ram.write(o, v),
            _ => self.ram.fallback_write(off, v),
        }
        WriteEffect::NONE
    }
    fn irq_sources(&self) -> u64 { (self.int_raw & self.ram.read(self.layout.int_raw + 8) != 0) as u64 }
}

/// A pad that wakes the chip: GPIO_PINn's WAKEUP_ENABLE (bit 10) with a level interrupt type (4 low,
/// 5 high) the pad's level matches.
pub fn gpio_wakes(g: &Gpio) -> bool {
    g.pin.iter().enumerate().any(|(n, &c)| c & (1 << 10) != 0 && matches!((c >> 7) & 7, 4 | 5) && (c >> 7 & 1 != 0) == (g.input >> n & 1 != 0))
}

/// The LP timer's two alarms, over the counter its SoC keeps: TAR0/TAR1 (0x00..0x0c, the 48-bit
/// target armed by TAR_EN, bit 31 of the high word), the HP interrupt of the first (INT 0x28..0x34
/// bit 31, SOC_WAKEUP) and the LP interrupt of the second (LP_INT 0x38..0x44 bit 31).
#[derive(Default, emu_snap::Snap)]
pub struct LpAlarms { target: [u64; 2], armed: [bool; 2], raw: [u32; 2], ena: [u32; 2] }
impl LpAlarms {
    pub fn read(&self, off: u32) -> Option<u32> {
        let i = (off >> 3) as usize & 1;
        Some(match off {
            0x00 | 0x08 => self.target[i] as u32,
            0x04 | 0x0c => (self.target[i] >> 32) as u32,
            0x28..=0x44 => { let (i, r) = (((off - 0x28) / 0x10) as usize, (off - 0x28) % 0x10); match r { 0 => self.raw[i], 4 => self.raw[i] & self.ena[i], 8 => self.ena[i], _ => 0 } }
            _ => return None,
        })
    }
    /// True if `off` is one of its registers; `now` is the counter.
    pub fn write(&mut self, off: u32, v: u32, now: u64) -> bool {
        let i = (off >> 3) as usize & 1;
        match off {
            0x00 | 0x08 => self.target[i] = self.target[i] & !0xffff_ffff | v as u64,
            0x04 | 0x0c => { self.target[i] = self.target[i] & 0xffff_ffff | (v as u64 & 0xffff) << 32; if v & (1 << 31) != 0 { self.armed[i] = true; self.tick(now); } }
            0x28..=0x44 => { let (i, r) = (((off - 0x28) / 0x10) as usize, (off - 0x28) % 0x10); match r { 8 => self.ena[i] = v, 0xc => self.raw[i] &= !v, _ => {} } }
            _ => return false,
        }
        true
    }
    /// The counter reached `now`: an alarm fires once per arming.
    pub fn tick(&mut self, now: u64) {
        for i in 0..2 { if self.armed[i] && now >= self.target[i] { self.armed[i] = false; self.raw[i] |= 1 << 31; } }
    }
    pub fn ticks_until(&self, now: u64) -> Option<u64> { (0..2).filter(|&i| self.armed[i]).map(|i| self.target[i].saturating_sub(now).max(1)).min() }
    /// The first alarm fired and is not cleared: the wake-up source LP_TIMER.
    pub fn fired(&self) -> bool { self.raw[0] >> 31 != 0 }
    pub fn irq(&self) -> bool { self.raw[0] & self.ena[0] != 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `pmu_sleep_start` on the C6: a timer wake-up from light sleep, then a rejected one.
    #[test]
    fn a_sleep_ends_with_its_cause_and_a_pending_reject_source_refuses_it() {
        let mut p = Pmu::new(PMU_C6);
        p.write(0x128, PMU_C6.lp_timer | PMU_C6.gpio);      // WAKEUP_ENA
        p.write(0x124, 1 << 31 | PMU_C6.gpio);              // REJECT_EN, REJECT_ENA
        p.write(0x120, 1 << 31);
        assert!(!p.step(0) && p.asleep);
        assert_eq!(p.read(0x15c), 0);
        assert!(!p.step(PMU_C6.lp_timer) && !p.asleep);
        assert_eq!((p.read(0x15c), p.read(0x140)), (1 << 31, PMU_C6.lp_timer));
        p.write(0x168, 3 << 30);                            // INT_CLR
        p.write(0x120, 1 << 31);
        assert!(!p.step(PMU_C6.gpio) && !p.asleep);
        assert_eq!((p.read(0x15c), p.read(0x144)), (1 << 30, PMU_C6.gpio));
    }

    #[test]
    fn a_sleep_without_memory_ends_in_a_reset() {
        let mut p = Pmu::new(PMU_P4);
        p.write(0x68, 1 << 23);
        p.write(0x128, PMU_P4.lp_timer);
        p.write(0x120, 1 << 31);
        assert!(!p.step(0));
        assert!(p.step(PMU_P4.lp_timer));
    }

    #[test]
    fn the_lp_timer_fires_once_at_its_target() {
        let mut a = LpAlarms::default();
        a.write(0x00, 100, 10);
        a.write(0x04, 1 << 31, 10);
        assert_eq!(a.ticks_until(10), Some(90));
        a.tick(99);
        assert!(!a.fired());
        a.tick(100);
        assert!(a.fired() && a.ticks_until(100).is_none());
        a.write(0x34, 1 << 31, 100);
        a.tick(200);
        assert!(!a.fired());
    }
}
