//! PCM5102A (Texas Instruments): stereo DAC with an I2S input and no control bus. XSMT is its enable:
//! soft mute low, un-mute high (pin table of the PCM5122 datasheet SLAS763C, §5; the same pin on
//! this part is assumed).
//!
//! The generic [`i2s_amp`](super::i2s_amp) model with this part as its variant; what is
//! modelled and what is guessed is documented there.
use super::i2s_amp::{I2sAmp, Variant};
use super::Src;

pub fn new() -> I2sAmp { I2sAmp::new(Variant::Pcm5102a, Src::Left) }
