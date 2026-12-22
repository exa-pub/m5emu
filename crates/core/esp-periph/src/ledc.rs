//! Low-speed LEDC channels shared by S3, C3, C6 and P4. Register layout follows the
//! ESP-IDF 5.5 `soc/ledc_reg.h` and `hal/ledc_ll.h` for each target.
//! Static duty updates are modeled, and the gamma fades of the C5, C6 and P4 (see `LedcLayout`);
//! the S3's and C3's fades are not modeled.
use crate::{Device, Gpio, RegRam, WriteEffect, APB_HZ};
use emu_core::ClockDomain;

/// `C6`, `C5` (six channels) and `P4` (eight): 20-bit timers, 25-bit duty, and each channel's
/// gamma fade. On the C5 and P4 the number of ranges in `LEDC_CHn_GAMMA_CONF` (0x100 + 4n, bits
/// 4:0) and the ranges in `LEDC_GAMMA_RAM` (0x400 + 0x40n + 4i: DUTY_INC bit 0, DUTY_CYCLE
/// 10:1, SCALE 20:11, DUTY_NUM 30:21) (esp32p4 `ledc_struct.h`, `ledc_reg.h`, the peripherals
/// linker script). The C6 has the number in `LEDC_CHn_GAMMA_CONF` (0x180 + 4n) and the ranges
/// behind a window (0x100 + 0x10n): GAMMA_WR goes to the range that WR_ADDR (+4) names, when either
/// is written, and RD_DATA (+0xc) shows the one RD_ADDR (+8) names. A range steps the duty by SCALE (whole duty units) every DUTY_CYCLE PWM
/// periods, DUTY_NUM times, and the end of the last raises DUTY_CHNG_END (ESP-IDF's fade ISR
/// reads the duty back and expects the target, `ledc.c` `ledc_fade_isr`). A guess: the start
/// duty is loaded at the first overflow after DUTY_START, the steps count from there.
#[derive(Clone, Copy, emu_snap::Snap)]
pub enum LedcLayout { S3, C3, C6, C5, P4 }

/// A channel's gamma fade in progress: its range, the steps left in it, the periods counted
/// towards the next step, and whether the start duty is loaded.
#[derive(Clone, Copy, Default, Debug, emu_snap::Snap)]
struct Fade { range: u8, left: u32, count: u32, loaded: bool }

#[derive(emu_snap::Snap)]
pub struct Ledc {
    layout: LedcLayout,
    regs: RegRam,
    duty: [u32; 8],
    pending: [bool; 8],
    unsupported_fade: [bool; 8],
    fade: [Option<Fade>; 8],
    /// the C6's gamma RAM, which only the window reaches
    gamma_ram: [[u32; 16]; 6],
    // Phase units cancel the divider's factor of 256, so even C6's maximum period fits u64.
    phase: [u64; 4],
    active: u8,
    timer_params: [u32; 4],
    raw: u32,
    ena: u32,
    /// C6 selects and gates its source clock in PCR, outside the LEDC block.
    pub external_clock_hz: u64,
    pub clock_enabled: bool,
    /// the rate of the ticks `tick` is given (the bus's APB domain)
    pub tick_hz: u64,
    /// duty updates latched at a timer's overflow so far, for whoever follows the outputs
    pub latched: u64,
    /// the GPIO matrix's signal of channel 0's output (`LEDC_LS_SIG_OUT_PAD_OUT0_IDX`)
    signal_base: u32,
}

impl Ledc {
    pub fn new(layout: LedcLayout) -> Self {
        Self { layout, regs: RegRam::new(), duty: [0; 8], pending: [false; 8],
            unsupported_fade: [false; 8], fade: [None; 8], gamma_ram: [[0; 16]; 6], phase: [0; 4], active: 0, timer_params: [0; 4], raw: 0, ena: 0, external_clock_hz: 0, clock_enabled: true, tick_hz: APB_HZ, latched: 0,
            // LEDC_LS_SIG_OUT_PAD_OUT0_IDX (`gpio_sig_map.h`): 126 on the P4
            signal_base: match layout { LedcLayout::S3 => 73, LedcLayout::C3 => 45, LedcLayout::C6 | LedcLayout::C5 => 0, LedcLayout::P4 => 126 } }
    }
    /// The same block whose channel 0 is matrix signal `base`: a chip with another signal map or
    /// a second instance.
    pub fn with_signal_base(mut self, base: u32) -> Self { self.signal_base = base; self }
    /// APB ticks until `tick` could change what the CPU or a pin sees without a register access:
    /// the next overflow of a running timer while an interrupt is enabled or a duty waits for
    /// its overflow (`raw` bits are sticky and read through the registers otherwise).
    pub fn apb_ticks_until_event(&self) -> Option<u64> {
        let hz = self.source_hz();
        if hz == 0 || self.active == 0 || (self.ena == 0 && !self.pending.iter().any(|&p| p) && !self.fade.iter().any(Option::is_some)) { return None; }
        (0..4).filter_map(|n| {
            let (period, divider) = self.timer(n)?;
            let modulus = (self.tick_hz / 256) * divider * period;
            Some(modulus.saturating_sub(self.phase[n]).div_ceil(hz))
        }).min()
    }
    fn channels(&self) -> usize { if matches!(self.layout, LedcLayout::S3 | LedcLayout::P4) { 8 } else { 6 } }
    /// The layouts with gamma fades, 20-bit timers and their source clock outside the block.
    fn gamma(&self) -> bool { matches!(self.layout, LedcLayout::C6 | LedcLayout::C5 | LedcLayout::P4) }
    fn shift(&self) -> u32 { u32::from(self.gamma()) }
    fn source_hz(&self) -> u64 {
        if !self.clock_enabled { return 0; }
        if self.gamma() { return self.external_clock_hz; }
        match self.regs.read(0xd0) & 3 { 1 => APB_HZ, 2 => 17_500_000, 3 => 40_000_000, _ => 0 }
    }
    fn timer_settings(&self, n: usize) -> Option<(u64, u64)> {
        let conf = self.timer_params[n];
        let shift = self.shift();
        let resolution = conf & (0xf | (shift << 4));
        let divider = (conf >> (4 + shift)) & 0x3ffff;
        if resolution == 0 || resolution > 14 + shift * 6 || divider < 256 { return None; }
        Some((1u64 << resolution, divider as u64))
    }
    fn timer(&self, n: usize) -> Option<(u64, u64)> {
        if self.regs.read(0xa0 + n as u32 * 8) & (3 << (22 + self.shift())) != 0 { return None; }
        self.timer_settings(n)
    }
    /// The gamma ranges channel `n` uses.
    fn ranges(&self, n: usize) -> u8 {
        let conf = if matches!(self.layout, LedcLayout::C6) { 0x180 } else { 0x100 };
        (self.regs.read(conf + 4 * n as u32) & 0x1f).min(16) as u8
    }
    /// Gamma range `i` of channel `n`: (increase, cycle, scale, steps).
    fn range(&self, n: usize, i: u8) -> (bool, u32, u32, u32) {
        let v = if matches!(self.layout, LedcLayout::C6) { self.gamma_ram[n][i as usize & 15] } else { self.regs.read(0x400 + 0x40 * n as u32 + 4 * i as u32) };
        (v & 1 != 0, (v >> 1) & 0x3ff, (v >> 11) & 0x3ff, (v >> 21) & 0x3ff)
    }
    /// `periods` overflows of channel `ch`'s timer during its fade.
    fn fade_periods(&mut self, ch: usize, mut periods: u64) {
        let off = ch as u32 * 0x14;
        let ranges = self.ranges(ch);
        while periods > 0 {
            let Some(mut f) = self.fade[ch] else { return };
            if !f.loaded {
                f.loaded = true;
                self.duty[ch] = self.regs.read(off + 8) & 0x1ff_ffff;
                periods -= 1;
            }
            let (inc, cycle, scale, _) = self.range(ch, f.range);
            if f.left > 0 {
                // whole steps in the periods given, at most the ones left
                let cycle = cycle.max(1) as u64;
                let steps = ((f.count as u64 + periods) / cycle).min(f.left as u64);
                let used = (steps * cycle).saturating_sub(f.count as u64).min(periods);
                let delta = (scale << 4) as u64 * steps;
                self.duty[ch] = if inc { (self.duty[ch] as u64 + delta).min(0x1ff_ffff) as u32 } else { (self.duty[ch] as u64).saturating_sub(delta) as u32 };
                f.left -= steps as u32;
                if f.left > 0 { f.count = ((f.count as u64 + periods) % cycle) as u32; periods = 0; } else { f.count = 0; periods -= used; }
            }
            if f.left == 0 {
                f.range += 1;
                if f.range >= ranges {
                    self.fade[ch] = None;
                    self.latched += 1;
                    let conf = self.regs.read(off + 12);
                    self.regs.write(off + 12, conf & !(1 << 31));
                    self.raw |= 1 << (4 + ch);
                    return;
                }
                f.left = self.range(ch, f.range).3;
            }
            self.fade[ch] = Some(f);
        }
    }
    /// The physical high-time fraction, including matrix inversion, normalized to 65535.
    /// No pulse edges are synthesized; callers observe channel configuration separately.
    pub fn output(&self, gpio: &Gpio, pin: u8) -> Option<(f64, u32)> {
        let matrix = *gpio.func_out_sel.get(pin as usize)?;
        if gpio.enable & (1u64 << pin) == 0 { return None; }
        // the S3's, the C5's and the P4's OUT_SEL have 9 bits, the inversion above them
        let bits = if matches!(self.layout, LedcLayout::S3 | LedcLayout::C5 | LedcLayout::P4) { 9 } else { 8 };
        let channel = (matrix & ((1 << bits) - 1)).checked_sub(self.signal_base)? as usize;
        if channel >= self.channels() || self.unsupported_fade[channel] { return None; }
        let conf = self.regs.read(channel as u32 * 0x14);
        if conf & 4 == 0 { return None; }
        let (period, divider) = self.timer((conf & 3) as usize)?;
        let hz = self.source_hz();
        if hz == 0 { return None; }
        let full = period * 16;
        let high = (self.duty[channel] as u64).min(full);
        let mut duty = ((high * 65535 + full / 2) / full) as u32;
        if matrix & (1 << bits) != 0 { duty = 65535 - duty; }
        Some((hz as f64 * 256.0 / divider as f64 / period as f64, duty))
    }
}

impl Device for Ledc {
    fn read(&mut self, off: u32) -> u32 {
        if off < self.channels() as u32 * 0x14 && off % 0x14 == 0x10 { return self.duty[(off / 0x14) as usize]; }
        if (0xa4..=0xbc).contains(&off) && off % 8 == 4 {
            let n = ((off - 0xa4) / 8) as usize;
            return self.timer_settings(n).map_or(0, |(_, div)| (self.phase[n] / (self.tick_hz / 256 * div)) as u32);
        }
        match off { 0xc0 => self.raw, 0xc4 => self.raw & self.ena, 0xc8 => self.ena, 0xcc => 0,
            0x100..=0x15f if matches!(self.layout, LedcLayout::C6) && off % 0x10 == 0xc => self.gamma_ram[(off - 0x100) as usize / 0x10][self.regs.read(off - 4) as usize & 15],
            _ => self.regs.fallback_read(off) }
    }
    fn write(&mut self, off: u32, value: u32) -> WriteEffect {
        match off {
            0xc0 | 0xc4 => {}, 0xc8 => self.ena = value, 0xcc => self.raw &= !value,
            _ if off < self.channels() as u32 * 0x14 => {
                let n = (off / 0x14) as usize;
                match off % 0x14 {
                    0x10 => {},
                    0x08 => self.regs.write(off, value & if self.shift() == 1 { 0x1ffffff } else { 0x7ffff }),
                    0x04 => self.regs.write(off, value & if self.shift() == 1 { 0xfffff } else { 0x3fff }),
                    0x00 => {
                        self.regs.write(off, value & !(1 << 4));
                        if value & (1 << 4) != 0 && self.regs.read(off + 12) & (1 << 31) != 0 && self.gamma() {
                            // every duty update is a gamma fade (a static one: one step of 0)
                            let ranges = self.ranges(n);
                            self.fade[n] = (ranges != 0).then(|| Fade { range: 0, left: self.range(n, 0).3, count: 0, loaded: false });
                            self.pending[n] = ranges == 0;
                        } else if value & (1 << 4) != 0 && self.regs.read(off + 12) & (1 << 31) != 0 {
                            let fade = self.regs.read(off + 12) & 0x3ff;
                            self.unsupported_fade[n] = fade != 0;
                            self.pending[n] = fade == 0;
                        }
                    }
                    _ => self.regs.fallback_write(off, value),
                }
            }
            0x100..=0x15f if matches!(self.layout, LedcLayout::C6) => {
                let (n, r) = ((off - 0x100) as usize / 0x10, off % 0x10);
                if r == 0xc { return WriteEffect::NONE; }
                self.regs.write(off, value & if r == 0 { 0x7fff_ffff } else { 0xf });
                if r <= 4 { let at = off & !0xf; self.gamma_ram[n][self.regs.read(at + 4) as usize & 15] = self.regs.read(at); }
            }
            _ if (0xa0..=0xb8).contains(&off) && off.is_multiple_of(8) => {
                self.regs.write(off, value & !(1 << (25 + self.shift())));
                if value & (1 << (25 + self.shift())) != 0 { self.timer_params[((off - 0xa0) / 8) as usize] = value; }
                if value & (1 << (23 + self.shift())) != 0 { self.phase[((off - 0xa0) / 8) as usize] = 0; }
                let n = ((off - 0xa0) / 8) as usize;
                self.active = (self.active & !(1 << n)) | (u8::from(self.timer(n).is_some()) << n);
            }
            _ => self.regs.fallback_write(off, value),
        }
        WriteEffect::NONE
    }
    fn irq_sources(&self) -> u64 { u64::from(self.raw & self.ena != 0) }
    fn clock(&self) -> Option<ClockDomain> { if self.active != 0 && self.source_hz() != 0 { Some(ClockDomain::Apb) } else { None } }
    fn tick(&mut self, ticks: u64) {
        let hz = self.source_hz();
        if hz == 0 { return; }
        for n in 0..4 {
            let Some((period, divider)) = self.timer(n) else { continue; };
            let modulus = (self.tick_hz / 256) * divider * period;
            let (phase, wraps) = match ticks.checked_mul(hz).and_then(|delta| self.phase[n].checked_add(delta)) {
                Some(total) => (if total < modulus { total } else { total % modulus }, total / modulus),
                None => {
                    let total = self.phase[n] as u128 + ticks as u128 * hz as u128;
                    ((total % modulus as u128) as u64, (total / modulus as u128).min(u64::MAX as u128) as u64)
                }
            };
            self.phase[n] = phase;
            if wraps == 0 { continue; }
            self.raw |= 1 << n;
            for ch in 0..self.channels() {
                if self.fade[ch].is_some() && self.regs.read(ch as u32 * 0x14) & 3 == n as u32 { self.fade_periods(ch, wraps); }
            }
            for ch in 0..self.channels() {
                let off = ch as u32 * 0x14;
                if self.pending[ch] && self.regs.read(off) & 3 == n as u32 {
                    self.duty[ch] = self.regs.read(off + 8);
                    self.pending[ch] = false;
                    self.latched += 1;
                    let conf = self.regs.read(off + 12);
                    self.regs.write(off + 12, conf & !(1 << 31));
                    self.raw |= 1 << (4 + ch);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn static_duty_latches_at_wrap_and_preserves_fractional_divider() {
        for (layout, signal) in [(LedcLayout::S3, 73), (LedcLayout::C3, 45), (LedcLayout::C6, 0)] {
            let mut ledc = Ledc::new(layout);
            ledc.external_clock_hz = 40_000_000;
            ledc.write(0xd0, 3);
            let mut gpio = Gpio::new();
            gpio.enable = (1 << 4) | (1 << 5);
            gpio.func_out_sel[4] = signal;
            let bits = if matches!(layout, LedcLayout::S3) { 9 } else { 8 };
            gpio.func_out_sel[4] |= 1 << (bits + 1);
            gpio.func_out_sel[5] = signal | (1 << bits);
            // XTAL / 1.5 / 256, 25% duty, both pins attached to the same channel.
            let shift = ledc.shift();
            ledc.write(0xa0, 8 | (384 << (4 + shift)));
            assert!(ledc.timer_settings(0).is_none());
            ledc.write(0xa0, 8 | (384 << (4 + shift)) | (1 << (25 + shift)));
            ledc.write(8, 64 << 4);
            ledc.write(12, 1 << 31);
            ledc.write(0, 4 | (1 << 4));
            assert_eq!(ledc.read(16), 0);
            ledc.tick(767);
            assert_eq!(ledc.read(16), 0);
            ledc.tick(1);
            assert_eq!(ledc.read(16), 64 << 4);
            let (hz, duty) = ledc.output(&gpio, 4).unwrap();
            assert!((hz - 40_000_000.0 / 384.0).abs() < 0.001);
            assert_eq!(duty, 16384);
            assert_eq!(ledc.output(&gpio, 5).unwrap().1, 49151);
            assert_eq!(ledc.read(12) >> 31, 0);
            ledc.write(0xc8, 1 << 4);
            assert_eq!(ledc.irq_sources(), 1);
            ledc.write(0xcc, 1 << 4);
            assert_eq!(ledc.irq_sources(), 0);
            ledc.tick(200);
            let counter = ledc.read(0xa4);
            assert!(counter > 0);
            ledc.write(0xa0, 8 | (384 << (4 + shift)) | (1 << (22 + shift)));
            ledc.tick(1000);
            assert_eq!(ledc.read(0xa4), counter);
            assert!(ledc.output(&gpio, 4).is_none());
        }
    }
    #[test]
    fn c6_twenty_bit_timer_and_duty_do_not_truncate_or_overflow() {
        let mut ledc = Ledc::new(LedcLayout::C6);
        ledc.external_clock_hz = 80_000_000;
        ledc.write(0xa0, 20 | (0x3ffff << 5) | (1 << 26));
        ledc.write(8, 1 << 24);
        ledc.write(12, 1 << 31);
        ledc.write(0, 4 | (1 << 4));
        ledc.tick(u32::MAX as u64);
        let mut gpio = Gpio::new();
        gpio.enable = 1;
        gpio.func_out_sel[0] = 0;
        assert_eq!(ledc.read(16), 1 << 24);
        assert_eq!(ledc.output(&gpio, 0).unwrap().1, 65535);
        assert!(ledc.read(0xa4) < 1 << 20);
        ledc.clock_enabled = false;
        let count = ledc.read(0xa4);
        ledc.tick(u64::MAX);
        assert_eq!(ledc.read(0xa4), count);
        assert!(ledc.output(&gpio, 0).is_none());
    }

    #[test]
    fn idle_clock_and_large_batches_match_exact_phase() {
        let mut ledc = Ledc::new(LedcLayout::C6);
        assert_eq!(ledc.clock(), None);
        ledc.external_clock_hz = 17_500_000;
        ledc.write(0xa0, 20 | (0x3ffff << 5) | (1 << 26));
        assert_eq!(ledc.clock(), Some(ClockDomain::Apb));
        let modulus = (APB_HZ as u128 / 256) * 0x3ffff * (1 << 20);
        let mut phase = 0;
        for ticks in [1, 1000, u32::MAX as u64, u64::MAX, 1] {
            phase = (phase + ticks as u128 * 17_500_000) % modulus;
            ledc.tick(ticks);
            assert_eq!(ledc.phase[0] as u128, phase);
        }
        ledc.write(0xa0, 1 << 23);
        assert_eq!(ledc.clock(), None);
    }

    /// ESP-IDF's `ledc_set_fade_time_and_start` on the P4: the start duty, one gamma range, the
    /// range count, DUTY_START, then PARA_UP; the fade ends with the target duty and DUTY_CHNG_END.
    #[test]
    fn p4_gamma_fade_steps_the_duty_and_ends_with_an_interrupt() {
        let mut ledc = Ledc::new(LedcLayout::P4);
        ledc.external_clock_hz = 40_000_000;
        ledc.tick_hz = 90_000_000;
        // 13-bit duty, divider 1 (256 / 256): a period of 8192 source clocks
        ledc.write(0xa0, 13 | (256 << 5) | (1 << 26));
        ledc.write(0xc8, 1 << 4);
        ledc.write(8, 100 << 4);
        // increase by 10, every 2 periods, 50 times: 500 up, 100 periods after the start duty
        ledc.write(0x400, 1 | (2 << 1) | (10 << 11) | (50 << 21));
        ledc.write(0x100, 1);
        ledc.write(12, 1 << 31);
        ledc.write(0, 4 | (1 << 4));
        let period = 8192 * 90 / 40; // ticks of 90 MHz per period at 40 MHz
        ledc.tick(period + 1);
        assert_eq!(ledc.read(16) >> 4, 100, "the start duty, loaded at the first overflow");
        ledc.tick(period * 50);
        assert_eq!(ledc.read(16) >> 4, 100 + 10 * 25);
        assert_eq!(ledc.irq_sources(), 0);
        ledc.tick(period * 50);
        assert_eq!(ledc.read(16) >> 4, 600);
        assert_eq!(ledc.irq_sources(), 1);
        assert_eq!(ledc.read(12) >> 31, 0, "DUTY_START cleared");
        // a static update is one range of one step of 0
        ledc.write(0xcc, 1 << 4);
        ledc.write(8, 7 << 4);
        ledc.write(0x400, 1 | (1 << 1) | (1 << 21));
        ledc.write(12, 1 << 31);
        ledc.write(0, 4 | (1 << 4));
        ledc.tick(period * 3);
        assert_eq!((ledc.read(16) >> 4, ledc.irq_sources()), (7, 1));
    }

    #[test]
    fn unsupported_fade_does_not_claim_successful_duty_or_completion() {
        let mut ledc = Ledc::new(LedcLayout::C3);
        ledc.write(0xd0, 1);
        ledc.write(0xa0, 8 | (256 << 4) | (1 << 25));
        ledc.write(8, 128 << 4);
        ledc.write(12, (1 << 31) | (4 << 20) | 1);
        ledc.write(0, 4 | (1 << 4));
        ledc.tick(80000);
        let mut gpio = Gpio::new();
        gpio.enable = 1;
        gpio.func_out_sel[0] = 45;
        assert!(ledc.output(&gpio, 0).is_none());
        assert_eq!(ledc.read(0xc0) & (1 << 4), 0);
        assert_ne!(ledc.read(12) & (1 << 31), 0);
    }

}
