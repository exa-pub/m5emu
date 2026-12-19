//! The two "FRC" timers at 0x3FF47000 (soc/frc_timer_reg.h), a peripheral the ESP32 inherited
//! from the ESP8266. Timer 1 is a 23-bit down counter that reloads; timer 2 is a 32-bit up
//! counter with an alarm — ESP-IDF 3.x keeps its `esp_timer` time base on it, so firmware of
//! that generation does not get through start-up without it. Both count the APB clock through
//! a prescaler of 1, 16 or 256.
//!
//! | offset (timer n at 20h·n) | register                                                   |
//! | ------------------------- | ---------------------------------------------------------- |
//! | 00h                       | LOAD: value loaded into the counter (written: at once)     |
//! | 04h                       | COUNT                                                      |
//! | 08h                       | CTRL: level int (0), prescaler (1..3), autoload (6), enable (7), int status (8, read-only) |
//! | 0Ch                       | INT: write bit 0 to clear the interrupt                    |
//! | 10h                       | ALARM (timer 2)                                            |
use emu_core::ClockDomain;
use esp_periph::{Device, WriteEffect};

const CTRL_ENABLE: u32 = 1 << 7;
const CTRL_AUTOLOAD: u32 = 1 << 6;
const CTRL_INT_STATUS: u32 = 1 << 8;

#[derive(Clone, Copy, Default, emu_snap::Snap)]
struct Timer { load: u32, count: u32, ctrl: u32, alarm: u32, pending: bool, /// APB ticks not yet a whole count
    fraction: u64 }
impl Timer {
    fn enabled(&self) -> bool { self.ctrl & CTRL_ENABLE != 0 }
    fn prescale(&self) -> u64 { match (self.ctrl >> 1) & 7 { 0 => 1, 2 => 16, 4 => 256, _ => 1 } }
}

#[derive(Default, emu_snap::Snap)]
pub struct Frc { t: [Timer; 2] }

impl Frc {
    pub fn new() -> Self { Self::default() }
    const DOWN_MASK: u32 = 0x7f_ffff;
    /// Counts until timer `n` next raises its interrupt.
    fn counts_until(&self, n: usize) -> Option<u64> {
        let t = &self.t[n];
        if !t.enabled() { return None; }
        Some(if n == 0 { if t.count == 0 { (t.load & Self::DOWN_MASK) as u64 + 1 } else { t.count as u64 } }
             else { match t.alarm.wrapping_sub(t.count) { 0 => 1 << 32, d => d as u64 } })
    }
    fn advance(&mut self, n: usize, apb: u64) {
        if !self.t[n].enabled() { return; }
        let total = self.t[n].fraction + apb;
        let (mut counts, prescale) = (total / self.t[n].prescale(), self.t[n].prescale());
        self.t[n].fraction = total % prescale;
        while counts > 0 {
            let until = self.counts_until(n).unwrap_or(u64::MAX);
            if counts < until {
                let t = &mut self.t[n];
                if n == 0 { t.count -= counts as u32; } else { t.count = t.count.wrapping_add(counts as u32); }
                break;
            }
            counts -= until;
            let t = &mut self.t[n];
            t.pending = true;
            if n == 0 {
                // reached zero: reload, or wrap to the top of the 23 bits
                t.count = if t.ctrl & CTRL_AUTOLOAD != 0 { t.load & Self::DOWN_MASK } else { Self::DOWN_MASK };
                if t.count == 0 { break; }
            } else {
                t.count = t.alarm;
            }
        }
    }
}

impl Device for Frc {
    fn read(&mut self, off: u32) -> u32 {
        let t = &self.t[((off >> 5) & 1) as usize];
        match off & 0x1f {
            0x00 => t.load,
            0x04 => t.count,
            0x08 => t.ctrl | if t.pending { CTRL_INT_STATUS } else { 0 },
            0x10 => t.alarm,
            _ => { esp_periph::mmio::unmodelled(); 0 }
        }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        let n = ((off >> 5) & 1) as usize;
        let t = &mut self.t[n];
        match off & 0x1f {
            0x00 => { t.load = v; t.count = if n == 0 { v & Self::DOWN_MASK } else { v }; t.fraction = 0; }
            0x08 => t.ctrl = v & 0xff,
            0x0c => if v & 1 != 0 { t.pending = false; },
            0x10 => t.alarm = v,
            _ => esp_periph::mmio::unmodelled(),
        }
        WriteEffect::NONE
    }
    fn irq_sources(&self) -> u64 { self.t[0].pending as u64 | (self.t[1].pending as u64) << 1 }
    fn clock(&self) -> Option<ClockDomain> { if self.t.iter().any(Timer::enabled) { Some(ClockDomain::Apb) } else { None } }
    fn tick(&mut self, apb: u64) { self.advance(0, apb); self.advance(1, apb); }
    fn has_deadline(&self) -> bool { true }
    fn next_deadline(&self) -> Option<u64> {
        (0..2).filter_map(|n| self.counts_until(n).map(|c| (c * self.t[n].prescale()).saturating_sub(self.t[n].fraction).max(1))).min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn timer_2_counts_up_to_its_alarm_and_keeps_going() {
        let mut f = Frc::new();
        f.write(0x20, 0);                               // LOAD
        f.write(0x30, 1000);                            // ALARM
        f.write(0x28, CTRL_ENABLE | (2 << 1) | 1);      // enabled, divide by 16, level interrupt
        assert_eq!(f.next_deadline(), Some(16_000));
        f.tick(15_999);
        assert_eq!((f.read(0x24), f.irq_sources()), (999, 0));
        f.tick(1 + 160);
        assert_eq!(f.read(0x24), 1010);
        assert_eq!(f.irq_sources(), 2);
        assert_ne!(f.read(0x28) & CTRL_INT_STATUS, 0);
        f.write(0x2c, 1);
        assert_eq!(f.irq_sources(), 0);
    }
    #[test]
    fn timer_1_counts_down_and_reloads() {
        let mut f = Frc::new();
        f.write(0x00, 100);
        f.write(0x08, CTRL_ENABLE | CTRL_AUTOLOAD);
        f.tick(60);
        assert_eq!(f.read(0x04), 40);
        f.tick(50);
        assert_eq!((f.read(0x04), f.irq_sources()), (90, 1));
    }
}
