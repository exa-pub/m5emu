//! NS4150B (Nsiway): a mono analog class-D speaker amplifier after a codec's line or
//! headphone output. Nothing for firmware to talk to but its CTRL pin, which the codec
//! drivers drive as the "PA" enable: esp_codec_dev sets it high to play and low to stop, unless
//! the board declares it inverted
//! ([es8311.c](https://github.com/espressif/esp-adf/blob/dc76461e6e24b021d3d33f51281ed0b5206f7a9b/components/esp_codec_dev/device/es8311/es8311.c#L407),
//! `pa_reverted`, L395-413).
//!
//! The model is that pin on the speaker path: [`AudioChip::playback`] is on while CTRL is high
//! and passes the analog input (the codec's output, the `Left` input) to the speaker. A board
//! chains it after the codec's path. Guesses (listed in the README; the datasheet copy is not
//! machine-readable): the gain is taken as 0 dB; the CTRL pulse modes of the part, if any, are
//! not modelled.
use super::{AudioChip, Path, Port, Src};

#[derive(emu_snap::Snap)]
pub struct Ns4150b { enabled: bool }

impl Default for Ns4150b { fn default() -> Self { Self::new() } }

impl Ns4150b {
    /// CTRL low: shut down, as the drivers leave it at setup (es8311.c L752).
    pub fn new() -> Self { Ns4150b { enabled: false } }
    pub fn set_ctrl(&mut self, high: bool) { self.enabled = high; }
    pub fn enabled(&self) -> bool { self.enabled }
}

impl AudioChip for Ns4150b {
    /// `port` is meaningless here: the input is analog.
    fn playback(&self) -> Path {
        Path { on: self.enabled, muted: false, gain_db: [0.0; 2], route: [Src::Left, Src::Zero], port: Port::I2S16 }
    }
    fn set_reset(&mut self, asserted: bool) { if asserted { self.enabled = false; } }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ctrl_switches_the_speaker() {
        let mut a = Ns4150b::new();
        assert!(!a.playback().live(), "es8311_pa_power(ES_PA_SETUP | ES_PA_DISABLE) at codec_new");
        a.set_ctrl(true);                                                // ES_PA_ENABLE, pa_reverted false
        assert_eq!(a.playback().frame((-700.0, 5.0), (0, 0)), (-700, 0));
    }
}
