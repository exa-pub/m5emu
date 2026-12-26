//! Audio chips between the SoC's I2S port and the speaker or microphone: codecs, DACs and ADCs
//! with an I2C register file, smart amplifiers, and the bus-less I2S amplifiers and microphones.
//!
//! Each chip implements [`AudioChip`]: what its registers (or pins) make of the samples that pass
//! through it, as a [`Path`] per direction. That is the small internal interface the board's
//! audio source and sink connect to: [`Path::play`] changes the SoC's interleaved samples in
//! place as the chip's playback side does, [`Path::capture`] makes the frames the chip's
//! capture side puts on its data line from the sound at its inputs. The chips themselves move
//! no samples and know no board.
//!
//! The board's side is [`AudioIn`] (a part that drives an I2S data input from the sound around
//! the board, [`Air`], heard through a microphone, [`Mic`]) and [`AudioOut`] (a part that turns the SoC's samples into sound). A part
//! with its own model of the board side implements them directly (ES7210, AW88298); any
//! [`AudioChip`] gets them through [`ChipIn`] and [`ChipOut`], so that what its registers and
//! pins say — gain, mute, route, power, an amplifier's enable — applies to what the page hears
//! and plays. Samples are 16-bit PCM whatever the word length on the wire: a 24- or 32-bit slot
//! carries the same value in its upper bits, which is what the SoC's receiver keeps.
pub mod air;
pub mod aw8737a;
pub mod aw87559;
pub mod aw88298;
pub mod es7210;
pub mod es7243e;
pub mod es8156;
pub mod es8311;
pub mod es8374;
pub mod es8388;
pub mod es8389;
pub mod i2s_amp;
pub mod i2s_mic;
pub mod ics_43434;
pub mod inmp441;
pub mod max98357a;
pub mod mp34dt05_a;
pub mod msm261d4030h1cpm;
pub mod msm261dhp006;
pub mod msm261s4030h0r;
pub mod ns4150b;
pub mod ns4168;
pub mod pcm5100a;
pub mod pcm5101a;
pub mod pcm5102a;
pub mod pcm5122;
pub mod pdm_mic;
pub mod sph0645lm4h_b;
pub mod spm1423;
pub mod tas2780;
pub mod tas5805m;
pub mod tlv320aic3104;
pub mod tlv320aic3204;
pub mod tpa6211a1;

pub use air::{Air, Line, Mic};

/// How a serial audio port frames its words.
#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub enum Framing {
    /// Philips I2S: MSB one bit clock after the LRCK edge, left while LRCK is low.
    I2s,
    LeftJustified,
    RightJustified,
    /// DSP/PCM mode A: a short frame sync, MSB on the second bit clock after it.
    DspA,
    /// DSP/PCM mode B: MSB on the first bit clock after the frame sync.
    DspB,
    /// Time-division multiplexed slots after one frame sync.
    Tdm,
    /// One-bit pulse density modulation on a clock, no word clock.
    Pdm,
}

/// The serial port of a path as the chip is set up: framing, data word length, who drives
/// the clocks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub struct Port {
    pub framing: Framing,
    /// valid bits per sample word
    pub bits: u8,
    /// the chip drives BCLK and LRCK
    pub master: bool,
}

impl Port {
    pub const I2S16: Port = Port { framing: Framing::I2s, bits: 16, master: false };
}

/// What feeds one output channel of a path.
#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub enum Src {
    /// the left input channel: the left I2S slot for playback, input 1 (left microphone) for capture
    Left,
    Right,
    /// (left + right) / 2
    Mix,
    /// silence: the channel is not driven, or carries zeros
    Zero,
    /// the playback signal of the same chip on that output (an echo reference): the left
    /// (`Echo(0)`) or right (`Echo(1)`) channel after the DAC's gain
    Echo(u8),
}

/// One direction of a chip's audio path, decoded from its registers.
///
/// Playback: I2S frames come in, `route[i]` says which slot feeds output `i` (speaker or line
/// out; a mono part drives output 0 only and routes `Zero` to output 1), `gain_db[i]` is what
/// the chip does to it from the digital sample to the output in decibels (digital volume plus
/// analog stages; 0 is full scale out for full scale in). Capture: the analog or digital
/// inputs come in, `route[i]` says what goes into I2S slot `i`, `gain_db[i]` is from the
/// input to the sample (a full-scale input at 0 dB is a full-scale sample).
#[derive(Clone, Copy, Debug, PartialEq, emu_snap::Snap)]
pub struct Path {
    /// converters, clocks and the analog stages of the path are powered
    pub on: bool,
    /// a mute bit is set: the path runs but carries silence
    pub muted: bool,
    pub gain_db: [f32; 2],
    pub route: [Src; 2],
    pub port: Port,
}

impl Path {
    /// A path the chip does not have, or one that is powered down.
    pub const OFF: Path = Path { on: false, muted: false, gain_db: [0.0; 2], route: [Src::Zero; 2], port: Port::I2S16 };

    /// The path passes sound.
    pub fn live(&self) -> bool { self.on && !self.muted }

    /// Linear gain of output channel `i` (0 when the path does not pass sound).
    pub fn scale(&self, i: usize) -> f32 {
        if !self.live() { return 0.0; }
        10f32.powf(self.gain_db[i] / 20.0)
    }

    /// One frame through the path: `input` is the (left, right) pair on the path's input side,
    /// `echo` the chip's playback output for `Src::Echo`. Saturates like the converters do.
    pub fn frame(&self, input: (f32, f32), echo: (i16, i16)) -> (i16, i16) {
        let pick = |s: Src| -> f32 {
            match s {
                Src::Left => input.0,
                Src::Right => input.1,
                Src::Mix => (input.0 + input.1) / 2.0,
                Src::Zero => 0.0,
                Src::Echo(0) => echo.0 as f32,
                Src::Echo(_) => echo.1 as f32,
            }
        };
        let out = |i: usize| -> i16 {
            // an echo reference is taken after the playback gain, not through this path's gain
            let g = if matches!(self.route[i], Src::Echo(_)) { if self.live() { 1.0 } else { 0.0 } } else { self.scale(i) };
            (pick(self.route[i]) * g).round().clamp(i16::MIN as f32, i16::MAX as f32) as i16
        };
        (out(0), out(1))
    }
}

impl Path {
    /// What reaches the outputs of interleaved samples, `channels` per frame, changed in place:
    /// a mono stream feeds both inputs and keeps output 0; in a stereo stream output 1 of a mono
    /// part is silent; slots beyond the second pass unchanged.
    pub fn play(&self, channels: u8, samples: &mut [i16]) {
        match channels {
            1 => for s in samples.iter_mut() { *s = self.frame((*s as f32, *s as f32), (0, 0)).0; },
            _ => {
                let ch = channels as usize;
                for f in samples.chunks_mut(ch) {
                    if f.len() < 2 { continue; }
                    let (l, r) = self.frame((f[0] as f32, f[1] as f32), (0, 0));
                    f[0] = l;
                    f[1] = r;
                }
            }
        }
    }
    /// The frames the capture side puts on its data line: `slots` interleaved samples per frame
    /// (the first two carry the path's channels, further slots are 0), from `input` frames at the
    /// inputs (left microphone, right microphone) and the chip's own playback output `echo` for
    /// `Src::Echo` (zeros when shorter).
    pub fn capture(&self, input: &[(f32, f32)], echo: &[(i16, i16)], slots: u8) -> Vec<i16> {
        let slots = slots.max(1) as usize;
        let mut out = Vec::with_capacity(input.len() * slots);
        for (i, &x) in input.iter().enumerate() {
            let (l, r) = self.frame(x, echo.get(i).copied().unwrap_or((0, 0)));
            out.push(l);
            if slots > 1 { out.push(r); }
            out.extend(std::iter::repeat_n(0, slots.saturating_sub(2)));
        }
        out
    }
}

/// The audio side of a chip, as the board sees it. A chip without a direction keeps the
/// default `Path::OFF`.
pub trait AudioChip: emu_snap::Snap {
    /// I2S in, speaker or line out.
    fn playback(&self) -> Path { Path::OFF }
    /// Microphone or line in, I2S out.
    fn capture(&self) -> Path { Path::OFF }
    /// What stands before the capture side's inputs where a board wires a microphone: by default
    /// an analog one at an ADC that takes 1 V rms (AVDD / 3.3), as most of the codecs here do.
    fn microphone(&self) -> Mic { Mic::on_adc(0.0) }
    /// The first output at digital full scale and 0 dB, dBV: by default AVDD / 3.3 V rms.
    fn line_out_dbv(&self) -> f32 { 0.0 }
    /// The chip's reset (or power-down) pin: asserted, the chip returns to its reset state.
    fn set_reset(&mut self, _asserted: bool) {}
}
emu_snap::snap_dyn!(dyn AudioChip, dyn AudioChip + Send);

/// Gain of a register step scale: `(code - zero) * step` decibels.
pub(crate) fn steps_db(code: u8, zero: u8, step: f32) -> f32 { (code as f32 - zero as f32) * step }

/// A flat file of 8-bit registers behind the usual pointer, with reset defaults. Reads and
/// writes continue at the next register (auto-increment; whether a chip does that over I2C is
/// noted per chip).
#[derive(Clone, emu_snap::Snap)]
pub(crate) struct Regs {
    pub r: [u8; 256],
    defaults: &'static [(u8, u8)],
    pub p: crate::RegPtr,
}

impl Regs {
    pub fn new(defaults: &'static [(u8, u8)]) -> Self {
        let mut s = Regs { r: [0; 256], defaults, p: crate::RegPtr::default() };
        s.reset();
        s
    }
    pub fn reset(&mut self) {
        self.r = [0; 256];
        for &(a, v) in self.defaults { self.r[a as usize] = v; }
    }
    pub fn get(&self, a: u8) -> u8 { self.r[a as usize] }
    pub fn bit(&self, a: u8, b: u8) -> bool { self.r[a as usize] >> b & 1 != 0 }
}

/// A paged register file (the TI parts): 128 registers per page, register 0 of every page
/// selects the page; with books (TAS58xx), register 0x7F of page 0 selects the book. The
/// pointer wraps within the page after register 127.
#[derive(Clone, emu_snap::Snap)]
pub(crate) struct Paged {
    pages: std::collections::HashMap<u16, [u8; 128]>,
    defaults: &'static [(u8, u8, u8)],
    pub page: u8,
    pub book: u8,
    books: bool,
    pub p: crate::RegPtr,
}

impl Paged {
    /// `defaults`: (page, register, value) of book 0.
    pub fn new(defaults: &'static [(u8, u8, u8)], books: bool) -> Self {
        let mut s = Paged { pages: Default::default(), defaults, page: 0, book: 0, books, p: crate::RegPtr::default() };
        s.reset();
        s
    }
    pub fn reset(&mut self) {
        self.pages.clear();
        self.page = 0;
        self.book = 0;
        for &(pg, r, v) in self.defaults { self.pages.entry(pg as u16).or_insert([0; 128])[r as usize & 0x7F] = v; }
    }
    fn key(&self, pg: u8) -> u16 { (self.book as u16) << 8 | pg as u16 }
    /// Register `r` of page `pg` in the current book.
    pub fn get(&self, pg: u8, r: u8) -> u8 {
        if r & 0x7F == 0 { return self.page; }
        if self.books && pg == 0 && r == 0x7F { return self.book; }
        self.pages.get(&self.key(pg)).map(|p| p[r as usize & 0x7F]).unwrap_or(0)
    }
    pub fn bit(&self, pg: u8, r: u8, b: u8) -> bool { self.get(pg, r) >> b & 1 != 0 }
    /// Store a value as the chip does: register 0 selects the page, 0x7F of page 0 the book.
    pub fn set(&mut self, r: u8, v: u8) {
        let r = r & 0x7F;
        if r == 0 { self.page = v; return; }
        if self.books && self.page == 0 && r == 0x7F { self.book = v; return; }
        let k = self.key(self.page);
        self.pages.entry(k).or_insert([0; 128])[r as usize] = v;
    }
    pub fn next(&mut self) { self.p.ptr = (self.p.ptr & 0x80) | (self.p.ptr.wrapping_add(1) & 0x7F); }
}

/// A part that drives an I2S data line from what its microphones hear.
pub trait AudioIn: Send + emu_snap::Snap {
    /// `frames` frames of `slots` interleaved samples at `rate` (the SoC clocks the line), from
    /// the sound in `air`. `None` while the part does not drive its output.
    fn capture(&mut self, air: &mut Air, rate: u32, slots: u8, frames: usize) -> Option<Vec<i16>>;
    /// The same, where the board also feeds the part what its speaker path plays (an echo
    /// reference): `reference` holds that signal for the frames, one sample each (zeros where
    /// nothing was played). The inputs the board wires to it are `set_reference_inputs`; a part
    /// with an internal loopback of its own playback takes it there too. Others ignore it.
    fn capture_with_reference(&mut self, air: &mut Air, rate: u32, slots: u8, frames: usize, _reference: &[i16]) -> Option<Vec<i16>> {
        self.capture(air, rate, slots, frames)
    }
    /// The board wires the analog inputs in `mask` to the speaker path instead of microphones
    /// (bit n = the part's input n + 1 in its own numbering: MIC1..MIC4 of an ES7210, left and
    /// right of a stereo codec), through `line`.
    fn set_reference_inputs(&mut self, _mask: u8, _line: Line) {}
    /// The inputs `set_reference_inputs` wired.
    fn reference_inputs(&self) -> u8 { 0 }
    /// The width of the slots when the part sends a TDM frame (several slots one after another
    /// in each word-select period), for a SoC whose receiver takes the frame as wider words; `None`
    /// while it sends a standard left/right frame.
    fn tdm_slot_bits(&self) -> Option<u8> { None }
    /// The part's supply came or went; losing it resets the part.
    fn set_powered(&mut self, _on: bool) {}
}
emu_snap::snap_dyn!(dyn AudioIn, dyn AudioIn + Send);

/// A part that turns the samples the SoC sends on an I2S data line into sound.
pub trait AudioOut: Send + emu_snap::Snap {
    /// What reaches the speaker of `samples` (interleaved, `channels` per frame, at `rate`):
    /// changed in place by the part's volume, mute and power.
    fn play(&mut self, rate: u32, channels: u8, samples: &mut [i16]);
    /// `play`, also appending to `tap` what the first part on the line drives on its first
    /// output, one sample a frame: the codec's DAC output, before any amplifier after it (where
    /// boards take their echo reference). A single part taps its own output.
    fn play_tapped(&mut self, rate: u32, channels: u8, samples: &mut [i16], tap: &mut Vec<i16>) {
        self.play(rate, channels, samples);
        tap.extend(samples.chunks(channels.max(1) as usize).map(|f| f[0]));
    }
    /// What a full-scale sample of `tap` is on that output, dBV.
    fn line_out_dbv(&self) -> f32 { 0.0 }
    /// The part's supply came or went (or its reset line was asserted); losing it resets the part.
    fn set_powered(&mut self, _on: bool) {}
}
emu_snap::snap_dyn!(dyn AudioOut, dyn AudioOut + Send);

/// Scale a sample by `gain`, clipping at full scale.
pub fn scaled(sample: i16, gain: f64) -> i16 { (sample as f64 * gain).round().clamp(i16::MIN as f64, i16::MAX as f64) as i16 }
/// The input of a codec a board wires a reference to, 0 dB: AVDD / 3.3 V rms into 20 kohm, the
/// ES8388's (datasheet, 8.3), the only [`ChipIn`] with one so far.
const LINE_IN_DBV: f32 = 0.0;
const LINE_IN_OHMS: f32 = 20_000.0;

/// The factor of a gain in decibels.
pub fn db(gain: f64) -> f64 { 10f64.powf(gain / 20.0) }

/// An [`AudioChip`]'s capture path on an I2S data input: the sound around the board reaches its
/// inputs (both microphones hear the same mono sound, each with its own noise, unless the board
/// wires an input to the speaker path: `set_reference_inputs`, bit 0 left, bit 1 right), and the
/// frames its registers
/// make of it go to the SoC. The chip's internal loopback (`Src::Echo`) carries the reference
/// the board passes, which for a chip that also plays is its own DAC output; without one it is
/// silent.
#[derive(emu_snap::Snap)]
pub struct ChipIn<T: AudioChip + Send>(pub std::sync::Arc<std::sync::Mutex<T>>, bool, u8, Line);
impl<T: AudioChip + Send> ChipIn<T> {
    pub fn new(chip: std::sync::Arc<std::sync::Mutex<T>>) -> Self { ChipIn(chip, true, 0, Line { dbv: 0.0, series: 0.0, shunt: f32::INFINITY }) }
    fn convert(&mut self, air: &mut Air, rate: u32, slots: u8, frames: usize, reference: &[i16]) -> Option<Vec<i16>> {
        if !self.1 { return None; }
        let (path, ear) = { let chip = self.0.lock().unwrap(); (chip.capture(), chip.microphone().ear()) };
        // a powered-down capture side does not drive its data line
        if !path.on { return None; }
        let r = |i: usize| reference.get(i).copied().unwrap_or(0);
        let wire = self.3.factor(LINE_IN_DBV, LINE_IN_OHMS);
        let mask = self.2;
        let sound = air.take(rate, frames);
        let mut input = |ch: u8, i: usize, s: i16| if mask & (1 << ch) != 0 { r(i) as f32 * wire } else { air.hear(s, &ear) };
        let input: Vec<(f32, f32)> = sound.into_iter().enumerate().map(|(i, s)| (input(0, i, s), input(1, i, s))).collect();
        let echo: Vec<(i16, i16)> = (0..reference.len()).map(|i| (r(i), r(i))).collect();
        Some(path.capture(&input, &echo, slots))
    }
}
impl<T: AudioChip + Send> AudioIn for ChipIn<T> {
    fn capture(&mut self, air: &mut Air, rate: u32, slots: u8, frames: usize) -> Option<Vec<i16>> { self.convert(air, rate, slots, frames, &[]) }
    fn capture_with_reference(&mut self, air: &mut Air, rate: u32, slots: u8, frames: usize, reference: &[i16]) -> Option<Vec<i16>> {
        self.convert(air, rate, slots, frames, reference)
    }
    fn set_reference_inputs(&mut self, mask: u8, line: Line) { (self.2, self.3) = (mask & 3, line); }
    fn reference_inputs(&self) -> u8 { self.2 }
    /// Without supply the part is held in reset; it comes back in its reset state.
    fn set_powered(&mut self, on: bool) { self.1 = on; self.0.lock().unwrap().set_reset(!on); }
}

/// An [`AudioChip`]'s playback path on an I2S data output: what reaches the speaker is what its
/// route, gain, mute and power make of the SoC's samples. `set_powered` is the part's supply or
/// its enable (shutdown) pin as the board's wiring decides.
#[derive(emu_snap::Snap)]
pub struct ChipOut<T: AudioChip + Send>(pub std::sync::Arc<std::sync::Mutex<T>>, bool, Vec<std::sync::Arc<std::sync::Mutex<dyn AudioChip + Send>>>);
impl<T: AudioChip + Send> ChipOut<T> {
    pub fn new(chip: std::sync::Arc<std::sync::Mutex<T>>) -> Self { ChipOut(chip, true, Vec::new()) }
    /// A part on the analog side of the chip's output (an amplifier after a codec's DAC): what
    /// the chip plays passes through its playback path too. The parts after it have supplies and
    /// enables of their own, which the board's wiring drives through the part (`set_powered`
    /// does not reach them).
    pub fn then<A: AudioChip + Send + 'static>(mut self, part: std::sync::Arc<std::sync::Mutex<A>>) -> Self { self.2.push(part); self }
    /// `then` for a part held as a trait object.
    pub fn then_shared(mut self, part: std::sync::Arc<std::sync::Mutex<dyn AudioChip + Send>>) -> Self { self.2.push(part); self }
}
impl<T: AudioChip + Send> AudioOut for ChipOut<T> {
    fn line_out_dbv(&self) -> f32 { self.0.lock().unwrap().line_out_dbv() }
    fn play(&mut self, rate: u32, channels: u8, samples: &mut [i16]) { self.play_tapped(rate, channels, samples, &mut Vec::new()) }
    fn play_tapped(&mut self, _rate: u32, channels: u8, samples: &mut [i16], tap: &mut Vec<i16>) {
        if !self.1 { samples.fill(0); }
        else { self.0.lock().unwrap().playback().play(channels, samples); }
        tap.extend(samples.chunks(channels.max(1) as usize).map(|f| f[0]));
        if !self.1 { return; }
        for part in &self.2 {
            // after a mono part, output 0 carries the sound; the next part's left input takes it
            let path = part.lock().unwrap().playback();
            path.play(channels, samples);
        }
    }
    fn set_powered(&mut self, on: bool) { self.1 = on; self.0.lock().unwrap().set_reset(!on); }
}

#[cfg(test)]
pub(crate) mod test_bus {
    //! A driver's-eye view of an I2C chip: single-register writes and reads as the
    //! reference drivers issue them (`reg, value` and `reg, repeated start, read`).
    use esp_periph::i2c::I2cDevice;
    pub fn wr<D: I2cDevice>(d: &mut D, reg: u8, v: u8) { assert!(d.start(false)); d.write(reg); d.write(v); d.stop(); }
    #[allow(dead_code)]
    pub fn wr_n<D: I2cDevice>(d: &mut D, reg: u8, vs: &[u8]) { assert!(d.start(false)); d.write(reg); for &v in vs { d.write(v); } d.stop(); }
    pub fn rd<D: I2cDevice>(d: &mut D, reg: u8) -> u8 { assert!(d.start(false)); d.write(reg); d.start(true); let v = d.read(); d.stop(); v }
    /// `reg |= set` after `reg &= !clear`, read-modify-write as the drivers do it.
    pub fn update<D: I2cDevice>(d: &mut D, reg: u8, clear: u8, set: u8) { let v = rd(d, reg); wr(d, reg, (v & !clear) | set); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_applies_route_gain_and_mute() {
        let mut p = Path { on: true, muted: false, gain_db: [0.0, -6.0206], route: [Src::Right, Src::Left], port: Port::I2S16 };
        assert_eq!(p.frame((1000.0, -2000.0), (0, 0)), (-2000, 500));
        p.route = [Src::Mix, Src::Echo(1)];
        assert_eq!(p.frame((1000.0, 3000.0), (7, 9)), (2000, 9), "echo is not scaled again");
        p.gain_db = [40.0, 0.0];
        assert_eq!(p.frame((1000.0, 1000.0), (0, 0)).0, i16::MAX, "saturates");
        p.muted = true;
        assert_eq!(p.frame((1000.0, 1000.0), (0, 0)).0, 0);
        assert!(!Path::OFF.live());
    }

    #[test]
    fn play_and_capture_move_interleaved_samples() {
        let p = Path { on: true, muted: false, gain_db: [0.0; 2], route: [Src::Right, Src::Zero], port: Port::I2S16 };
        let mut s = [1, 2, 3, 4];
        p.play(2, &mut s);
        assert_eq!(s, [2, 0, 4, 0]);
        let mut m = [5, 6];
        p.play(1, &mut m);
        assert_eq!(m, [5, 6], "mono feeds both inputs");
        let c = Path { route: [Src::Left, Src::Echo(0)], ..p };
        assert_eq!(c.capture(&[(7.0, 8.0), (9.0, 10.0)], &[(1, 0)], 4), [7, 1, 0, 0, 9, 0, 0, 0]);
    }

    /// A chip whose paths are what the test sets.
    #[derive(emu_snap::Snap)]
    struct Fixed(Path, Path);
    impl AudioChip for Fixed {
        fn playback(&self) -> Path { self.0 }
        fn capture(&self) -> Path { self.1 }
    }

    #[test]
    fn the_tap_is_the_codec_s_output_before_the_amplifier() {
        use std::sync::{Arc, Mutex};
        let dac = Path { on: true, muted: false, gain_db: [-6.0206, 0.0], route: [Src::Left, Src::Zero], port: Port::I2S16 };
        let pa = Arc::new(Mutex::new(ns4150b::Ns4150b::new()));
        let mut chain = ChipOut::new(Arc::new(Mutex::new(Fixed(dac, Path::OFF)))).then(pa);
        let (mut s, mut tap) = ([1000i16, 7, -2000, 7], Vec::new());
        chain.play_tapped(16_000, 2, &mut s, &mut tap);
        assert_eq!(s, [0, 0, 0, 0], "the amplifier is off");
        assert_eq!(tap, [500, -1000], "the codec's output still carries the sound");
    }

    #[test]
    fn a_codec_s_inputs_wired_to_the_speaker_and_its_internal_loopback() {
        use std::sync::{Arc, Mutex};
        let adc = Path { on: true, muted: false, gain_db: [30.0; 2], route: [Src::Left, Src::Right], port: Port::I2S16 };
        let slots = |s: &[i16]| -> (Vec<i16>, Vec<i16>) { (s.iter().step_by(2).copied().collect(), s.iter().skip(1).step_by(2).copied().collect()) };
        // -38 + 30 dB of 10000, within five standard deviations of the microphone's noise
        let voice = |s: &[i16]| s.iter().all(|v| (v - 3981).abs() < 30);
        let mut inp = ChipIn::new(Arc::new(Mutex::new(Fixed(Path::OFF, adc))));
        let mut air = Air::default();
        air.feed(16_000, &[10_000; 8]);
        inp.set_reference_inputs(2, Line { dbv: -30.0, series: 0.0, shunt: f32::INFINITY });
        assert_eq!(inp.reference_inputs(), 2);
        let (left, right) = slots(&inp.capture_with_reference(&mut air, 16_000, 2, 2, &[-300, -400]).unwrap());
        assert!(voice(&left), "{left:?}");
        assert_eq!(right, [-300, -400], "the right input hears the speaker");
        // the ES8311's ADCL + DAC loopback (reg 0x44 = 0x58)
        let looped = Path { route: [Src::Left, Src::Echo(0)], ..adc };
        let mut inp = ChipIn::new(Arc::new(Mutex::new(Fixed(Path::OFF, looped))));
        let (left, right) = slots(&inp.capture_with_reference(&mut air, 16_000, 2, 2, &[-300, -400]).unwrap());
        assert!(voice(&left), "{left:?}");
        assert_eq!(right, [-300, -400], "the loopback slot carries the DAC");
        assert_eq!(slots(&inp.capture(&mut air, 16_000, 2, 1).unwrap()).1, [0], "nothing played: silence");
    }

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

    #[test]
    fn a_codec_s_registers_shape_what_the_board_hears_and_plays() {
        use std::sync::{Arc, Mutex};
        let amp = Arc::new(Mutex::new(i2s_amp::I2sAmp::new(i2s_amp::Variant::Max98357a, Src::Left)));
        let mut out = ChipOut::new(amp.clone());
        let mut s = [1000i16, 2000, -3000, 4000];
        out.play(48_000, 2, &mut s);
        assert_eq!(s, [1000, 0, -3000, 0], "a mono amplifier plays its slot on its one speaker");
        amp.lock().unwrap().set_enable(false);
        let mut s = [1000i16, 2000];
        out.play(48_000, 2, &mut s);
        assert_eq!(s, [0, 0], "its enable pin low: silence");
        amp.lock().unwrap().set_enable(true);
        out.set_powered(false);
        let mut s = [1000i16, 2000];
        out.play(48_000, 2, &mut s);
        assert_eq!(s, [0, 0], "without supply: silence");
        out.set_powered(true);
        let mut s = [1000i16, 2000];
        out.play(48_000, 2, &mut s);
        assert_eq!(s, [1000, 0], "supplied again, out of reset with its enable released");

        // a codec's DAC and the amplifier after it: both must pass the sound
        let codec = Arc::new(Mutex::new(i2s_amp::I2sAmp::new(i2s_amp::Variant::Max98357a, Src::Right)));
        let pa = Arc::new(Mutex::new(ns4150b::Ns4150b::new()));
        let mut chain = ChipOut::new(codec).then(pa.clone());
        let mut s = [1000i16, 2000];
        chain.play(48_000, 2, &mut s);
        assert_eq!(s, [0, 0], "the amplifier's CTRL low: silence");
        pa.lock().unwrap().set_ctrl(true);
        let mut s = [1000i16, 2000];
        chain.play(48_000, 2, &mut s);
        assert_eq!(s, [2000, 0], "the codec's output 0 through the amplifier");

        let mic = Arc::new(Mutex::new(i2s_mic::I2sMic::new(i2s_mic::Variant::Inmp441, false)));
        let mut inp = ChipIn::new(mic);
        let mut air = Air::default();
        air.feed(16_000, &[1000; 64]);
        let frames = inp.capture(&mut air, 16_000, 2, 4).expect("the microphone drives its line");
        assert_eq!(frames.len(), 8);
    }
}
