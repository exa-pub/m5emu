//! The timer groups' watchdog (MWDT), the same block in every chip's TIMG at 0x48: WDTCONFIG0
//! (EN [31], the four stages' actions [30:29], [28:27], [26:25], [24:23]: 0 off, 1 interrupt,
//! 2 CPU reset, 3 system reset), WDTCONFIG1 (the prescaler [31:16]), WDTCONFIG2..5 (the stages'
//! timeouts in prescaled ticks), WDTFEED (0x60, any write) and WDTWPROTECT (0x64: writes take
//! effect while it holds 0x50D8_3AA1). Layout and reset values from the SVDs
//! (`crates/soc/*/src/regspec.txt`, TIMG0.WDTCONFIG0..WDTWPROTECT); the actions as ESP-IDF's
//! `mwdt_ll.h` programs them. The prescaled clock is the source ESP-IDF selects by default
//! divided by the prescaler: the APB clock on the ESP32 and S3, the crystal on the C3, C5, C6,
//! P4 and S31 (`MWDT_CLK_SRC_DEFAULT` in each chip's `soc/clk_tree_defs.h` at ESP-IDF `2ef4b3a9`).
//! The group receives APB-domain ticks; `ratio` turns them into source ticks, and follows the
//! clock-select registers through `TimerGroup::set_wdt_clock`.
//!
//! Not modelled: the flash-boot mode (FLASHBOOT_MOD_EN, which runs TIMG0's watchdog from reset
//! until the bootloader turns it off), CONF_UPDATE_EN (C3 and later: the configuration applies at once) and the reset
//! pulse lengths.
use crate::rwdt::WDT_KEY;

/// Reset causes of the timer groups' watchdogs, as the ROM prints them.
pub const RST_TG0WDT_SYS: u32 = 7;
pub const RST_TG1WDT_SYS: u32 = 8;
pub const RST_TG0WDT_CPU: u32 = 11;
pub const RST_TG1WDT_CPU: u32 = 17;

/// The reset cause of timer group `group`'s watchdog resetting the system or the CPU.
pub fn reset_cause(group: usize, system: bool) -> u32 {
    match (group, system) { (0, true) => RST_TG0WDT_SYS, (_, true) => RST_TG1WDT_SYS, (0, false) => RST_TG0WDT_CPU, _ => RST_TG1WDT_CPU }
}

#[derive(Clone, emu_snap::Snap)]
pub struct Mwdt {
    /// WDTCONFIG0..5
    pub config: [u32; 6],
    pub wprotect: u32,
    /// prescaled ticks counted in the current stage, and source ticks towards the next one
    count: u64,
    prescale_acc: u64,
    /// source clock ticks per APB-domain tick, as a fraction, and the remainder of the conversion
    ratio: (u64, u64),
    frac: u64,
    stage: usize,
    /// a stage with the interrupt action timed out
    pub int_raw: bool,
}

impl Default for Mwdt { fn default() -> Self { Self::new() } }

impl Mwdt {
    /// The reset values every chip's SVD gives.
    pub fn new() -> Self { Self::with_ratio(1, 1) }
    /// A watchdog whose source clock runs `num`/`den` times as fast as the APB-domain ticks it gets.
    pub fn with_ratio(num: u64, den: u64) -> Self {
        Mwdt { config: [0x0004_c000, 0x0001_0000, 0x018c_ba80, 0x07ff_ffff, 0x000f_ffff, 0x000f_ffff], wprotect: WDT_KEY, count: 0, prescale_acc: 0, ratio: (num, den), frac: 0, stage: 0, int_raw: false }
    }
    /// Change the source clock; `num` 0 stops it.
    pub fn set_ratio(&mut self, num: u64, den: u64) { if self.ratio != (num, den) { self.ratio = (num, den); self.frac = 0; } }
    fn unlocked(&self) -> bool { self.wprotect == WDT_KEY }
    fn enabled(&self) -> bool { self.config[0] & (1 << 31) != 0 }
    fn action(&self, stage: usize) -> u32 { (self.config[0] >> (29 - 2 * stage as u32)) & 3 }
    fn prescaler(&self) -> u64 { u64::from(self.config[1] >> 16).max(1) }
    pub fn feed(&mut self) { self.count = 0; self.stage = 0; }

    /// The register at `rel` (from WDTCONFIG0), if it is one of the watchdog's.
    pub fn read(&self, rel: u32) -> Option<u32> {
        Some(match rel {
            0x00..=0x14 => self.config[(rel / 4) as usize],
            0x18 => 0,
            0x1c => self.wprotect,
            _ => return None,
        })
    }
    /// Write the register at `rel`; false if it is not one of the watchdog's.
    pub fn write(&mut self, rel: u32, v: u32) -> bool {
        match rel {
            0x00..=0x14 if self.unlocked() => {
                if rel == 0 && (v ^ self.config[0]) & (1 << 31) != 0 { self.feed(); }
                self.config[(rel / 4) as usize] = v;
            }
            0x00..=0x14 => {}
            0x18 => if self.unlocked() { self.feed(); },
            0x1c => self.wprotect = v,
            _ => return false,
        }
        true
    }

    /// APB ticks until `tick` acts, while the watchdog runs.
    pub fn apb_ticks_until(&self) -> Option<u64> {
        if !self.enabled() || self.ratio.0 == 0 { return None; }
        let stage = self.stage % 4;
        if self.action(stage) == 0 { return (1..4).any(|k| self.action((stage + k) % 4) != 0).then_some(0); }
        let left = u64::from(self.config[2 + stage]).saturating_sub(self.count);
        let source = left.saturating_mul(self.prescaler()).saturating_sub(self.prescale_acc);
        let (num, den) = self.ratio;
        Some(source.saturating_mul(den).saturating_sub(self.frac).div_ceil(num))
    }

    /// Advance by APB ticks: `Some(true)` for a system reset, `Some(false)` for a CPU reset.
    pub fn tick(&mut self, apb: u64) -> Option<bool> {
        if !self.enabled() { return None; }
        let div = self.prescaler();
        let (num, den) = self.ratio;
        self.frac += apb * num;
        self.prescale_acc += self.frac / den;
        self.frac %= den;
        self.count += self.prescale_acc / div;
        self.prescale_acc %= div;
        let mut skipped = 0;
        while self.stage < 4 && skipped < 4 {
            let action = self.action(self.stage);
            if action == 0 { self.stage += 1; skipped += 1; continue; }
            let timeout = u64::from(self.config[2 + self.stage]);
            if self.count < timeout { break; }
            self.count -= timeout;
            self.stage += 1;
            skipped = 0;
            match action {
                1 => self.int_raw = true,
                2 => { self.stage %= 4; return Some(false); }
                3 => { self.stage %= 4; return Some(true); }
                _ => {}
            }
            if self.stage >= 4 { self.stage = 0; }
        }
        if self.stage >= 4 { self.stage = 0; }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn armed(stages: [u32; 4], timeouts: [u32; 4], prescale: u32) -> Mwdt {
        let mut w = Mwdt::new();
        let actions = stages.iter().enumerate().fold(0, |a, (i, &s)| a | s << (29 - 2 * i));
        w.write(0x04, prescale << 16);
        for (i, &t) in timeouts.iter().enumerate() { w.write(0x08 + 4 * i as u32, t); }
        w.write(0x00, (1 << 31) | actions);
        w
    }

    #[test]
    fn an_interrupt_then_a_system_reset() {
        // ESP-IDF's interrupt watchdog: stage 0 interrupts, stage 1 resets the system
        let mut w = armed([1, 3, 0, 0], [300, 100, 0, 0], 40);
        assert_eq!(w.apb_ticks_until(), Some(300 * 40));
        assert_eq!(w.tick(300 * 40 - 1), None);
        assert!(!w.int_raw);
        assert_eq!(w.tick(1), None);
        assert!(w.int_raw);
        assert_eq!(w.apb_ticks_until(), Some(100 * 40));
        assert_eq!(w.tick(100 * 40), Some(true));
    }

    #[test]
    fn a_feed_restarts_stage_zero_and_the_key_guards_it() {
        let mut w = armed([2, 0, 0, 0], [10, 0, 0, 0], 1);
        w.tick(9);
        w.write(0x18, 1);
        assert_eq!(w.tick(9), None);
        w.write(0x1c, 0);                         // locked: the feed is ignored
        w.write(0x18, 1);
        assert_eq!(w.tick(1), Some(false));
    }

    #[test]
    fn a_crystal_clocked_watchdog_counts_at_half_the_apb_rate() {
        let mut w = Mwdt::with_ratio(40, 80);
        let actions = 3 << 29;
        w.write(0x04, 20_000 << 16);              // ESP-IDF's 500 us tick from a 40 MHz crystal
        w.write(0x08, 10);
        w.write(0x00, (1 << 31) | actions);
        assert_eq!(w.apb_ticks_until(), Some(10 * 20_000 * 2));
        assert_eq!(w.tick(10 * 20_000 * 2 - 1), None);
        assert_eq!(w.apb_ticks_until(), Some(1));
        assert_eq!(w.tick(1), Some(true));
    }

    #[test]
    fn disabled_it_has_no_deadline() {
        let w = Mwdt::new();
        assert_eq!(w.apb_ticks_until(), None);
    }
}
