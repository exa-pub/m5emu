//! An I2S MEMS microphone (INMP441, ICS-43434, MSM261S4030H0R, SPH0645LM4H-B, or one the
//! board does not name): no control bus, a bit clock and word select in, serial data out in
//! one slot of the frame — the left slot with its L/R (SELECT) pin low, the right slot with
//! it high — and the line released in the other slot, so two microphones can share it.
//!
//! The SoC reads the word with the sample in its upper bits, as the drivers expect: xiaozhi
//! reads 32-bit slots and takes `>> 12` of them
//! ([no_audio_codec.cc](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/audio/codecs/no_audio_codec.cc#L252),
//! slot setup at L46-50: 32-bit data, mono, the left slot). [`I2sMic::slot_word`] makes such a
//! word from a host sample.
//!
//! Guesses (listed in the READMEs; the datasheets were not readable here): the data word is
//! two's complement, MSB first, left-justified in the slot, 24 bits (18 on the SPH0645);
//! the released slot reads 0; the CHIPEN pin of the INMP441 is the `set_enable` input.
use super::{AudioChip, Framing, Mic, Path, Port, Src};

#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub enum Variant {
    Generic,
    Inmp441,
    Ics43434,
    Msm261s4030h0r,
    Sph0645lm4hB,
}

impl Variant {
    /// Valid bits of the data word (guess, see the module documentation).
    pub fn bits(self) -> u8 { if self == Variant::Sph0645lm4hB { 18 } else { 24 } }
    /// Sensitivity and signal-to-noise ratio from the datasheets: INMP441 p. 4
    /// (https://invensense.tdk.com/wp-content/uploads/2015/02/INMP441.pdf), ICS-43434 p. 4
    /// (https://invensense.tdk.com/wp-content/uploads/2016/02/DS-000069-ICS-43434-v1.2.pdf),
    /// SPH0645LM4H-B p. 2 (https://cdn-shop.adafruit.com/product-files/3421/i2S+Datasheet.PDF);
    /// the MSM261S4030H0R's are the default's own.
    pub fn microphone(self) -> Mic {
        match self {
            Variant::Ics43434 | Variant::Sph0645lm4hB => Mic::digital(-26.0, 65.0),
            Variant::Inmp441 => Mic::digital(-26.0, 61.0),
            Variant::Generic | Variant::Msm261s4030h0r => Mic::DIGITAL,
        }
    }
}

#[derive(emu_snap::Snap)]
pub struct I2sMic {
    pub variant: Variant,
    /// the L/R (SELECT) pin is tied high: the microphone answers in the right slot
    pub right: bool,
    enabled: bool,
}

impl I2sMic {
    pub fn new(variant: Variant, right: bool) -> Self { I2sMic { variant, right, enabled: true } }
    pub fn set_enable(&mut self, on: bool) { self.enabled = on; }

    /// The 32-bit slot word for a 16-bit sample: the sample at the top, the bits below the
    /// microphone's resolution zero.
    pub fn slot_word(&self, sample: i16) -> u32 {
        let w = (sample as i32 as u32) << 16;
        w & !((1u32 << (32 - self.variant.bits())) - 1)
    }
    /// What the data line carries in the left (`false`) or right slot: the microphone's word,
    /// or nothing (`None`, the line released).
    pub fn drive(&self, right_slot: bool, sample: i16) -> Option<u32> {
        (self.enabled && right_slot == self.right).then(|| self.slot_word(sample))
    }
}

impl AudioChip for I2sMic {
    fn capture(&self) -> Path {
        let route = if self.right { [Src::Zero, Src::Left] } else { [Src::Left, Src::Zero] };
        Path { on: self.enabled, muted: false, gain_db: [0.0; 2], route, port: Port { framing: Framing::I2s, bits: self.variant.bits(), master: false } }
    }
    fn microphone(&self) -> Mic { self.variant.microphone() }
    fn set_reset(&mut self, asserted: bool) { self.enabled = !asserted; }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_select_pin_picks_the_slot_and_xiaozhi_decodes_the_word() {
        let m = I2sMic::new(Variant::Inmp441, false);
        assert_eq!(m.drive(true, 1234), None, "released in the right slot");
        let w = m.drive(false, 1234).unwrap() as i32;
        // no_audio_codec.cc L252: value = word >> 12, a 16x gain over the 16-bit sample
        assert_eq!(w >> 12, 1234 * 16);
        assert_eq!((m.slot_word(-2) as i32) >> 16, -2);
        let r = I2sMic::new(Variant::Sph0645lm4hB, true);
        assert_eq!(r.capture().route, [Src::Zero, Src::Left]);
        assert_eq!(r.slot_word(-1) & 0x3fff, 0, "18 valid bits");
    }
}
