//! Audio chips: what sits on the SoC's I2S data lines. A chip that turns sound into samples (a
//! microphone ADC, a codec's record side) implements `AudioIn`; one that turns the SoC's samples
//! into sound (an amplifier, a DAC) implements `AudioOut`. Through them the generic board feeds
//! the host's microphone to whatever listens on a data input and hands what reaches the
//! speaker back to the host, with no code of the device's own.
//!
//! Samples are 16-bit PCM whatever the word length on the wire: a 24- or 32-bit slot carries the
//! same value in its upper bits, which is what the SoC's receiver keeps.
pub mod aw88298;
pub mod es7210;

use std::collections::VecDeque;

/// The sound around the board, as the host's microphone hears it: mono samples at the host's
/// rate, read back at whatever rate the parts that listen are clocked at.
pub struct Air {
    queue: VecDeque<i16>,
    rate: u32,
    phase: f64,
    last: i16,
}
impl Default for Air { fn default() -> Self { Air { queue: VecDeque::new(), rate: 16_000, phase: 0.0, last: 0 } } }
impl Air {
    /// Sound from the host. About a quarter of a second is kept; older sound is dropped.
    pub fn feed(&mut self, rate: u32, samples: &[i16]) {
        if rate != self.rate { self.queue.clear(); self.rate = rate.max(1); }
        self.queue.extend(samples.iter().copied());
        let cap = (self.rate / 4).max(1024) as usize;
        while self.queue.len() > cap { self.queue.pop_front(); }
    }
    /// `n` samples at `rate`. While the host sends nothing the sound dies away to silence.
    pub fn take(&mut self, rate: u32, n: usize) -> Vec<i16> {
        let step = self.rate as f64 / rate.max(1) as f64;
        (0..n).map(|_| {
            // `phase` is how much of the current host sample is left to read
            while self.phase <= 0.0 {
                self.phase += 1.0;
                self.last = match self.queue.pop_front() { Some(s) => s, None => (self.last as i32 * 7 / 8) as i16 };
            }
            self.phase -= step;
            self.last
        }).collect()
    }
    /// Samples waiting.
    pub fn queued(&self) -> usize { self.queue.len() }
}

/// A part that drives an I2S data line from what its microphones hear.
pub trait AudioIn: Send {
    /// `frames` frames of `slots` interleaved samples at `rate` (the SoC clocks the line), from
    /// the sound in `air`. `None` while the part does not drive its output.
    fn capture(&mut self, air: &mut Air, rate: u32, slots: u8, frames: usize) -> Option<Vec<i16>>;
    /// The part's supply came or went; losing it resets the part.
    fn set_powered(&mut self, _on: bool) {}
}

/// A part that turns the samples the SoC sends on an I2S data line into sound.
pub trait AudioOut: Send {
    /// What reaches the speaker of `samples` (interleaved, `channels` per frame, at `rate`):
    /// changed in place by the part's volume, mute and power.
    fn play(&mut self, rate: u32, channels: u8, samples: &mut [i16]);
    /// The part's supply came or went (or its reset line was asserted); losing it resets the part.
    fn set_powered(&mut self, _on: bool) {}
}

/// Scale a sample by `gain`, clipping at full scale.
pub fn scaled(sample: i16, gain: f64) -> i16 { (sample as f64 * gain).round().clamp(i16::MIN as f64, i16::MAX as f64) as i16 }
/// The factor of a gain in decibels.
pub fn db(gain: f64) -> f64 { 10f64.powf(gain / 20.0) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn air_resamples_and_fades_out() {
        let mut air = Air::default();
        air.feed(16_000, &[100, 200, 300, 400]);
        assert_eq!(air.take(32_000, 4), [100, 100, 200, 200], "twice the rate reads every sample twice");
        assert_eq!(air.take(8_000, 1), [300], "half the rate skips one");
        assert_eq!(air.take(16_000, 2), [350, 306], "nothing more: it dies away");
        air.feed(48_000, &[1; 100_000]);
        assert_eq!(air.queued(), 12_000, "a quarter of a second at 48 kHz");
    }
}
