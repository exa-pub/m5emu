//! The modem's low-power timer, which the BLE controller uses as its sleep clock: a 24-bit count
//! at the Bluetooth LP clock, which ESP-IDF takes from the main crystal divided down to 100 kHz
//! when the controller says "Using main XTAL as clock source" (`esp_bt_rtc_slow_clk_select`,
//! `s_bt_lpclk_freq` in `bt/controller/esp32c5/bt.c` and `esp32c6/bt.c`). There is no register
//! documentation for this block; the layout was read off the controllers' own code:
//!
//! - on the C5 (`DR_REG_MODEM_PWR0_BASE`, 0x600AD000), in the Wireless-Tag WTP4C5MP07S's ESP-Hosted
//!   slave (ESP-IDF v5.5-beta1, BLE controller 35fe65f): the arm register at `+0x3C` (arm at
//!   0x40803bd8, spin at 0x40803c40);
//! - on the C6 (0x600AE000, between `MODEM_SYSCON` and `MODEM_LPCON`), in an ESP-Hosted 1.4.7
//!   slave built with ESP-IDF v5.5 (BLE controller 35fe65f, `CONFIG_BT_LE_SLEEP_ENABLE`): the arm
//!   register at `+0x40` (`r_ble_lll_rfmgmt_enable` 0x40803660, `r_ble_lll_rfmgmt_disable`
//!   0x40803b26 and 0x40803bc0, spins at 0x4080371c, 0x40803bb0 and 0x40803c6c), the rest as on
//!   the C5 (`r_hal_timer_task_start` writes 1 to `+0x00`, `r_ble_lll_rfmgmt_set_closest_tick`
//!   reads the count at `+0x44` and the target at `+0x58`).
//!
//! Registers:
//!
//! - `+0x00` bit 0 enables the count; the count reads at `+0x44` (with an overflow flag at `+0x28`
//!   that this model never raises).
//! - arm bit 0 asks for the next LP clock edge, which `+0x2C` reports (non-zero) until software
//!   clears it: the controller lines its microsecond clock up with the LP clock this way.
//! - `+0x58` holds a target; arm bit 16 arms it, and `+0x1C` reports (non-zero) once the count has
//!   reached it, until software clears it (sleep entry and exit).
//!
//! **Guesses**: the meaning of each bit beyond what the code waits for, and that an armed edge or
//! target is reported at the first LP tick after it was armed. Nothing here raises an interrupt
//! (the controllers poll), so the bus needs no deadline from it: a read sees the time delivered
//! before it.
use emu_core::ClockDomain;
use esp_periph::{Device, RegRam, WriteEffect};

pub const LP_ENABLE: u32 = 0x00;
pub const LP_TARGET_EVENT: u32 = 0x1c;
pub const LP_EDGE_EVENT: u32 = 0x2c;
pub const LP_COUNT: u32 = 0x44;
pub const LP_TARGET: u32 = 0x58;
/// The arm register of the C5's block.
pub const ARM_C5: u32 = 0x3c;
/// The arm register of the C6's block.
pub const ARM_C6: u32 = 0x40;

#[derive(emu_snap::Snap)]
pub struct ModemLpTimer { ram: RegRam, arm: u32, ticks: u64, ticks_per_lp: u64, count: u32, edge_armed: bool, target_armed: bool }

impl ModemLpTimer {
    /// `ticks_per_lp`: ticks of the systimer clock domain per LP clock period; `arm`: the offset of
    /// the arm register (`ARM_C5`, `ARM_C6`).
    pub fn new(ticks_per_lp: u64, arm: u32) -> Self {
        ModemLpTimer { ram: RegRam::new(), arm, ticks: 0, ticks_per_lp: ticks_per_lp.max(1), count: 0, edge_armed: false, target_armed: false }
    }
    /// A register the counter, its events or its arm register use.
    fn modelled(&self, off: u32) -> bool { matches!(off, LP_ENABLE | LP_TARGET_EVENT | LP_EDGE_EVENT | LP_COUNT | LP_TARGET) || off == self.arm }
    fn lp_tick(&mut self) {
        if self.ram.read(LP_ENABLE) & 1 != 0 { self.count = (self.count + 1) & 0xff_ffff; }
        if std::mem::take(&mut self.edge_armed) { self.ram.write(LP_EDGE_EVENT, 1); }
        if self.target_armed && self.count.wrapping_sub(self.ram.read(LP_TARGET)) & 0x80_0000 == 0 {
            self.target_armed = false;
            self.ram.write(LP_TARGET_EVENT, 1);
        }
    }
}

impl Device for ModemLpTimer {
    fn read(&mut self, off: u32) -> u32 { if off == LP_COUNT { self.count } else if self.modelled(off) { self.ram.read(off) } else { self.ram.fallback_read(off) } }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        if off == self.arm {
            if v & 1 != 0 { self.edge_armed = true; }
            if v & 1 << 16 != 0 { self.target_armed = true; }
        }
        if self.modelled(off) { self.ram.write(off, v) } else { self.ram.fallback_write(off, v) }
        WriteEffect::NONE
    }
    fn clock(&self) -> Option<ClockDomain> { Some(ClockDomain::Systimer) }
    fn tick(&mut self, ticks: u64) {
        let before = self.ticks / self.ticks_per_lp;
        self.ticks += ticks;
        for _ in before..self.ticks / self.ticks_per_lp { self.lp_tick(); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn an_armed_edge_and_target_are_reported_at_the_next_lp_ticks() {
        for arm in [ARM_C5, ARM_C6] {
            let mut t = ModemLpTimer::new(160, arm);
            t.write(LP_ENABLE, 1);
            t.write(arm, 1);
            assert_eq!(t.read(LP_EDGE_EVENT), 0);
            t.tick(160);
            assert_eq!((t.read(LP_EDGE_EVENT), t.read(LP_COUNT)), (1, 1));
            t.write(LP_EDGE_EVENT, 0);
            t.write(LP_TARGET, 4);
            t.write(arm, 1 << 16);
            t.tick(160 * 2);
            assert_eq!(t.read(LP_TARGET_EVENT), 0);
            t.tick(160);
            assert_eq!(t.read(LP_TARGET_EVENT), 1);
            assert_eq!(t.read(LP_EDGE_EVENT), 0, "not re-armed");
        }
    }
    #[test]
    fn the_other_chips_arm_register_arms_nothing() {
        let mut t = ModemLpTimer::new(160, ARM_C6);
        t.write(ARM_C5, 1 << 16 | 1);
        t.tick(160 * 4);
        assert_eq!((t.read(LP_EDGE_EVENT), t.read(LP_TARGET_EVENT)), (0, 0));
    }
}
