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
#[derive(emu_snap::Snap)]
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

/// The modem's low-power timer at 0x600AD000 (`DR_REG_MODEM_PWR0_BASE`): the C6's model, with its arm
/// register at `+0x3C` as this controller writes it (`esp32c6::modem_lp_timer`).
pub use esp32c6::modem_lp_timer::ModemLpTimer;
