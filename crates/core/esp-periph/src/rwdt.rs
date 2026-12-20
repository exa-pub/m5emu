//! The RTC watchdog (RWDT) of every chip: the same block in the ESP32's and S3's RTC_CNTL
//! (WDTCONFIG0 at 0x8c / 0x98, the C3 at 0x90) and in the LP_WDT of the C6, C5, P4 and S31
//! (0x00). Registers relative to CONFIG0: CONFIG0 (EN [31], the four stages' actions [30:28],
//! [27:25], [24:22], [21:19]), CONFIG1..4 (the stages' timeouts in RTC slow-clock ticks), FEED
//! (+0x14, [31]), WPROTECT (+0x18: writes take effect while it holds 0x50D8_3AA1). Layout and
//! reset values from the SVDs in `crates/soc/*/src/regspec.txt` (ESP32 RTC_CNTL.WDTCONFIG0..
//! WDTWPROTECT, C6/C5/P4/S31 LP_WDT.CONFIG0..WPROTECT); the actions as ESP-IDF's
//! `wdt_hal`/`rwdt_ll.h` program them: 1 interrupt, 2 CPU reset, 3 system reset, 4 RTC reset.
//!
//! Not modelled: the flash-boot mode (FLASHBOOT_MOD_EN, which runs the watchdog from reset until
//! the bootloader turns it off), the reset pulse lengths, the stage-4 pause (`PAUSE_EN` on the S31)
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
}

impl Rwdt {
    /// A watchdog with the chip's reset values of CONFIG0..4 and WPROTECT.
    pub fn new(config: [u32; 5], wprotect: u32) -> Self { Rwdt { config, wprotect, count: 0, stage: 0, int_raw: false } }
    fn unlocked(&self) -> bool { self.wprotect == WDT_KEY }
    fn enabled(&self) -> bool { self.config[0] & (1 << 31) != 0 }
    fn action(&self, stage: usize) -> u32 { (self.config[0] >> (28 - 3 * stage as u32)) & 7 }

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
                if rel == 0 && (v ^ self.config[0]) & (1 << 31) != 0 { self.feed(); }
                self.config[(rel / 4) as usize] = v;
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
        if self.action(stage) != 0 { return Some(u64::from(self.config[1 + stage]).saturating_sub(self.count)); }
        // a disabled stage is skipped at the next tick; with no stage enabled nothing happens
        (1..4).any(|k| self.action((stage + k) % 4) != 0).then_some(0)
    }

    /// Advance by RTC slow-clock ticks: the reset cause when a stage resets the chip.
    pub fn tick(&mut self, ticks: u64) -> Option<u32> {
        if !self.enabled() { return None; }
        self.count += ticks;
        let mut reset = None;
        let mut skipped = 0;
        while self.stage < 4 && skipped < 4 {
            let action = self.action(self.stage);
            if action == 0 { self.stage += 1; skipped += 1; continue; }   // stage disabled: skip
            let timeout = u64::from(self.config[1 + self.stage]);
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
}
