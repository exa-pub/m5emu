//! Sound made on a pin. Boards without a digital audio interface hang a speaker or a buzzer on
//! a GPIO (`BoardModel::speaker_pin`), and firmware makes sound there in one of four ways: a
//! PWM channel at the pitch of the note (a buzzer), a PWM channel far above hearing whose duty
//! is the waveform, the pin toggled by software at the pitch (a bit-banged tone), or the ESP32's
//! 8-bit DAC written sample by sample. This turns what the pin carries over time into PCM at a
//! fixed rate (`PinAudio`); `PinSpeaker` is that on the board's speaker pin, for every SoC: what
//! it makes goes through the part on the pin to the host.
use crate::board::BoardModel;
use std::collections::VecDeque;

pub const RATE: u32 = 22_050;
const AMPLITUDE: f64 = 9000.0;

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
    /// cycles of the clock `now` counts, a second
    cpu_hz: u64,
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
impl PinAudio {
    pub fn new(cpu_hz: u64) -> Self { PinAudio { cpu_hz, source: Source::Silent, at: 0, carry: 0, phase: 0.0, last_in: 0.0, last_out: 0.0, tail: 0, pcm: VecDeque::new(), samples: 0 } }

    /// Produce the samples up to CPU cycle `now` from what the pin carried since the last call.
    pub fn advance(&mut self, now: u64) {
        let elapsed = now.saturating_sub(self.at);
        self.at = self.at.max(now);
        if self.source == Source::Silent && self.tail == 0 { self.carry = 0; return; }
        let total = self.carry + elapsed * RATE as u64;
        let n = (total / self.cpu_hz).min(RATE as u64);               // never more than a second at once
        self.carry = total % self.cpu_hz;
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
    /// The pin's level as software drives it: high is the supply across the speaker, low none.
    pub fn level(&mut self, now: u64, high: bool) {
        self.set(now, if high { Source::Level(1.0) } else { Source::Silent });
    }
    /// The DAC on the pin was written (`None`: switched off).
    pub fn dac(&mut self, now: u64, value: Option<u8>) {
        self.set(now, value.map_or(Source::Silent, |v| Source::Level(v as f64 / 127.5 - 1.0)));
    }
    pub fn take(&mut self, now: u64) -> Vec<i16> { self.advance(now); self.pcm.drain(..).collect() }
}

/// The board's speaker or buzzer on a SoC pin (`BoardModel::speaker_pin`), and the sound the
/// SoC makes on it: PWM signals while the pin carries one, else the level software drives.
#[derive(emu_snap::Snap)]
pub struct PinSpeaker {
    pub pin: Option<u8>,
    /// the pin carries a PWM signal: software's level does not reach it
    pwm: bool,
    pub audio: PinAudio,
}

impl PinSpeaker {
    pub fn new(cpu_hz: u64) -> Self { PinSpeaker { pin: None, pwm: false, audio: PinAudio::new(cpu_hz) } }
    /// The pin the board hangs its speaker on (`BoardModel::speaker_pin`).
    pub fn attach(&mut self, board: &dyn BoardModel) { self.pin = board.speaker_pin(); }
    /// `pin` carries `signal` from cycle `now` (`BoardModel::pwm_changed`).
    pub fn pwm(&mut self, now: u64, pin: u8, signal: Option<(f64, f64)>) {
        if self.pin != Some(pin) { return; }
        self.pwm = signal.is_some();
        self.audio.pwm(now, signal);
    }
    /// GPIO output levels changed at cycle `now` (`BoardModel::gpio_output_at`).
    pub fn gpio(&mut self, now: u64, changes: &[(u8, bool)]) {
        let Some(pin) = self.pin.filter(|_| !self.pwm) else { return };
        if let Some(&(_, high)) = changes.iter().rev().find(|c| c.0 == pin) { self.audio.level(now, high); }
    }
    /// A serial line (an I2S data output) on the pin carried frames of these mean `levels`
    /// (-1..1) at `rate` a second, the last ending at cycle `now`.
    pub fn line(&mut self, now: u64, rate: u32, levels: &[f64]) {
        if rate == 0 { return; }
        let n = levels.len() as u64;
        for (k, &v) in levels.iter().enumerate() {
            let at = now.saturating_sub((n - 1 - k as u64) * self.audio.cpu_hz / rate as u64);
            self.audio.set(at, Source::Level(v));
        }
    }
    /// The sound for the host (`SocBus::take_audio`) at cycle `now`: what the I2S outputs sent
    /// (`i2s`), or, while they are silent, what the pin made, after the part on the pin
    /// (`BoardModel::i2s_output`) made of it what reaches the speaker.
    pub fn host_audio(&mut self, now: u64, i2s: Option<(Vec<i16>, u32, u8)>, board: &mut dyn BoardModel) -> Option<(Vec<i16>, u32, u8)> {
        let Some(pin) = self.pin else { return i2s };
        let mut pcm = self.audio.take(now);
        if i2s.is_some() { return i2s; }
        if pcm.is_empty() { return None; }
        board.i2s_output(pin, RATE, 1, &mut pcm);
        Some((pcm, RATE, 1))
    }
    /// The end-of-run line, for a board with a speaker on a pin.
    pub fn report(&self) -> Option<String> {
        let pin = self.pin?;
        Some(format!("[emu] speaker on GPIO{pin}: {} samples of pin audio ({:.2} s)", self.audio.samples, self.audio.samples as f64 / RATE as f64))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const CPU_HZ: u64 = 240_000_000;
    #[test]
    fn a_buzzer_tone_becomes_a_square_wave_and_stops() {
        let mut a = PinAudio::new(CPU_HZ);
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
    fn a_bit_banged_pin_is_a_square_wave_and_a_pin_held_low_is_silent() {
        let mut a = PinAudio::new(CPU_HZ);
        a.level(0, false);
        assert!(a.take(CPU_HZ / 10).is_empty(), "driven low from the start: nothing");
        let mut now = CPU_HZ / 10;
        for i in 0..200u64 { a.level(now, i % 2 == 0); now += CPU_HZ / 2000; }    // 1 kHz
        let pcm = a.take(now);
        let crossings = pcm.windows(2).filter(|w| (w[0] < 0) != (w[1] < 0)).count();
        assert!((180..=220).contains(&crossings), "{crossings} zero crossings in 0.1 s of 1 kHz");
    }

    #[test]
    fn the_speaker_pin_hears_pwm_over_software_and_yields_to_i2s() {
        let played = crate::audio::testing::Played::default();
        let mut board = crate::audio::testing::HalfVolume { pin: 3, played: played.clone() };
        let mut s = PinSpeaker::new(CPU_HZ);
        s.pin = Some(3);
        s.pwm(0, 4, Some((1000.0, 0.5)));
        s.gpio(0, &[(4, true)]);
        assert_eq!(s.host_audio(CPU_HZ / 10, None, &mut board), None, "another pin");
        s.pwm(CPU_HZ / 10, 3, Some((1000.0, 0.5)));
        s.gpio(CPU_HZ / 10, &[(3, true)]);
        let (pcm, rate, ch) = s.host_audio(CPU_HZ / 5, None, &mut board).unwrap();
        assert_eq!((pcm.len(), rate, ch), (RATE as usize / 10, RATE, 1));
        let peak = pcm.iter().map(|v| v.unsigned_abs()).max().unwrap();
        assert!((4000..=5000).contains(&peak), "the part on the pin halves it: {peak}");
        assert_eq!(played.lock().unwrap()[0].0, 3);
        let i2s = Some((vec![1, 2], 16_000, 2));
        assert_eq!(s.host_audio(CPU_HZ / 4, i2s.clone(), &mut board), i2s, "I2S first, the pin's sound dropped");
        assert_eq!(s.report().unwrap(), "[emu] speaker on GPIO3: 3307 samples of pin audio (0.15 s)");
    }

    #[test]
    fn a_serial_line_is_heard_by_its_mean_level() {
        let mut s = PinSpeaker::new(CPU_HZ);
        s.pin = Some(3);
        // 0.1 s of a 1 kHz square at 48 kHz frames, then the idle stream (half ones)
        let levels: Vec<f64> = (0..4800).map(|k| if (k / 24) % 2 == 0 { 1.0 } else { -1.0 }).collect();
        s.line(CPU_HZ / 10, 48_000, &levels);
        let pcm = s.audio.take(CPU_HZ / 10);
        let crossings = pcm.windows(2).filter(|w| (w[0] < 0) != (w[1] < 0)).count();
        assert!((180..=220).contains(&crossings), "{crossings} zero crossings in 0.1 s of 1 kHz");
        s.line(CPU_HZ, 48_000, &[0.0; 4800]);
        let rest = s.audio.take(2 * CPU_HZ);
        assert!(rest.len() <= RATE as usize / 2 && rest.last().is_some_and(|v| v.abs() < 300), "a steady level rings out to silence");
        assert!(s.audio.take(3 * CPU_HZ).is_empty());
    }

    #[test]
    fn dac_writes_are_the_waveform_and_a_resting_level_is_silence() {
        let mut a = PinAudio::new(CPU_HZ);
        let mut now = 0;
        for i in 0..2000u64 { a.dac(now, Some(if (i / 10) % 2 == 0 { 200 } else { 56 })); now += CPU_HZ / 8000; }     // 400 Hz square at 8 kHz
        let pcm = a.take(now);
        assert!(pcm.iter().any(|s| *s > 3000) && pcm.iter().any(|s| *s < -3000));
        a.dac(now, Some(128));
        let rest = a.take(now + CPU_HZ);
        assert!(rest.len() <= RATE as usize / 4);
    }
}
