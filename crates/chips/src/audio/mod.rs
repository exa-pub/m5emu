//! Audio chips between the SoC's I2S port and the speaker or microphone: codecs, DACs and ADCs
//! with an I2C register file, smart amplifiers, and the bus-less I2S amplifiers and microphones.
//!
//! Each chip implements [`AudioChip`]: what its registers (or pins) make of the samples that pass
//! through it, as a [`Path`] per direction. That is the small internal interface the board's
//! audio source and sink connect to: [`Path::play`] changes the SoC's interleaved samples in
//! place as the chip's playback side does, [`Path::capture`] makes the frames the chip's
//! capture side puts on its data line from the sound at its inputs. The chips themselves move
//! no samples and know no board.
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

/// How a serial audio port frames its words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
#[derive(Clone, Copy, Debug, PartialEq)]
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
    pub fn frame(&self, input: (i16, i16), echo: (i16, i16)) -> (i16, i16) {
        let pick = |s: Src| -> f32 {
            match s {
                Src::Left => input.0 as f32,
                Src::Right => input.1 as f32,
                Src::Mix => (input.0 as f32 + input.1 as f32) / 2.0,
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
            1 => for s in samples.iter_mut() { *s = self.frame((*s, *s), (0, 0)).0; },
            _ => {
                let ch = channels as usize;
                for f in samples.chunks_mut(ch) {
                    if f.len() < 2 { continue; }
                    let (l, r) = self.frame((f[0], f[1]), (0, 0));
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
    pub fn capture(&self, input: &[(i16, i16)], echo: &[(i16, i16)], slots: u8) -> Vec<i16> {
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
pub trait AudioChip {
    /// I2S in, speaker or line out.
    fn playback(&self) -> Path { Path::OFF }
    /// Microphone or line in, I2S out.
    fn capture(&self) -> Path { Path::OFF }
    /// The chip's reset (or power-down) pin: asserted, the chip returns to its reset state.
    fn set_reset(&mut self, _asserted: bool) {}
}

/// Gain of a register step scale: `(code - zero) * step` decibels.
pub(crate) fn steps_db(code: u8, zero: u8, step: f32) -> f32 { (code as f32 - zero as f32) * step }

/// A flat file of 8-bit registers behind the usual pointer, with reset defaults. Reads and
/// writes continue at the next register (auto-increment; whether a chip does that over I2C is
/// noted per chip).
#[derive(Clone)]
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
#[derive(Clone)]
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
        assert_eq!(p.frame((1000, -2000), (0, 0)), (-2000, 500));
        p.route = [Src::Mix, Src::Echo(1)];
        assert_eq!(p.frame((1000, 3000), (7, 9)), (2000, 9), "echo is not scaled again");
        p.gain_db = [40.0, 0.0];
        assert_eq!(p.frame((1000, 1000), (0, 0)).0, i16::MAX, "saturates");
        p.muted = true;
        assert_eq!(p.frame((1000, 1000), (0, 0)).0, 0);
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
        assert_eq!(c.capture(&[(7, 8), (9, 10)], &[(1, 0)], 4), [7, 1, 0, 0, 9, 0, 0, 0]);
    }
}
