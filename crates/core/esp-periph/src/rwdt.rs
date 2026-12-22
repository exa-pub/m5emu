//! The RTC watchdog (RWDT) of every chip: the same block in the ESP32's and S3's RTC_CNTL
//! (WDTCONFIG0 at 0x8c / 0x98, the C3 at 0x90) and in the LP_WDT of the C6, C5, P4 and S31
//! (0x00). Registers relative to CONFIG0: CONFIG0 (EN [31], the four stages' actions [30:28],
//! [27:25], [24:22], [21:19]), CONFIG1..4 (the stages' timeouts in RTC slow-clock ticks), FEED
//! (+0x14, [31]), WPROTECT (+0x18: writes take effect while it holds 0x50D8_3AA1). Layout and
//! reset values from the SVDs in `crates/soc/*/src/regspec.txt` (ESP32 RTC_CNTL.WDTCONFIG0..
//! WDTWPROTECT, C6/C5/P4/S31 LP_WDT.CONFIG0..WPROTECT); the actions as ESP-IDF's
//! `wdt_hal`/`rwdt_ll.h` program them: 1 interrupt, 2 CPU reset, 3 system reset, 4 RTC reset.
//!
//! From the S3 on (`Rwdt::new_boot`), stage 0 lasts twice its configured value times
//! 2^EFUSE_WDT_DELAY_SEL (0 on every chip here): "implicit multiplier applied to stage 0 timeout",
//! which `lpwdt_ll_config_stage` and `rwdt_ll_config_stage` divide by. On every chip FLASHBOOT_MOD_EN
//! (CONFIG0 bit 12, on the ESP32 bit 10, set at reset) runs the watchdog without EN: stage 0 alone, a system reset when it has no
//! action, until the bootloader clears it (the reset it does was seen by ESP-IDF's on-target test
//! `do_rtc_wdt`, `esp_system/test_apps`).
//!
//! Not modelled: the reset pulse lengths, the stage-4 pause (`PAUSE_EN` on the S31)
//! and the super watchdog (SWD).
use crate::rtc_cntl::{RST_RTCWDT_CPU, RST_RTCWDT_RTC, RST_RTCWDT_SYS};

/// The key that unlocks the watchdog's registers.
pub const WDT_KEY: u32 = 0x50D8_3AA1;

#[derive(Clone, emu_snap::Snap)]
pub struct Rwdt {
    /// CONFIG0..CONFIG4
    pub config: [u32; 5],
    pub wprotect: u32,
    /// slow ticks counted in the current stage
    count: u64,
    stage: usize,
    /// a stage with the interrupt action timed out (the chip's INT_RAW bit)
    pub int_raw: bool,
    /// CONFIG0's FLASHBOOT_MOD_EN (0: the watchdog of the tests has none), and whether stage 0 is doubled
    boot: u32, doubled: bool,
}

impl Rwdt {
    /// A watchdog with the chip's reset values of CONFIG0..4 and WPROTECT.
    pub fn new(config: [u32; 5], wprotect: u32) -> Self { Rwdt { config, wprotect, count: 0, stage: 0, int_raw: false, boot: 0, doubled: false } }
    /// The watchdog of the S3 and later chips.
    pub fn new_boot(config: [u32; 5], wprotect: u32) -> Self { Rwdt { boot: 1 << 12, doubled: true, ..Self::new(config, wprotect) } }
    /// The ESP32's watchdog.
    pub fn new_esp32(config: [u32; 5], wprotect: u32) -> Self { Rwdt { boot: 1 << 10, ..Self::new(config, wprotect) } }
    /// Leave the flash-boot mode, as the bootloader does before it starts the application.
    pub fn booted(&mut self) { self.config[0] &= !self.boot; }
    fn unlocked(&self) -> bool { self.wprotect == WDT_KEY }
    fn flash_boot(&self) -> bool { self.boot != 0 && self.config[0] & (self.boot | 1 << 31) == self.boot }
    fn enabled(&self) -> bool { self.config[0] & (1 << 31) != 0 || self.flash_boot() }
    fn action(&self, stage: usize) -> u32 {
        let a = (self.config[0] >> (28 - 3 * stage as u32)) & 7;
        match (self.flash_boot(), stage) { (false, _) => a, (true, 0) => if a == 0 { 4 } else { a }, _ => 0 }
    }
    fn timeout(&self, stage: usize) -> u64 { u64::from(self.config[1 + stage]) << (self.doubled && stage == 0) as u32 }

    /// The register at `rel` (from CONFIG0), if it is one of the watchdog's.
    pub fn read(&self, rel: u32) -> Option<u32> {
        Some(match rel {
            0x00..=0x10 => self.config[(rel / 4) as usize],
            0x14 => 0,
            0x18 => self.wprotect,
            _ => return None,
        })
    }
    /// Write the register at `rel`; false if it is not one of the watchdog's.
    pub fn write(&mut self, rel: u32, v: u32) -> bool {
        match rel {
            0x00..=0x10 if self.unlocked() => {
                // switching the watchdog on or off restarts it from stage 0
                let on = self.enabled();
                self.config[(rel / 4) as usize] = v;
                if self.enabled() != on { self.feed(); }
            }
            0x00..=0x10 => {}
            0x14 => if self.unlocked() && v & (1 << 31) != 0 { self.feed(); },
            0x18 => self.wprotect = v,
            _ => return false,
        }
        true
    }
    pub fn feed(&mut self) { self.count = 0; self.stage = 0; }

    /// Slow ticks until `tick` acts (a stage times out, or skips its disabled stages: 0), while
    /// the watchdog runs.
    pub fn ticks_until(&self) -> Option<u64> {
        if !self.enabled() { return None; }
        let stage = self.stage % 4;
        if self.action(stage) != 0 { return Some(self.timeout(stage).saturating_sub(self.count)); }
        // a disabled stage is skipped at the next tick; with no stage enabled nothing happens
        (1..4).any(|k| self.action((stage + k) % 4) != 0).then_some(0)
    }

    /// WDT_PAUSE_IN_SLP (CONFIG0 bit 9, set at reset): the watchdog stands still while the chip sleeps.
    pub fn tick_asleep(&mut self, ticks: u64) -> Option<u32> { if self.config[0] & (1 << 9) != 0 { None } else { self.tick(ticks) } }
    /// Advance by RTC slow-clock ticks: the reset cause when a stage resets the chip.
    pub fn tick(&mut self, ticks: u64) -> Option<u32> {
        if !self.enabled() { return None; }
        self.count += ticks;
        let mut reset = None;
        let mut skipped = 0;
        while self.stage < 4 && skipped < 4 {
            let action = self.action(self.stage);
            if action == 0 { self.stage += 1; skipped += 1; continue; }   // stage disabled: skip
            let timeout = self.timeout(self.stage);
            if self.count < timeout { break; }
            self.count -= timeout;
            self.stage += 1;
            skipped = 0;
            match action {
                1 => self.int_raw = true,
                2 => reset = Some(RST_RTCWDT_CPU),
                3 => reset = Some(RST_RTCWDT_SYS),
                4 => reset = Some(RST_RTCWDT_RTC),
                _ => {}
            }
            if reset.is_some() { break; }
            if self.stage >= 4 { self.stage = 0; }
        }
        if self.stage >= 4 { self.stage = 0; }
        reset
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const C6_RESET: [u32; 5] = [0x0001_3214, 0x0003_0d40, 0x0001_3880, 0xfff, 0xfff];

    fn armed(stage0: u32, timeout: u32) -> Rwdt {
        let mut w = Rwdt::new(C6_RESET, 0);
        w.write(0x18, WDT_KEY);
        w.write(0x04, timeout);
        w.write(0x00, (1 << 31) | (stage0 << 28));
        w
    }

    #[test]
    fn a_watchdog_without_stages_has_no_deadline() {
        let mut w = Rwdt::new(C6_RESET, WDT_KEY);
        w.write(0x00, 1 << 31);
        assert_eq!(w.ticks_until(), None);
        assert_eq!(w.tick(1 << 40), None);
    }

    #[test]
    fn locked_registers_ignore_writes() {
        let mut w = Rwdt::new(C6_RESET, 0);
        w.write(0x00, 1 << 31);
        assert_eq!(w.read(0), Some(0x0001_3214));
        assert_eq!(w.ticks_until(), None);
    }

    #[test]
    fn a_system_reset_stage_bites_after_its_timeout() {
        let mut w = armed(3, 1000);
        assert_eq!(w.ticks_until(), Some(1000));
        assert_eq!(w.tick(999), None);
        assert_eq!(w.tick(1), Some(RST_RTCWDT_SYS));
    }

    #[test]
    fn feeding_restarts_the_stage() {
        let mut w = armed(2, 1000);
        assert_eq!(w.tick(900), None);
        w.write(0x14, 1 << 31);
        assert_eq!(w.tick(900), None);
        assert_eq!(w.tick(100), Some(RST_RTCWDT_CPU));
        w.write(0x18, 0);                       // locked: the feed is ignored
        w.feed();
        w.write(0x14, 1 << 31);
        assert_eq!(w.tick(1000), Some(RST_RTCWDT_CPU));
    }

    #[test]
    fn an_interrupt_stage_moves_on_to_the_next() {
        let mut w = armed(1, 100);
        w.write(0x08, 50);
        w.write(0x00, (1 << 31) | (1 << 28) | (3 << 25));
        assert_eq!(w.tick(100), None);
        assert!(w.int_raw);
        assert_eq!(w.tick(50), Some(RST_RTCWDT_SYS));
    }

    /// `do_rtc_wdt` of ESP-IDF's `test_reset_reason.c`: stage 0 for 0.1 s and the flash-boot mode,
    /// without EN; and the mode the chip leaves reset in.
    #[test]
    fn the_flash_boot_mode_runs_stage_zero_for_twice_its_value() {
        let mut w = Rwdt::new_boot([0, 0, 0, 0, 0], WDT_KEY);
        w.write(0x04, 15_000 >> 1);
        w.write(0x00, 3 << 28 | 1 << 12);
        assert_eq!(w.ticks_until(), Some(15_000));
        assert_eq!(w.tick(14_999), None);
        assert_eq!(w.tick(1), Some(RST_RTCWDT_SYS));
        let mut w = Rwdt::new_boot(C6_RESET, 0);
        assert_eq!(w.tick(2 * 0x3_0d40), Some(RST_RTCWDT_RTC));
        let mut w = Rwdt::new_boot(C6_RESET, 0);
        w.booted();
        assert_eq!(w.ticks_until(), None);
    }
}
