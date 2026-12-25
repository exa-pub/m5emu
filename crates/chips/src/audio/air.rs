//! The sound around the board and what a microphone makes of it: the one level every capture path
//! starts from.
//!
//! **The reference.** A full-scale sine from the host is 94 dB SPL (1 Pa) at the microphones, the
//! level at which datasheets state a microphone's sensitivity. A recording of speech, 20 to 30 dB
//! below full scale, is then speech at an arm's length. A louder sound clips.
//!
//! **The microphone** ([`Mic`]) turns it into a signal at the input of the part's capture path:
//! a digital one by its sensitivity in dBFS, an analog one by its sensitivity in dBV against the
//! full-scale input of the ADC behind it. The path's gain ([`super::Path`]) comes after it. So one
//! sound reaches the SoC at a level that differs between parts as on the boards: 26 dB down through
//! a digital microphone, 14 dB down through an ES7210 at 30 dB of gain, 10 dB over full scale
//! through an ES8311 at 48 dB.
//!
//! **The noise floor** is the microphone's own noise, its sensitivity less its signal-to-noise
//! ratio, white and independent for every input, drawn from the run's seed. An analog microphone on
//! an ES8311 at 48 dB gives -38 - 65 + 48 = -55 dBFS, the level measured in a quiet room on a
//! Waveshare ESP32-S3-ePaper-1.54 (one board, the room's sound included).
//!
//! Guesses: which analog microphone a board carries (few name it, so all are [`ANALOG_MIC_DBV`] and
//! [`ANALOG_MIC_SNR_DB`]); 3.3 V as every codec's analog supply; the noise as white up to half the
//! sample rate, where the datasheets weigh it (A) over 20 kHz. The room itself is silent. The
//! converters' own noise (an ES8311's -100 dBFS, an ES7210's -102) is left out: it lies below the
//! microphone's at the gains the drivers set, and below half a step of a 16-bit sample.
use std::collections::VecDeque;
use world::SplitMix64;

/// The sensitivity of an analog MEMS microphone, dBV at 94 dB SPL, and its signal-to-noise ratio,
/// dB(A): MEMSensing MSM381A3729H9BPC, p. 3
/// (https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/products/atom/Atomic%20Echo%20Base/MEMS.pdf).
pub const ANALOG_MIC_DBV: f32 = -38.0;
pub const ANALOG_MIC_SNR_DB: f32 = 65.0;
/// The digital counterpart, in dBFS, of a part without figures of its own: MEMSensing
/// MSM261S4030H0R, p. 3 (https://www.waveshare.com/w/upload/0/01/MSM261S4030H0R.pdf).
pub const DIGITAL_MIC_DBFS: f32 = -26.0;
pub const DIGITAL_MIC_SNR_DB: f32 = 61.0;

/// The wire of an echo reference: what an output drives at digital full scale and the board's
/// resistors between it and an ADC's input, both legs of a differential pair together.
#[derive(Clone, Copy, Debug, PartialEq, emu_snap::Snap)]
pub struct Line {
    /// the output's full scale, dBV
    pub dbv: f32,
    /// ohms in series with the input
    pub series: f32,
    /// ohms across the input (infinite: none)
    pub shunt: f32,
}

impl Line {
    /// The network most boards copy from Espressif's: 2.2k, 10k and 20k in each leg, then 4.3k across
    /// (R133 to R145 of [ESP32-S3-Korvo-2](https://dl.espressif.com/dl/schematics/SCH_ESP32-S3-KORVO-2_V3_0_20210918.pdf),
    /// sheet 3, "AEC"). Its capacitors, a band-pass around speech, are left out.
    pub const DIVIDER: (f32, f32) = (64_400.0, 4_300.0);
    /// The factor from a sample played to a sample at the input of an ADC at 0 dB, whose full
    /// scale is `full_scale_dbv` and whose input resistance is `ohms`.
    pub fn factor(&self, full_scale_dbv: f32, ohms: f32) -> f32 {
        let across = 1.0 / (1.0 / ohms + 1.0 / self.shunt);
        10f32.powf((self.dbv - full_scale_dbv) / 20.0) * across / (across + self.series)
    }
}

/// What stands between the sound and the input of a part's capture path.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mic {
    /// the signal at the path's input for a sound at 94 dB SPL, dBFS
    pub level_db: f32,
    /// the microphone's signal-to-noise ratio at that sound, dB
    pub snr_db: f32,
}

impl Mic {
    /// A digital microphone with these figures in its datasheet.
    pub const fn digital(dbfs: f32, snr_db: f32) -> Self { Mic { level_db: dbfs, snr_db } }
    /// A digital microphone no datasheet describes.
    pub const DIGITAL: Mic = Mic::digital(DIGITAL_MIC_DBFS, DIGITAL_MIC_SNR_DB);
    /// The usual analog microphone at an ADC whose full-scale input is `full_scale_dbv` (0 dBV: 1 V rms).
    pub const fn on_adc(full_scale_dbv: f32) -> Self { Mic { level_db: ANALOG_MIC_DBV - full_scale_dbv, snr_db: ANALOG_MIC_SNR_DB } }
    /// The factor for the sound, and the noise in rms steps of a 16-bit sample.
    pub fn ear(&self) -> Ear {
        let at = |db: f32| 10f32.powf(db / 20.0);
        Ear { gain: at(self.level_db), noise: 32768.0 * std::f32::consts::FRAC_1_SQRT_2 * at(self.level_db - self.snr_db) }
    }
}

/// A [`Mic`] as linear factors.
#[derive(Clone, Copy, Debug)]
pub struct Ear { gain: f32, noise: f32 }

/// The sound around the board, as the host's microphone hears it: mono samples at the host's
/// rate, read back at whatever rate the parts that listen are clocked at.
#[derive(emu_snap::Snap)]
pub struct Air {
    queue: VecDeque<i16>,
    rate: u32,
    phase: f64,
    last: i16,
    noise: SplitMix64,
}
impl Default for Air { fn default() -> Self { Air { queue: VecDeque::new(), rate: 16_000, phase: 0.0, last: 0, noise: SplitMix64::new(0) } } }
impl Air {
    /// The stream the microphones' noise is drawn from.
    pub fn seed(&mut self, noise: SplitMix64) { self.noise = noise; }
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
    /// What a microphone delivers for one sample of the sound: its signal and its noise.
    pub fn hear(&mut self, sound: i16, ear: &Ear) -> f32 {
        // four uniform draws make a bell of standard deviation 65536 * sqrt(4 / 12) steps, the same
        // on every host (no transcendental function)
        let bits = self.noise.next_u64();
        let bell = (0..4).map(|i| (bits >> (16 * i)) as u16 as i32).sum::<i32>() - 2 * 65_535;
        sound as f32 * ear.gain + bell as f32 * (ear.noise / 37_837.23)
    }
    /// Samples waiting.
    pub fn queued(&self) -> usize { self.queue.len() }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::audio::{AudioChip, AudioIn, ChipIn, Path, Port, Src};
    use std::sync::{Arc, Mutex};

    /// The level of `samples` in dBFS (a full-scale sine is 0).
    pub fn dbfs(samples: &[i16]) -> f64 {
        let power = samples.iter().map(|&s| (s as f64).powi(2)).sum::<f64>() / samples.len() as f64;
        20.0 * (power.sqrt() * 2f64.sqrt() / 32768.0).log10()
    }
    /// A 1 kHz sine at `db` dBFS, `n` samples at 16 kHz.
    pub fn sine(db: f64, n: usize) -> Vec<i16> {
        (0..n).map(|i| (32767.0 * 10f64.powf(db / 20.0) * (std::f64::consts::TAU * i as f64 / 16.0).sin()).round() as i16).collect()
    }

    /// An ES8311-like path at `gain` dB, its left input a microphone, its right slot the loopback.
    #[derive(emu_snap::Snap)]
    struct Codec(f32);
    impl AudioChip for Codec {
        fn capture(&self) -> Path { Path { on: true, muted: false, gain_db: [self.0; 2], route: [Src::Left, Src::Echo(0)], port: Port::I2S16 } }
    }
    fn hear(seed: u64, gain: f32, sound: &[i16], n: usize) -> (Vec<i16>, Vec<i16>) {
        let mut air = Air::default();
        air.seed(SplitMix64::new(seed));
        air.feed(16_000, sound);
        let out = ChipIn::new(Arc::new(Mutex::new(Codec(gain)))).capture(&mut air, 16_000, 2, n).unwrap();
        (out.iter().step_by(2).copied().collect(), out.iter().skip(1).step_by(2).copied().collect())
    }

    #[test]
    fn a_silent_room_records_the_microphone_s_noise_and_a_loopback_none() {
        let (mic, echo) = hear(1, 48.0, &[], 16_000);
        assert!((dbfs(&mic) + 55.0).abs() < 0.2, "-38 dBV - 65 dB + 48 dB: {}", dbfs(&mic));
        let mean = mic.iter().map(|&s| s as f64).sum::<f64>() / mic.len() as f64;
        assert!(mean.abs() < 1.5, "without an offset: {mean}");
        assert!(echo.iter().all(|&s| s == 0));
    }

    #[test]
    fn the_noise_repeats_from_the_seed_however_the_frames_are_asked_for() {
        assert_eq!(hear(1, 30.0, &[], 500), hear(1, 30.0, &[], 500));
        assert_ne!(hear(1, 30.0, &[], 500), hear(2, 30.0, &[], 500));
        let mut air = Air::default();
        air.seed(SplitMix64::new(1));
        let mut chip = ChipIn::new(Arc::new(Mutex::new(Codec(30.0))));
        let parts: Vec<i16> = [100, 1, 399].iter().flat_map(|&n| chip.capture(&mut air, 16_000, 2, n).unwrap()).collect();
        assert_eq!(parts.iter().step_by(2).copied().collect::<Vec<_>>(), hear(1, 30.0, &[], 500).0);
    }

    #[test]
    fn speech_at_an_arm_s_length_passes_an_es8311_at_48_db_unclipped() {
        let (heard, _) = hear(1, 48.0, &sine(-20.0, 3200), 3200);
        assert!((dbfs(&heard) + 10.0).abs() < 0.1, "-20 - 38 + 48: {}", dbfs(&heard));
        let (loud, _) = hear(1, 48.0, &sine(0.0, 3200), 3200);
        assert_eq!(loud.iter().max(), Some(&i16::MAX), "94 dB SPL is 10 dB over its full scale");
    }
}
