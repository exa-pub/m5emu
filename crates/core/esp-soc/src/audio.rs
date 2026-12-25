//! Sound on its way from the SoC to the host's speaker.
//!
//! A transmitter's frames go to whatever the board hangs on its data line (`i2s_transmit`), and
//! what that makes of them (an amplifier switched off makes silence) is what the host hears:
//! each SoC hands it over in `SocBus::take_audio`. The machine takes it on a fixed cadence of
//! emulated time (`Speaker`), counts it for the end-of-run report and passes it to the page and
//! to the host's sinks: a WAV file (`--speaker-wav`) and the last seconds the HTTP API serves.
//!
//! The sinks hear one stream on one timeline (`Timeline`): the rate and channels of the first
//! sound, later sound at another rate resampled to it (linear interpolation) and other channel
//! counts mixed down or repeated, and silence for the time nothing plays, so that a sound sits
//! at its emulated time.
use crate::board::BoardModel;
use std::io::{Seek, SeekFrom, Write};

/// Frames a SoC's I2S transmitter (the S3's design, `esp_periph::I2s`) sent through its DMA up
/// to cycle `now`: every slot of each frame (`I2s::tx_frames`; in PDM the PCM its filter turns
/// into the PDM stream) goes to the part on the data output `pin` (when the matrix routes it to
/// one), which changes it into what reaches the speaker, and from there to the host. A buzzer
/// straight on the line (the board's `speaker` pin) hears its mean level instead
/// (`I2s::tx_line_levels`, `PinSpeaker::line`).
pub fn i2s_transmit(i2s: &mut esp_periph::I2s, bytes: &[u8], pin: Option<u8>, board: &mut dyn BoardModel, speaker: &mut crate::pinaudio::PinSpeaker, now: u64) {
    i2s.brought(bytes.len() as u32 / i2s.bytes_per_frame.max(1));
    if pin.is_some() && pin == speaker.pin {
        let levels = i2s.tx_line_levels(bytes);
        i2s.frames_out += levels.len() as u64;
        speaker.line(now, i2s.sample_rate, &levels);
        return;
    }
    let (mut samples, slots) = i2s.tx_frames(bytes);
    if samples.is_empty() { return; }
    if let Some(pin) = pin { board.i2s_output(pin, i2s.sample_rate, slots, &mut samples); }
    i2s.sent(&samples, slots);
}

/// Slots on the lines from the chip's I2S transmitters to its own receivers, where the GPIO matrix
/// loops one to the other. The two are taken to share a clock: a frame out is a frame in, its
/// slots matched by number.
#[derive(Default, emu_snap::Snap)]
pub struct I2sLoop { line: [std::collections::VecDeque<i16>; 3] }
impl I2sLoop {
    /// `from` sent `bytes` to receiver `to`, which takes `want` slots a frame (0: it stands still).
    pub fn send(&mut self, from: &esp_periph::I2s, bytes: &[u8], to: usize, want: usize) {
        let queue = &mut self.line[to];
        if want == 0 { queue.clear(); return; }
        let (samples, slots) = from.tx_frames(bytes);
        for frame in samples.chunks_exact(slots.max(1) as usize) { queue.extend((0..want).map(|n| frame.get(n).copied().unwrap_or(0))); }
        // a receiver slower than the line loses the oldest
        let excess = queue.len().saturating_sub(8192 / want * want);
        queue.drain(..excess);
    }
    /// The next `n` slots at receiver `to`.
    pub fn receive(&mut self, to: usize, n: usize) -> Vec<i16> { (0..n).map(|_| self.line[to].pop_front().unwrap_or(0)).collect() }
}

/// How often the machine takes the SoC's sound, in emulated time.
pub const PUMPS_PER_SECOND: u64 = 20;

/// What the host's speaker has played, kept with the machine so that a run loaded from a
/// snapshot reports what the uninterrupted run would.
#[derive(Default, emu_snap::Snap)]
pub struct Speaker {
    /// the bus cycle of the last take
    pub pumped_at: u64,
    /// frames by the rate they came at, in the order the rates first came
    pub frames: Vec<(u32, u64)>,
    pub peak: u16,
}

impl Speaker {
    pub fn count(&mut self, pcm: &[i16], rate: u32, channels: u8) {
        let n = (pcm.len() / channels.max(1) as usize) as u64;
        match self.frames.iter_mut().find(|f| f.0 == rate) { Some(f) => f.1 += n, None => self.frames.push((rate, n)) }
        self.peak = self.peak.max(pcm.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0));
    }
    /// The end-of-run line, when anything played.
    pub fn report(&self) -> Option<String> {
        if self.frames.iter().all(|f| f.1 == 0) { return None; }
        let seconds: f64 = self.frames.iter().map(|&(r, n)| n as f64 / r.max(1) as f64).sum();
        let rates: Vec<String> = self.frames.iter().map(|f| f.0.to_string()).collect();
        let level = if self.peak == 0 { "silent".to_string() } else { format!("peak {:.1} dBFS", 20.0 * (self.peak as f64 / 32768.0).log10()) };
        Some(format!("[emu] host speaker: {seconds:.2} s at {} Hz, {level}", rates.join(" and ")))
    }
}

/// The host's stream: the sound as it came, turned into one format on one timeline.
pub struct Timeline {
    /// the emulated second the stream starts at
    start: f64,
    /// rate and channels of the stream, from the first sound
    format: Option<(u32, u8)>,
    /// frames produced so far
    pub written: u64,
    /// the last source frame (in the stream's channels) and where the next output frame falls
    /// in source frames from the start of the next chunk (-1 ..: between it and the chunk)
    last: Vec<i16>,
    pos: f64,
}

impl Timeline {
    pub fn new(start: f64) -> Timeline { Timeline { start, format: None, written: 0, last: Vec::new(), pos: 0.0 } }
    pub fn format(&self) -> Option<(u32, u8)> { self.format }

    /// `pcm` (interleaved, `channels` a frame, at `rate`) that ended playing at emulated second
    /// `now`: the frames of silence before it, and the frames it adds to the stream.
    pub fn feed(&mut self, pcm: &[i16], rate: u32, channels: u8, now: f64) -> (u64, Vec<i16>) {
        let channels = channels.max(1);
        let n = pcm.len() / channels as usize;
        if n == 0 || rate == 0 { return (0, Vec::new()); }
        let (out_rate, out_ch) = *self.format.get_or_insert((rate, channels));
        let oc = out_ch as usize;
        // in the stream's channels: mixed down to one, or repeated
        let frames: Vec<i16> = pcm.chunks_exact(channels as usize).flat_map(|f| {
            let mono = (f.iter().map(|&s| s as i32).sum::<i32>() / f.len() as i32) as i16;
            (0..oc).map(move |c| if oc == 1 { mono } else { f[c.min(f.len() - 1)] })
        }).collect();
        // silence up to where this sound began, when it began more than 50 ms after the stream's end
        let began = ((now - n as f64 / rate as f64 - self.start).max(0.0) * out_rate as f64).round() as u64;
        let mut silence = 0;
        if began > self.written + out_rate as u64 / 20 || self.last.is_empty() {
            silence = began.saturating_sub(self.written);
            self.written += silence;
            self.last = vec![0; oc];
            self.pos = 0.0;
        }
        let mut out = Vec::with_capacity((n as f64 / step_of(rate, out_rate)) as usize * oc + oc);
        // linear interpolation from the source rate to the stream's
        let step = step_of(rate, out_rate);
        let at = |i: isize, c: usize| if i < 0 { self.last[c] } else { frames[i as usize * oc + c] };
        let mut pos = self.pos;
        while pos <= (n - 1) as f64 {
            let i = pos.floor() as isize;
            let f = pos - i as f64;
            for c in 0..oc {
                let (a, b) = (at(i, c) as f64, if i + 1 < n as isize { at(i + 1, c) as f64 } else { at(i, c) as f64 });
                out.push((a + (b - a) * f).round() as i16);
            }
            pos += step;
        }
        self.pos = pos - n as f64;
        self.last = frames[(n - 1) * oc..].to_vec();
        self.written += (out.len() / oc) as u64;
        (silence, out)
    }

    /// Frames of silence from the stream's end to emulated second `now` (the end of the run).
    pub fn until(&mut self, now: f64) -> u64 {
        let Some((rate, _)) = self.format else { return 0 };
        let end = ((now - self.start).max(0.0) * rate as f64).round() as u64;
        let n = end.saturating_sub(self.written);
        self.written += n;
        n
    }
}

fn step_of(rate: u32, out_rate: u32) -> f64 { rate as f64 / out_rate as f64 }

/// The 44-byte header of a 16-bit PCM WAV file holding `frames` frames.
pub fn wav_header(rate: u32, channels: u8, frames: u64) -> [u8; 44] {
    let ch = channels.max(1) as u32;
    let data = (frames * 2 * ch as u64).min(u32::MAX as u64 - 36) as u32;
    let mut h = [0u8; 44];
    let mut put = |at: usize, b: &[u8]| h[at..at + b.len()].copy_from_slice(b);
    put(0, b"RIFF"); put(4, &(36 + data).to_le_bytes()); put(8, b"WAVEfmt "); put(16, &16u32.to_le_bytes());
    put(20, &1u16.to_le_bytes()); put(22, &(ch as u16).to_le_bytes()); put(24, &rate.to_le_bytes());
    put(28, &(rate * 2 * ch).to_le_bytes()); put(32, &(2 * ch as u16).to_le_bytes()); put(34, &16u16.to_le_bytes());
    put(36, b"data"); put(40, &data.to_le_bytes());
    h
}

/// A WAV file of the host's stream (`--speaker-wav`), its header kept true after every write so
/// that a run cut short leaves a file that plays.
pub struct WavFile {
    file: std::fs::File,
    pub path: String,
    frames: u64,
}

impl WavFile {
    pub fn create(path: &str) -> std::io::Result<WavFile> {
        let mut file = std::fs::File::create(path)?;
        file.write_all(&wav_header(16_000, 1, 0))?;
        Ok(WavFile { file, path: path.to_string(), frames: 0 })
    }
    /// `silence` frames, then `samples` (frames of the stream, in its format).
    pub fn append(&mut self, rate: u32, channels: u8, silence: u64, samples: &[i16]) -> std::io::Result<()> {
        let ch = channels.max(1) as u64;
        let zeros = [0u8; 1 << 14];
        let mut left = silence * ch * 2;
        while left > 0 { let k = left.min(zeros.len() as u64) as usize; self.file.write_all(&zeros[..k])?; left -= k as u64; }
        let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
        self.file.write_all(&bytes)?;
        self.frames += silence + samples.len() as u64 / ch;
        self.file.seek(SeekFrom::Start(0))?;
        self.file.write_all(&wav_header(rate, channels, self.frames))?;
        self.file.seek(SeekFrom::End(0))?;
        Ok(())
    }
}

/// For the SoCs' tests of their audio outputs.
#[doc(hidden)]
pub mod testing {
    use std::sync::{Arc, Mutex};
    /// What reached the board's audio outputs: pin, rate, channels and the samples as sent.
    pub type Played = Arc<Mutex<Vec<(u8, u32, u8, Vec<i16>)>>>;
    /// A board with an amplifier at half volume on `pin`, recording what every output line carries.
    #[derive(emu_snap::Snap)]
    pub struct HalfVolume { pub pin: u8, pub played: Played }
    impl crate::board::BoardModel for HalfVolume {
        fn name(&self) -> &'static str { "half-volume" }
        fn i2s_output(&mut self, pin: u8, rate: u32, channels: u8, samples: &mut [i16]) {
            self.played.lock().unwrap().push((pin, rate, channels, samples.to_vec()));
            if pin == self.pin { for s in samples { *s /= 2; } }
        }
    }
    /// The stereo 16-bit frames a test transmits, as the board hears them.
    pub const FRAMES: [i16; 8] = [1000, -1, 2000, -2, 3000, -3, 4000, -4];
    /// `FRAMES` as the DMA reads them.
    pub fn frame_bytes() -> Vec<u8> { FRAMES.iter().flat_map(|s| s.to_le_bytes()).collect() }
    /// An I2S transmitter (the S3's design) set up for `FRAMES`: 16-bit stereo, both slots
    /// active (TX_CONF1 BITS_MOD 15, TX_TDM_CTRL two slots enabled), TX_START, at 16 kHz.
    pub fn start_16k_stereo(i2s: &mut esp_periph::I2s) {
        let moved = i2s.layout != esp_periph::i2s::I2sLayout::S3;
        i2s.write(0x2c, if moved { 15 << 14 } else { 15 << 13 });
        i2s.write(0x54, (1 << 16) | 3);
        i2s.write(0x24, if moved { (6 << 21) | (1 << 2) } else { 1 << 2 });
        i2s.sample_rate = 16_000;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stream_keeps_its_first_format_and_its_timeline() {
        let mut t = Timeline::new(0.0);
        // 10 ms at 16 kHz that ended at 1.01 s: a second of silence first
        let (silence, out) = t.feed(&[1000; 160], 16_000, 1, 1.01);
        assert_eq!((silence, out, t.format()), (16_000, vec![1000; 160], Some((16_000, 1))));
        // straight after it: no gap; stereo mixed down
        assert_eq!(t.feed(&[100, 300, 100, 300], 16_000, 2, 1.0101), (0, vec![200, 200]));
        // twice the rate: every other sample
        assert_eq!(t.feed(&[0, 10, 20, 30, 40, 50, 60, 70], 32_000, 1, 1.0104), (0, vec![0, 20, 40, 60]));
        // half the rate: interpolated, and joined to the next sound
        assert_eq!(t.feed(&[100, 200], 8_000, 1, 1.0107), (0, vec![100, 150, 200]));
        assert_eq!(t.feed(&[300], 8_000, 1, 1.0108), (0, vec![250, 300]));
        assert_eq!(t.until(1.02) + 16_171, 16_320, "silence to the end of the run");
        assert_eq!(t.written, 16_320);
    }

    #[test]
    fn a_mono_stream_repeated_into_a_stereo_one() {
        let mut t = Timeline::new(2.0);
        assert_eq!(t.feed(&[5, 6], 1000, 2, 2.001), (0, vec![5, 6]));
        assert_eq!(t.feed(&[7], 1000, 1, 2.002), (0, vec![7, 7]));
    }

    #[test]
    fn the_wav_file_is_whole_after_every_write() {
        let path = std::env::temp_dir().join(format!("m5emu-speaker-{}.wav", std::process::id()));
        let mut w = WavFile::create(path.to_str().unwrap()).unwrap();
        w.append(22_050, 2, 1, &[1, -1, 2, -2]).unwrap();
        let f = std::fs::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(crate::machine::wav_pcm16(&f), Ok((22_050, vec![0, 0, 0])), "silence, then two stereo frames, mixed down by the reader");
        assert_eq!(&f[40..44], &12u32.to_le_bytes());
        assert_eq!(f.len(), 56);
    }

    #[test]
    fn the_report_names_every_rate() {
        let mut s = Speaker::default();
        assert_eq!(s.report(), None);
        s.count(&[0; 16_000], 16_000, 1);
        s.count(&[16_384, 0, 0, 0], 24_000, 2);
        assert_eq!(s.report().unwrap(), "[emu] host speaker: 1.00 s at 16000 and 24000 Hz, peak -6.0 dBFS");
    }
}
