//! The WiFi MAC's time: its TSF, and the interrupts the power manager sleeps by, the TBTT (when a
//! beacon is due) and the TSF timers. Without them a station that dozes never wakes for a beacon,
//! so it never learns from the TIM that the access point holds frames for it.
//!
//! Undocumented by Espressif; the registers are read off libpp's `tsf_hal_*`, `hal_set_sta_tbtt`,
//! `hal_get_sta_tsf`, `hal_pwr_interrupt_*` and `wDev_ProcessFiq` (ESP-IDF v5.5; v6.1 for the S31).
//! The block is the same on the S3 and the C3; the WiFi 6 chips have its registers elsewhere
//! ([`Layout`]). There are four of everything, one per interface:
//!
//! - the strobe register: bit n latches TSF n into the read registers, bit 4 + n loads it from the
//!   load registers, bit 8 + n loads TBTT n's start (its low 26 bits);
//! - TSF n's control (bit 31 TSF on, bit 26 TBTT on), its TBTT interval in TU (bits 15:0) and
//!   early time in µs (31:16);
//! - timer n: control (bit 31 on), target;
//! - interrupt enable, status and clear: one bit per TBTT, one per timer, the first of each the
//!   highest (`wDev_ProcessFiq` hands them to `wdev_process_tbtt` and `wdev_process_tsf_timer`).
//!
//! **Guesses**: the TBTT interrupt comes its early time before the TBTT (the power manager wakes the
//! radio for the beacon with it); the model keeps one TSF, which every TSF index reads and loads; a
//! timer compares its target with that TSF's low 32 bits and fires once per arming.

use crate::{Device, RegRam, WriteEffect};
use emu_core::ClockDomain;

/// Where a chip's MAC has the registers, as offsets in its block, and the interrupt bits of
/// interface 0's TBTT and timer (interface n's are n places lower).
#[derive(Debug)]
pub struct Layout {
    /// a free-running µs counter (`hal_now`)
    pub now: u32,
    pub strobe: u32, pub load: u32, pub latched: u32, pub tbtt_start: u32,
    /// control, interval and early time, a stride per interface
    pub control: u32, pub interval: u32, pub interface_stride: u32,
    /// control, then the target 4 bytes on, a stride of 8
    pub timer: u32,
    pub int_ena: u32, pub int_st: u32, pub int_clr: u32,
    pub tbtt_bit: u32, pub timer_bit: u32,
    /// MAC version 3 (`SOC_WIFI_MAC_VERSION_NUM`): TBTT starts and intervals are 26 bits of TU, the
    /// early time is in the control's bits 15:0
    pub v3: bool,
}

/// The ESP32-S3's and C3's block 0x6003_5000.
pub static S3: Layout = Layout { now: 0, strobe: 0x0c, load: 0x10, latched: 0x18, tbtt_start: 0x20, control: 0x28, interval: 0x30, interface_stride: 12,
                                 timer: 0x5c, int_ena: 0x110, int_st: 0x118, int_clr: 0x11c, tbtt_bit: 0x10, timer_bit: 0x100, v3: false };
/// The ESP32-C6's block 0x600A_D000.
pub static C6: Layout = Layout { now: 0, strobe: 0x14, load: 0x18, latched: 0x20, tbtt_start: 0x2c, control: 0x50, interval: 0x54, interface_stride: 8,
                                 timer: 0x74, int_ena: 0xa8, int_st: 0xb0, int_clr: 0xb4, tbtt_bit: 0x08, timer_bit: 0x80, v3: false };
/// The ESP32-C5's registers at 0x600A_D800.
pub static C5: Layout = Layout { now: 0, strobe: 0x14, load: 0x18, latched: 0x20, tbtt_start: 0x2c, control: 0x58, interval: 0x5c, interface_stride: 8,
                                 timer: 0x7c, int_ena: 0xb0, int_st: 0xb8, int_clr: 0xbc, tbtt_bit: 0x08, timer_bit: 0x80, v3: true };
/// The ESP32-S31's at 0x2010_D800: the C5's, the interrupt registers a word on.
pub static S31: Layout = Layout { now: 0, strobe: 0x14, load: 0x18, latched: 0x20, tbtt_start: 0x2c, control: 0x58, interval: 0x5c, interface_stride: 8,
                                  timer: 0x7c, int_ena: 0xb4, int_st: 0xbc, int_clr: 0xc0, tbtt_bit: 0x08, timer_bit: 0x80, v3: true };

const ON: u32 = 1 << 31;
const TBTT_ON: u32 = 1 << 26;

pub struct MacTime {
    layout: &'static Layout,
    pub ram: RegRam,
    /// the TSF against the chip's own µs, and its value when last latched
    pub tsf_offset: i64,
    latched: u64,
    /// the interrupt status
    pub events: u32,
    /// TSF value of each TBTT's next interrupt (None: no start loaded)
    tbtt_next: [Option<u64>; 4],
    /// a timer that fired stays quiet until it is armed again
    timer_fired: [bool; 4],
}
impl emu_snap::Snap for MacTime {
    fn snap(&mut self, s: &mut emu_snap::Snapper) {
        self.ram.snap(s); self.tsf_offset.snap(s); self.latched.snap(s); self.events.snap(s); self.tbtt_next.snap(s); self.timer_fired.snap(s);
    }
}

impl MacTime {
    pub fn new(layout: &'static Layout) -> Self { MacTime { layout, ram: RegRam::new(), tsf_offset: 0, latched: 0, events: 0, tbtt_next: [None; 4], timer_fired: [false; 4] } }
    pub fn irq(&self) -> bool { self.events != 0 }
    /// The station's TSF at the chip's `now_us`.
    pub fn tsf(&self, now_us: u64) -> u64 { (now_us as i64 + self.tsf_offset) as u64 }

    fn timer_of(&self, off: u32) -> Option<usize> { off.checked_sub(self.layout.timer).filter(|d| *d < 32).map(|d| (d / 8) as usize) }
    /// Registers that are kept as written and used.
    fn kept(&self, off: u32) -> bool {
        let l = self.layout;
        off == l.strobe || off == l.load || off == l.load + 4 || off == l.tbtt_start || off == l.int_ena || self.timer_of(off).is_some()
            || (0..4).any(|n| off == l.control + n * l.interface_stride || off == l.interval + n * l.interface_stride)
    }
    pub fn read(&mut self, off: u32, now_us: u64) -> u32 {
        let l = self.layout;
        if off == l.now { return now_us as u32; }
        if off == l.int_st { self.events }
        else if off == l.latched { self.latched as u32 }
        else if off == l.latched + 4 { (self.latched >> 32) as u32 }
        else if self.kept(off) { self.ram.read(off) }
        else { self.ram.fallback_read(off) }
    }
    pub fn write(&mut self, off: u32, v: u32, now_us: u64) {
        let l = self.layout;
        if off == l.int_clr { self.events &= !v; return; }
        if off == l.strobe {
            if v & 0xf != 0 { self.latched = self.tsf(now_us); }                      // latch (software clears the bit)
            if v & 0xf0 != 0 { let set = self.ram.read(l.load) as u64 | (self.ram.read(l.load + 4) as u64) << 32; self.tsf_offset = set as i64 - now_us as i64; }
            for n in 0..4 { if v & (0x100 << n) != 0 { self.load_tbtt(n, self.tsf(now_us)); } }
            // the load strobes clear themselves: software ORs into what it reads and never clears them
            // (`hal_set_sta_tbtt`, `tsf_hal_set_tbtt_start_time`), so a kept bit would load again
            self.ram.write(off, v & !0xff0);
            return;
        }
        if let Some(n) = self.timer_of(off) { self.timer_fired[n] = false; }
        if self.kept(off) { self.ram.write(off, v) } else { self.ram.fallback_write(off, v) }
    }
    /// Raise the enabled interrupts that are due at `now_us`.
    pub fn step(&mut self, now_us: u64) {
        let raised = self.due(self.tsf(now_us));
        self.events |= raised & self.ram.read(self.layout.int_ena);
    }

    /// TBTT n's interval and early time, µs.
    fn interval(&self, n: usize) -> (u64, u64) {
        let at = self.layout.interface_stride * n as u32;
        let r = self.ram.read(self.layout.interval + at);
        if self.layout.v3 { return ((r & 0x3ff_ffff) as u64 * 1024, (self.ram.read(self.layout.control + at) & 0xffff) as u64); }
        ((r & 0xffff) as u64 * 1024, (r >> 16) as u64)
    }
    fn tbtt_on(&self, n: usize) -> bool { self.ram.read(self.layout.control + self.layout.interface_stride * n as u32) & (ON | TBTT_ON) == ON | TBTT_ON }
    fn timer(&self, n: usize) -> (bool, u32) {
        let at = self.layout.timer + 8 * n as u32;
        (self.ram.read(at) & ON != 0 && !self.timer_fired[n], self.ram.read(at + 4))
    }
    /// TBTT n's start was loaded: its next interrupt is the first TBTT after `tsf` less the early time.
    fn load_tbtt(&mut self, n: usize, tsf: u64) {
        let (interval, early) = self.interval(n);
        if interval == 0 { self.tbtt_next[n] = None; return; }
        // the register holds the start's low 26 bits, of µs or TU: take the start nearest to the TSF
        let unit = if self.layout.v3 { 10 } else { 0 };
        let span = 1i64 << (26 + unit);
        let mut start = ((tsf as i64) & !(span - 1)) | ((self.ram.read(self.layout.tbtt_start) as i64 & 0x3ff_ffff) << unit);
        if start - tsf as i64 > span / 2 { start -= span; } else if (tsf as i64) - start > span / 2 { start += span; }
        let first = start - early as i64;
        let next = if first > tsf as i64 { first } else { first + ((tsf as i64 - first) / interval as i64 + 1) * interval as i64 };
        self.tbtt_next[n] = Some(next.max(0) as u64);
    }
    /// The interrupts due at `tsf` (status bits), advancing what fired.
    fn due(&mut self, tsf: u64) -> u32 {
        let mut bits = 0;
        for n in 0..4 {
            if let Some(t) = self.tbtt_next[n].filter(|t| *t <= tsf) {
                let (interval, _) = self.interval(n);
                if interval == 0 { self.tbtt_next[n] = None; continue; }
                self.tbtt_next[n] = Some(t + ((tsf - t) / interval + 1) * interval);
                if self.tbtt_on(n) { bits |= self.layout.tbtt_bit >> n; }
            }
            let (armed, target) = self.timer(n);
            if armed && (tsf as u32).wrapping_sub(target) as i32 >= 0 {
                self.timer_fired[n] = true;
                bits |= self.layout.timer_bit >> n;
            }
        }
        bits
    }
    /// µs until the next interrupt.
    pub fn next_us(&self, now_us: u64) -> Option<u64> {
        let tsf = self.tsf(now_us);
        let tbtts = self.tbtt_next.iter().flatten().map(|t| t.saturating_sub(tsf));
        let timers = (0..4).map(|n| self.timer(n)).filter(|t| t.0).map(|(_, target)| (target.wrapping_sub(tsf as u32) as i32).max(0) as u64);
        tbtts.chain(timers).min()
    }
}

/// The block as a device of its own (the WiFi 6 chips), counting its µs from the CPU's cycles.
#[derive(emu_snap::Snap)]
pub struct MacTimeBlock { pub time: MacTime, cycles: u64, cycles_per_us: u64, log: bool }
impl MacTimeBlock {
    pub fn new(layout: &'static Layout, cpu_hz: u64) -> Self { MacTimeBlock { time: MacTime::new(layout), cycles: 0, cycles_per_us: cpu_hz / 1_000_000, log: false } }
    fn now_us(&self) -> u64 { self.cycles / self.cycles_per_us }
}
impl Device for MacTimeBlock {
    fn read(&mut self, off: u32) -> u32 {
        let v = self.time.read(off, self.now_us());
        if self.log { eprintln!("[wifi] time rd +{off:#05x} -> {v:#010x}"); }
        v
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        if self.log { eprintln!("[wifi] time wr +{off:#05x} <- {v:#010x}"); }
        self.time.write(off, v, self.now_us());
        WriteEffect::NONE
    }
    fn irq_sources(&self) -> u64 { self.time.irq() as u64 }
    fn clock(&self) -> Option<ClockDomain> { Some(ClockDomain::Cpu) }
    fn tick(&mut self, ticks: u64) { self.cycles += ticks; self.time.step(self.now_us()); }
    fn has_deadline(&self) -> bool { true }
    fn next_deadline(&self) -> Option<u64> { self.time.next_us(self.now_us()).map(|us| (us * self.cycles_per_us).saturating_sub(self.cycles % self.cycles_per_us).max(1)) }
    fn debug(&mut self, on: bool) { self.log = on; }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A station's TBTT set up as libpp does it on each layout: 100 TU, 3 ms early, from TSF 204.8 ms.
    #[test]
    fn a_tbtt_comes_early_and_then_every_beacon_interval_on_every_chip() {
        for l in [&S3, &C6, &C5, &S31] {
            let mut d = MacTimeBlock::new(l, 160_000_000);
            let early = 3000;
            d.write(l.control, ON | TBTT_ON | if l.v3 { early } else { 0 });
            d.write(l.interval, 100 | if l.v3 { 0 } else { early << 16 });
            d.write(l.int_ena, l.tbtt_bit);
            d.write(l.tbtt_start, if l.v3 { 200 } else { 204_800 });
            d.write(l.strobe, 0x100);
            assert_eq!(d.read(l.strobe), 0, "the load strobe clears itself");
            for at in [201_800u64, 304_200] {
                assert_eq!(d.next_deadline(), Some(at * 160 - d.cycles));
                d.tick(at * 160 - d.cycles - 1);
                assert_eq!(d.irq_sources(), 0);
                d.tick(1);
                assert_eq!((d.irq_sources(), d.read(l.int_st)), (1, l.tbtt_bit));
                d.write(l.int_clr, l.tbtt_bit);
            }
        }
    }

    #[test]
    fn the_tsf_is_loaded_latched_and_wraps_into_the_starts_26_bits() {
        let mut d = MacTimeBlock::new(&C6, 160_000_000);
        d.tick(1000 * 160);
        d.write(C6.load, 5); d.write(C6.load + 4, 1);
        d.write(C6.strobe, 0x10);
        d.tick(7 * 160);
        d.write(C6.strobe, 1);
        assert_eq!((d.read(C6.latched), d.read(C6.latched + 4)), (12, 1));
        // 1 << 32 is a multiple of 1 << 26: a start of 1000 is 988 µs ahead
        d.write(C6.interval, 100); d.write(C6.tbtt_start, 1000); d.write(C6.strobe, 0x100);
        assert_eq!(d.next_deadline(), Some(988 * 160));
    }
}
