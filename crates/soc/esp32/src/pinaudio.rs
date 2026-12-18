//! Sound made on a pin. Boards without a digital audio interface hang a speaker or a buzzer on
//! a GPIO, and firmware makes sound there in one of three ways: a PWM channel at the pitch of
//! the note (a buzzer), a PWM channel far above hearing whose duty is the waveform, or the
//! 8-bit DAC written sample by sample. This turns what the pin carries over time into PCM for
//! the host, at a fixed rate.
use std::collections::VecDeque;

pub const RATE: u32 = 22_050;
const AMPLITUDE: f64 = 9000.0;
/// Cycles of the CPU clock per second.
const CPU_HZ: u64 = 240_000_000;

#[derive(Clone, Copy, PartialEq, Debug, emu_snap::Snap)]
enum Source {
    Silent,
    /// a square wave: frequency, fraction high
    Tone(f64, f64),
    /// a level, -1..1: a DAC value or the mean of a fast PWM
    Level(f64),
}

#[derive(emu_snap::Snap)]
pub struct PinAudio {
    source: Source,
    /// CPU cycle up to which samples exist
    at: u64,
    /// fraction of a sample period carried over
    carry: u64,
    phase: f64,
    /// DC blocker state
    last_in: f64, last_out: f64,
    /// samples left to produce after the last change of a level source
    tail: u32,
    pub pcm: VecDeque<i16>,
    pub samples: u64,
}
impl Default for PinAudio { fn default() -> Self { Self::new() } }

impl PinAudio {
    pub fn new() -> Self { PinAudio { source: Source::Silent, at: 0, carry: 0, phase: 0.0, last_in: 0.0, last_out: 0.0, tail: 0, pcm: VecDeque::new(), samples: 0 } }

    /// Produce the samples up to CPU cycle `now` from what the pin carried since the last call.
    pub fn advance(&mut self, now: u64) {
        let elapsed = now.saturating_sub(self.at);
        self.at = self.at.max(now);
        if self.source == Source::Silent && self.tail == 0 { self.carry = 0; return; }
        let total = self.carry + elapsed * RATE as u64;
        let n = (total / CPU_HZ).min(RATE as u64);                    // never more than a second at once
        self.carry = total % CPU_HZ;
        for _ in 0..n {
            let x = match self.source {
                Source::Tone(hz, duty) => { self.phase = (self.phase + hz / RATE as f64).fract(); if self.phase < duty { 1.0 } else { -1.0 } }
                Source::Level(v) => v,
                Source::Silent => 0.0,
            };
            // one-pole high-pass: a level that stands still is silence, as on the far side of the coupling capacitor
            let y = 0.995 * (self.last_out + x - self.last_in);
            self.last_in = x; self.last_out = y;
            if !matches!(self.source, Source::Tone(..)) { if self.tail == 0 { break; } self.tail -= 1; }
            self.pcm.push_back((y * AMPLITUDE).clamp(-32768.0, 32767.0) as i16);
            self.samples += 1;
        }
        if self.pcm.len() > RATE as usize * 2 { let extra = self.pcm.len() - RATE as usize * 2; self.pcm.drain(..extra); }
    }
    fn set(&mut self, now: u64, source: Source) {
        self.advance(now);
        if source != self.source { self.tail = RATE / 4; }
        self.source = source;
    }
    /// The pin carries a PWM signal (or stopped carrying one).
    pub fn pwm(&mut self, now: u64, signal: Option<(f64, f64)>) {
        let source = match signal {
            Some((hz, duty)) if (20.0..=20_000.0).contains(&hz) && duty > 0.0 && duty < 1.0 => Source::Tone(hz, duty),
            Some((hz, duty)) if hz > 20_000.0 => Source::Level(duty * 2.0 - 1.0),
            _ => Source::Silent,
        };
        self.set(now, source);
    }
    /// The DAC on the pin was written (`None`: switched off).
    pub fn dac(&mut self, now: u64, value: Option<u8>) {
        self.set(now, value.map_or(Source::Silent, |v| Source::Level(v as f64 / 127.5 - 1.0)));
    }
    pub fn take(&mut self, now: u64) -> Vec<i16> { self.advance(now); self.pcm.drain(..).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_buzzer_tone_becomes_a_square_wave_and_stops() {
        let mut a = PinAudio::new();
        a.pwm(0, Some((2205.0, 0.5)));
        let pcm = a.take(CPU_HZ / 10);
        assert_eq!(pcm.len(), RATE as usize / 10);
        let crossings = pcm.windows(2).filter(|w| (w[0] < 0) != (w[1] < 0)).count();
        assert!((430..=450).contains(&crossings), "{crossings} zero crossings in 0.1 s of 2205 Hz");
        a.pwm(CPU_HZ / 10, None);
        let tail = a.take(CPU_HZ);
        assert!(tail.len() <= RATE as usize / 4 && tail.last().is_none_or(|s| s.abs() < 300), "the tone rings out and the stream stops");
        assert!(a.take(2 * CPU_HZ).is_empty());
    }
    #[test]
    fn dac_writes_are_the_waveform_and_a_resting_level_is_silence() {
        let mut a = PinAudio::new();
        let mut now = 0;
        for i in 0..2000u64 { a.dac(now, Some(if (i / 10) % 2 == 0 { 200 } else { 56 })); now += CPU_HZ / 8000; }     // 400 Hz square at 8 kHz
        let pcm = a.take(now);
        assert!(pcm.iter().any(|s| *s > 3000) && pcm.iter().any(|s| *s < -3000));
        a.dac(now, Some(128));
        let rest = a.take(now + CPU_HZ);
        assert!(rest.len() <= RATE as usize / 4);
    }
}
