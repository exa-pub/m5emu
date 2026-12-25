//! A PDM MEMS microphone (SPM1423, MP34DT05-A, MSM261D4030H1CPM, MSM261DHP006, or one the
//! board does not name): a clock in, one-bit pulse-density data out on one clock edge — the
//! SELECT (L/R) pin picks which, so two microphones share the data line. The SoC's I2S
//! peripheral decimates the bit stream in PDM RX mode; m5emu's I2S model hands it the host's
//! samples already decimated, so the microphone is its capture path: on while enabled, in the
//! left or right channel.
//!
//! xiaozhi reads such a microphone in PDM RX mode with 16-bit mono data
//! ([no_audio_codec.cc](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/audio/codecs/no_audio_codec.cc#L349),
//! L349-351). Guesses (listed in the README): which clock edge carries which channel is
//! not modelled.
use super::{AudioChip, Framing, Mic, Path, Port, Src};

#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub enum Variant {
    Generic,
    Spm1423,
    Mp34dt05A,
    Msm261d4030h1cpm,
    Msm261dhp006,
}

impl Variant {
    /// Sensitivity and signal-to-noise ratio from the datasheets: SPM1423HM4H-B p. 3
    /// (https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/datasheet/core/SPM1423HM4H-B_datasheet_en.pdf),
    /// MP34DT05-A p. 3 (https://www.st.com/resource/en/datasheet/mp34dt05-a.pdf), and for the
    /// MSM261D4030H1CPM the H1R of that series, p. 4
    /// (https://uploadcdn.oneyac.com/attachments/files/brand_pdf/memsensing/4E/D6/MEMSensing-MSM261D4030H1R.pdf);
    /// none was found for the MSM261DHP006.
    pub fn microphone(self) -> Mic {
        match self {
            Variant::Spm1423 => Mic::digital(-22.0, 61.5),
            Variant::Mp34dt05A => Mic::digital(-26.0, 64.0),
            Variant::Msm261d4030h1cpm => Mic::digital(-26.0, 59.0),
            Variant::Generic | Variant::Msm261dhp006 => Mic::DIGITAL,
        }
    }
}

#[derive(emu_snap::Snap)]
pub struct PdmMic {
    pub variant: Variant,
    /// SELECT tied high: the right channel
    pub right: bool,
    enabled: bool,
}

impl PdmMic {
    pub fn new(variant: Variant, right: bool) -> Self { PdmMic { variant, right, enabled: true } }
    /// Supply or clock: without them the microphone drives nothing.
    pub fn set_enable(&mut self, on: bool) { self.enabled = on; }
}

impl AudioChip for PdmMic {
    fn capture(&self) -> Path {
        let route = if self.right { [Src::Zero, Src::Left] } else { [Src::Left, Src::Zero] };
        Path { on: self.enabled, muted: false, gain_db: [0.0; 2], route, port: Port { framing: Framing::Pdm, bits: 1, master: false } }
    }
    fn microphone(&self) -> Mic { self.variant.microphone() }
    fn set_reset(&mut self, asserted: bool) { self.enabled = !asserted; }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pdm_microphone_is_a_one_channel_capture_path() {
        let mut m = PdmMic::new(Variant::Spm1423, false);
        assert_eq!(m.capture().port.framing, Framing::Pdm);
        assert_eq!(m.capture().frame((500.0, 0.0), (0, 0)), (500, 0));
        m.set_enable(false);
        assert!(!m.capture().live());
    }
}
