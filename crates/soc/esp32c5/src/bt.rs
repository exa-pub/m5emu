//! The Bluetooth LE baseband's control block in the modem (0x600A1000..0x600A1FFF), as far as the
//! closed BLE controller (`libble_app.a` and the `r_ble_*` code of the mask ROM) waits on it
//! while the controller initialises. There is no register documentation for this block (ESP-IDF's
//! `soc/esp32c5` headers stop at `DR_REG_MODEM0_BASE`); everything here was read off the
//! controller's own code in the Wireless-Tag WTP4C5MP07S's ESP-Hosted slave (ESP-IDF
//! v5.5-beta1, BLE controller commit 35fe65f):
//!
//! - **The controller's clock.** To read the time the controller sets bit 27 of `+0x928`, spins
//!   until the hardware clears it, and reads the latched count from `+0x924` (loops at
//!   0x40803324, 0x40803a78 and 24 more places). The count is taken to be microseconds since the
//!   block was clocked: the controller schedules with it in microseconds. **Guess**: the unit,
//!   and that the latch is immediate.
//! - **Busy flags.** `+0x90C` bit 30 is spun on until clear before the controller reads its
//!   descriptor pointers at `+0x900`/`+0x904` (loops at 0x40803fd6, 0x4080456e, 0x40804658).
//!   Nothing here moves descriptors, so it is never busy.
//! - `+0x938` and `+0xB04` are read twice until both reads agree: counters that the model holds
//!   still (they read as written).
//!
//! Everything else reads back as written. No packet goes on the air: the controller initialises
//! and answers the host's HCI commands that need no radio; advertising, scanning and connections
//! need the baseband's event scheduler, which is not modelled.
use emu_core::ClockDomain;
use esp_periph::{Device, RegRam, WriteEffect};

const CLOCK_CTRL: u32 = 0x928;
const CLOCK_LATCH: u32 = 1 << 27;
const CLOCK_VALUE: u32 = 0x924;
const DESC_CTRL: u32 = 0x90c;
const DESC_BUSY: u32 = 1 << 30;

/// The ticks this block is clocked with per microsecond: the systimer domain of the chip.
pub struct BleBaseband { ram: RegRam, ticks: u64, ticks_per_us: u64 }

impl BleBaseband {
    /// `ticks_per_us`: how many ticks of the systimer clock domain make a microsecond.
    pub fn new(ticks_per_us: u64) -> Self { BleBaseband { ram: RegRam::new(), ticks: 0, ticks_per_us: ticks_per_us.max(1) } }
    fn now_us(&self) -> u32 { (self.ticks / self.ticks_per_us) as u32 }
}

impl Device for BleBaseband {
    fn read(&mut self, off: u32) -> u32 {
        let v = self.ram.read(off);
        match off {
            CLOCK_CTRL => v & !CLOCK_LATCH,
            DESC_CTRL => v & !DESC_BUSY,
            _ => v,
        }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        if off == CLOCK_CTRL && v & CLOCK_LATCH != 0 { let now = self.now_us(); self.ram.write(CLOCK_VALUE, now); }
        self.ram.write(off, v);
        WriteEffect::NONE
    }
    fn clock(&self) -> Option<ClockDomain> { Some(ClockDomain::Systimer) }
    fn tick(&mut self, ticks: u64) { self.ticks += ticks; }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_clock_latches_microseconds_and_nothing_stays_busy() {
        let mut b = BleBaseband::new(16);
        b.tick(16 * 1234);
        b.write(CLOCK_CTRL, CLOCK_LATCH);
        assert_eq!(b.read(CLOCK_CTRL) & CLOCK_LATCH, 0, "the latch request clears");
        assert_eq!(b.read(CLOCK_VALUE), 1234);
        b.write(DESC_CTRL, DESC_BUSY | 5);
        assert_eq!(b.read(DESC_CTRL), 5);
    }
}

/// The modem's low-power timer (`DR_REG_MODEM_PWR0_BASE`, 0x600AD000..0x600AD7FF), which the BLE
/// controller uses as its sleep clock: a 24-bit count at the Bluetooth LP clock, which ESP-IDF
/// takes from the main crystal divided down to 100 kHz on this image ("Using main XTAL as clock
/// source", `esp_bt_rtc_slow_clk_select`, `s_bt_lpclk_freq` = 100000 in `bt/controller/esp32c5/bt.c`).
/// Read off the controller's code (same image as `BleBaseband`):
///
/// - `+0x00` bit 0 enables the count; the count reads at `+0x44` (the HAL timer reads it at
///   0x4080641e, with an overflow flag at `+0x28` that this model never raises).
/// - `+0x3C` bit 0 asks for the next LP clock edge, which `+0x2C` reports (non-zero) until
///   software clears it: the controller lines its microsecond clock up with the LP clock this
///   way (arm at 0x40803bd8, spin at 0x40803c40).
/// - `+0x58` holds a target; `+0x3C` bit 16 arms it, and `+0x1C` reports (non-zero) once the count
///   has reached it, until software clears it (sleep entry, spin at 0x408037d4).
///
/// **Guesses**: the meaning of each bit beyond what the code waits for, and that an armed edge or
/// target is reported at the first LP tick after it was armed.
pub struct ModemLpTimer { ram: RegRam, ticks: u64, ticks_per_lp: u64, count: u32, edge_armed: bool, target_armed: bool }

const LP_ENABLE: u32 = 0x00;
const LP_TARGET_EVENT: u32 = 0x1c;
const LP_EDGE_EVENT: u32 = 0x2c;
const LP_ARM: u32 = 0x3c;
const LP_COUNT: u32 = 0x44;
const LP_TARGET: u32 = 0x58;

impl ModemLpTimer {
    /// `ticks_per_lp`: ticks of the systimer clock domain per LP clock period.
    pub fn new(ticks_per_lp: u64) -> Self { ModemLpTimer { ram: RegRam::new(), ticks: 0, ticks_per_lp: ticks_per_lp.max(1), count: 0, edge_armed: false, target_armed: false } }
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
    fn read(&mut self, off: u32) -> u32 { if off == LP_COUNT { self.count } else { self.ram.read(off) } }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        if off == LP_ARM {
            if v & 1 != 0 { self.edge_armed = true; }
            if v & 1 << 16 != 0 { self.target_armed = true; }
        }
        self.ram.write(off, v);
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
mod lp_tests {
    use super::*;
    #[test]
    fn an_armed_edge_and_target_are_reported_at_the_next_lp_ticks() {
        let mut t = ModemLpTimer::new(160);
        t.write(LP_ENABLE, 1);
        t.write(LP_ARM, 1);
        assert_eq!(t.read(LP_EDGE_EVENT), 0);
        t.tick(160);
        assert_eq!((t.read(LP_EDGE_EVENT), t.read(LP_COUNT)), (1, 1));
        t.write(LP_EDGE_EVENT, 0);
        t.write(LP_TARGET, 4);
        t.write(LP_ARM, 1 << 16);
        t.tick(160 * 2);
        assert_eq!(t.read(LP_TARGET_EVENT), 0);
        t.tick(160);
        assert_eq!(t.read(LP_TARGET_EVENT), 1);
        assert_eq!(t.read(LP_EDGE_EVENT), 0, "not re-armed");
    }
}
