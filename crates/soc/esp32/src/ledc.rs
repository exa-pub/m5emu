//! LEDC of the classic ESP32 (soc/ledc_reg.h): two groups of eight channels and four timers, the
//! high-speed one, whose updates need no PARA_UP, and the low-speed one. Each is the later chips'
//! group (`esp_periph::ledc`) at this chip's offsets, their interrupts in shared registers.
//!
//! | offset            | register                                                       |
//! | ----------------- | -------------------------------------------------------------- |
//! | 000h + 14h·n      | high-speed channel n: CONF0, HPOINT, DUTY, CONF1, DUTY_R       |
//! | 0A0h + 14h·n      | low-speed channel n                                            |
//! | 140h + 8·n        | high-speed timer n: CONF, VALUE                                |
//! | 160h + 8·n        | low-speed timer n                                              |
//! | 180h..18Ch, 190h  | interrupts; CONF (bit 0: low-speed clock is APB)               |
use emu_core::ClockDomain;
use esp_periph::{Device, LedcLayout, RegRam, WriteEffect};

/// GPIO matrix output signals: LEDC_HS_SIG_OUT0..7, then LEDC_LS_SIG_OUT0..7.
pub const SIG_LEDC_FIRST: u32 = 71;
pub const SIG_LEDC_LAST: u32 = 86;

#[derive(emu_snap::Snap)]
pub struct Ledc {
    /// the high-speed and the low-speed group
    pub groups: [esp_periph::Ledc; 2],
    regs: RegRam,
    pub log: bool,
}
impl Default for Ledc { fn default() -> Self { Self::new() } }

/// The interrupt bits of the two groups in the chip's registers: overflows at 0 and 4, duty
/// changes at 8 and 16; in a group overflows at 0, duty changes at 4.
fn joined(high: u32, low: u32) -> u32 { (high & 15) | (low & 15) << 4 | (high >> 4 & 0xff) << 8 | (low >> 4 & 0xff) << 16 }
fn split(v: u32) -> [u32; 2] { [(v & 15) | (v >> 8 & 0xff) << 4, (v >> 4 & 15) | (v >> 16 & 0xff) << 4] }

impl Ledc {
    pub fn new() -> Self { Ledc { groups: [true, false].map(|high_speed| esp_periph::Ledc::new(LedcLayout::Esp32 { high_speed })), regs: RegRam::new(), log: false } }
    /// The group and its own offset of a channel or timer register.
    fn place(off: u32) -> Option<(usize, u32)> {
        match off { 0x000..=0x09f => Some((0, off)), 0x0a0..=0x13f => Some((1, off - 0xa0)), 0x140..=0x15f => Some((0, off - 0xa0)), 0x160..=0x17f => Some((1, off - 0xc0)), _ => None }
    }
    fn both(&mut self, off: u32) -> u32 { let [h, l] = &mut self.groups; joined(h.read(off), l.read(off)) }
    /// What matrix signal `signal` carries: (frequency in Hz, fraction high). A channel whose
    /// output is disabled, or whose timer stands still, holds a level: frequency 0.
    pub fn output(&self, signal: u32) -> Option<(f64, f64)> {
        let channel = signal.checked_sub(SIG_LEDC_FIRST).filter(|&c| c < 16)? as usize;
        Some(self.groups[channel / 8].signal(channel % 8))
    }
    /// Duty updates taken over so far.
    pub fn latched(&self) -> u64 { self.groups[0].latched + self.groups[1].latched }
}

impl Device for Ledc {
    fn read(&mut self, off: u32) -> u32 {
        if let Some((g, o)) = Self::place(off) { return self.groups[g].read(o); }
        match off {
            0x180 | 0x184 | 0x188 => self.both(off - 0xc0),
            0x190 => self.regs.read(off),
            0x1fc => 0x1604_0200,
            _ => self.regs.fallback_read(off),
        }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        if self.log { eprintln!("[ledc] {off:#05x} <- {v:#010x}"); }
        if let Some((g, o)) = Self::place(off) { return self.groups[g].write(o, v); }
        match off {
            0x180 | 0x184 => {}
            0x188 | 0x18c => for (g, v) in self.groups.iter_mut().zip(split(v)) { g.write(off - 0xc0, v); },
            0x190 => { self.regs.write(off, v); self.groups[1].write(0xf0, v); }
            _ => self.regs.fallback_write(off, v),
        }
        WriteEffect::NONE
    }
    fn irq_sources(&self) -> u64 { self.groups.iter().fold(0, |m, g| m | g.irq_sources()) }
    fn clock(&self) -> Option<ClockDomain> { self.groups.iter().find_map(|g| g.clock()) }
    fn tick(&mut self, apb: u64) { for g in &mut self.groups { g.tick(apb); } }
    fn has_deadline(&self) -> bool { true }
    fn next_deadline(&self) -> Option<u64> { self.groups.iter().filter_map(|g| g.next_deadline()).min() }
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
        l.write(0x14 * 2 + 12, 1 << 31);
        l.tick(16_000);                                        // the overflow, at 200 us, takes the duty over
        let (hz, duty) = l.output(SIG_LEDC_FIRST + 2).unwrap();
        assert!((hz - 5000.0).abs() < 1.0, "{hz}");
        assert!((duty - 0.25).abs() < 1e-9);
        assert_eq!(l.read(0x14 * 2 + 0x10), 2048 << 4);
        l.write(0x148, 13 | (500 << 5) | (1 << 25) | (1 << 24));
        assert_eq!(l.output(SIG_LEDC_FIRST + 2), Some((0.0, 1.0)), "timer in reset: the counter stands at zero, below the duty");
    }
    #[test]
    fn low_speed_channels_take_their_clock_from_conf_and_interrupt_in_their_own_bits() {
        let mut l = Ledc::new();
        l.write(0x190, 1);
        l.write(0x160, 10 | (256 << 5) | (1 << 25) | (1 << 26));
        l.write(0xa8, 512 << 4);
        l.write(0xac, 1 << 31);
        l.write(0xa0, 1 << 2 | 1 << 4);
        l.write(0x188, 1 << 16);
        assert_eq!(l.irq_sources(), 0);
        l.tick(1024);
        assert_eq!((l.read(0x180), l.irq_sources()), (1 << 16 | 1 << 4, 1), "low-speed timer 0 overflowed, channel 0 updated");
        l.write(0x18c, 1 << 16);
        assert_eq!(l.irq_sources(), 0);
        let (hz, duty) = l.output(SIG_LEDC_FIRST + 8).unwrap();
        assert!((hz - 78125.0).abs() < 1.0 && (duty - 0.5).abs() < 1e-9);
        assert_eq!(l.read(0x160) & (1 << 26), 0);
    }
}
