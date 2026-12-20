//! LEDC of the classic ESP32 (soc/ledc_reg.h): eight high-speed and eight low-speed PWM
//! channels, four timers for each group. What is modelled is what a board can see: for each
//! channel the frequency of its timer and the fraction of the period the output is high.
//! Fades run by the hardware (CONF1 duty stepping) and the interrupts are not modelled — a
//! duty written is the duty that is output.
//!
//! | offset            | register                                                       |
//! | ----------------- | -------------------------------------------------------------- |
//! | 000h + 14h·n      | high-speed channel n: CONF0, HPOINT, DUTY, CONF1, DUTY_R       |
//! | 0A0h + 14h·n      | low-speed channel n                                            |
//! | 140h + 8·n        | high-speed timer n: CONF, VALUE                                |
//! | 160h + 8·n        | low-speed timer n                                              |
//! | 180h..18Ch, 190h  | interrupts; CONF (bit 0: low-speed clock is APB)               |
use esp_periph::{Device, RegRam, WriteEffect};

/// GPIO matrix output signals: LEDC_HS_SIG_OUT0..7, then LEDC_LS_SIG_OUT0..7.
pub const SIG_LEDC_FIRST: u32 = 71;
pub const SIG_LEDC_LAST: u32 = 86;
const APB_HZ: f64 = 80_000_000.0;
const REF_TICK_HZ: f64 = 1_000_000.0;
const RTC8M_HZ: f64 = 8_500_000.0;

#[derive(emu_snap::Snap)]
pub struct Ledc { regs: RegRam, pub log: bool }
impl Default for Ledc { fn default() -> Self { Self::new() } }

impl Ledc {
    pub fn new() -> Self { Ledc { regs: RegRam::new(), log: false } }
    fn channel_base(channel: u32) -> u32 { if channel < 8 { channel * 0x14 } else { 0xa0 + (channel - 8) * 0x14 } }
    /// Frequency of timer `n` of a group, Hz; `None` while it is held in reset, paused or not set up.
    fn timer_hz(&self, low_speed: bool, n: u32) -> Option<(f64, u32)> {
        let conf = self.regs.read(if low_speed { 0x160 } else { 0x140 } + 8 * n);
        let (resolution, divider) = (conf & 0x1f, (conf >> 5) & 0x3ffff);
        if conf & (3 << 23) != 0 || resolution == 0 || resolution > 20 || divider < 256 { return None; }
        let clock = match (conf & (1 << 25) != 0, low_speed) {
            (false, _) => REF_TICK_HZ,
            (true, false) => APB_HZ,
            (true, true) => if self.regs.read(0x190) & 1 != 0 { APB_HZ } else { RTC8M_HZ },
        };
        Some((clock * 256.0 / divider as f64 / (1u64 << resolution) as f64, resolution))
    }
    /// What matrix signal `signal` carries: (frequency in Hz, fraction high). A channel whose
    /// output is disabled, or whose timer stands still, holds a level: frequency 0.
    pub fn output(&self, signal: u32) -> Option<(f64, f64)> {
        if !(SIG_LEDC_FIRST..=SIG_LEDC_LAST).contains(&signal) { return None; }
        let channel = signal - SIG_LEDC_FIRST;
        let base = Self::channel_base(channel);
        let conf0 = self.regs.read(base);
        if conf0 & (1 << 2) == 0 { return Some((0.0, (conf0 >> 3 & 1) as f64)); }
        let duty = self.regs.read(base + 8) >> 4;
        match self.timer_hz(channel >= 8, conf0 & 3) {
            Some((hz, resolution)) => Some((hz, (duty as f64 / (1u64 << resolution) as f64).clamp(0.0, 1.0))),
            None => Some((0.0, (duty > 0) as u8 as f64)),
        }
    }
}

impl Device for Ledc {
    fn read(&mut self, off: u32) -> u32 {
        match off {
            // DUTY_R: the duty in effect
            o if o < 0x140 && o % 0x14 == 0x10 => self.regs.read(o - 8),
            // timer values: the counters are not modelled
            0x144 | 0x14c | 0x154 | 0x15c | 0x164 | 0x16c | 0x174 | 0x17c => 0,
            0x180 | 0x184 => 0,
            0x1fc => 0x1604_0200,
            // channel CONF0 / DUTY / CONF1, the timers' CONF, CONF: kept and used
            o if o < 0x140 && matches!(o % 0x14, 0x00 | 0x08 | 0x0c) => self.regs.read(o),
            0x140 | 0x148 | 0x150 | 0x158 | 0x160 | 0x168 | 0x170 | 0x178 | 0x190 => self.regs.read(off),
            _ => self.regs.fallback_read(off),
        }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        match off {
            // channel CONF0: PARA_UP (low speed) clears itself
            o if o < 0x140 && o % 0x14 == 0 => self.regs.write(o, v & !(1 << 4)),
            // CONF1: DUTY_START clears itself once the (unmodelled) stepping is done
            o if o < 0x140 && o % 0x14 == 0x0c => self.regs.write(o, v & !(1 << 31)),
            // low-speed timers: PARA_UP clears itself
            0x160 | 0x168 | 0x170 | 0x178 => self.regs.write(off, v & !(1 << 26)),
            0x180 | 0x184 | 0x18c => {}
            o if o < 0x140 && o % 0x14 == 0x08 => self.regs.write(o, v),
            0x140 | 0x148 | 0x150 | 0x158 | 0x190 => self.regs.write(off, v),
            _ => self.regs.fallback_write(off, v),
        }
        if self.log { eprintln!("[ledc] {off:#05x} <- {v:#010x}"); }
        WriteEffect::NONE
    }
    fn debug(&mut self, on: bool) { self.log = on; }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_high_speed_channel_reports_frequency_and_duty() {
        let mut l = Ledc::new();
        assert_eq!(l.output(SIG_LEDC_FIRST), Some((0.0, 0.0)), "output disabled: the idle level");
        // timer 1: 13 bits, 80 MHz / (5 kHz * 8192) = 1.953 -> divider 500 in 1/256ths
        l.write(0x148, 13 | (500 << 5) | (1 << 25));
        l.write(0x14 * 2, 1 | (1 << 2));                       // channel 2 on timer 1, output enabled
        l.write(0x14 * 2 + 8, 2048 << 4);
        let (hz, duty) = l.output(SIG_LEDC_FIRST + 2).unwrap();
        assert!((hz - 5000.0).abs() < 1.0, "{hz}");
        assert!((duty - 0.25).abs() < 1e-9);
        assert_eq!(l.read(0x14 * 2 + 0x10), 2048 << 4);
        l.write(0x148, 13 | (500 << 5) | (1 << 25) | (1 << 24));
        assert_eq!(l.output(SIG_LEDC_FIRST + 2), Some((0.0, 1.0)), "timer in reset: the counter stands at zero, below the duty");
    }
    #[test]
    fn low_speed_channels_take_their_clock_from_conf() {
        let mut l = Ledc::new();
        l.write(0x190, 1);
        l.write(0x160, 10 | (256 << 5) | (1 << 25) | (1 << 26));
        l.write(0xa0, 1 << 2 | 1 << 4);
        l.write(0xa8, 512 << 4);
        let (hz, duty) = l.output(SIG_LEDC_FIRST + 8).unwrap();
        assert!((hz - 78125.0).abs() < 1.0 && (duty - 0.5).abs() < 1e-9);
        assert_eq!(l.read(0x160) & (1 << 26), 0);
    }
}
