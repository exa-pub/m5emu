//! An I2S sink with no control bus: a class-D amplifier with an I2S input (MAX98357A, NS4168)
//! or a stereo DAC (PCM5100A/5101A/5102A). The only controls are pins: an enable (shutdown,
//! SD_MODE, CTRL or XSMT) and, on the mono amplifiers, which slot of the frame it plays — a
//! strap on the board, given when the part is put on it.
//!
//! Modelled: the enable pin switches the playback path; the slot choice is the route. Facts:
//! Linux drives the MAX98357A's SD_MODE low to shut it down and high to play
//! ([linux max98357a.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/sound/soc/codecs/max98357a.c#L43),
//! low again on stop at L50, requested low at probe at L132) and treats the PCM510xA as a codec
//! without registers and an optional reset pin ([linux pcm5102a.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/sound/soc/codecs/pcm5102a.c#L47); asserted on removal, L63).
//!
//! Guesses (listed in the READMEs): the voltage thresholds by which SD_MODE or CTRL select the
//! slot are not modelled (the board names the slot); the gain is taken as 0 dB (full-scale
//! sample, full-scale output); the parts accept any word length the SoC sends.
use super::{AudioChip, Framing, Path, Port, Src};

#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub enum Variant {
    /// a part the board does not name
    Generic,
    Max98357a,
    Ns4168,
    Pcm5100a,
    Pcm5101a,
    Pcm5102a,
}

impl Variant {
    /// A stereo DAC drives both outputs; the amplifiers have one speaker.
    pub fn stereo(self) -> bool { matches!(self, Variant::Pcm5100a | Variant::Pcm5101a | Variant::Pcm5102a) }
}

#[derive(emu_snap::Snap)]
pub struct I2sAmp {
    pub variant: Variant,
    /// what the mono output plays: `Left`, `Right` or `Mix`, as the board straps it
    pub slot: Src,
    enabled: bool,
}

impl I2sAmp {
    /// A part with its enable pin released: an amplifier whose shutdown pin the board ties
    /// high plays as soon as I2S runs; give `set_enable(false)` for one held off at reset.
    pub fn new(variant: Variant, slot: Src) -> Self { I2sAmp { variant, slot, enabled: true } }
    /// The enable (SD_MODE high, CTRL high, XSMT high) or shutdown pin.
    pub fn set_enable(&mut self, on: bool) { self.enabled = on; }
    pub fn enabled(&self) -> bool { self.enabled }
}

impl AudioChip for I2sAmp {
    fn playback(&self) -> Path {
        let route = if self.variant.stereo() { [Src::Left, Src::Right] } else { [self.slot, Src::Zero] };
        Path { on: self.enabled, muted: false, gain_db: [0.0; 2], route, port: Port { framing: Framing::I2s, bits: 32, master: false } }
    }
    fn set_reset(&mut self, asserted: bool) { self.enabled = !asserted; }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_enable_pin_switches_the_speaker_and_the_strap_picks_the_slot() {
        let mut a = I2sAmp::new(Variant::Max98357a, Src::Mix);
        a.set_enable(false);                                             // Linux: SD_MODE requested low at probe
        assert!(!a.playback().live());
        assert_eq!(a.playback().frame((100.0, 300.0), (0, 0)), (0, 0));
        a.set_enable(true);                                              // trigger START: SD_MODE high
        assert_eq!(a.playback().frame((100.0, 300.0), (0, 0)), (200, 0));
        let d = I2sAmp::new(Variant::Pcm5102a, Src::Left);
        assert_eq!(d.playback().frame((100.0, 300.0), (0, 0)), (100, 300), "a stereo DAC plays both slots");
    }
}
