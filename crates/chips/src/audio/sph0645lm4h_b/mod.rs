//! SPH0645LM4H-B (Knowles): I2S MEMS microphone; SELECT picks the slot.
//!
//! The generic [`i2s_mic`](super::i2s_mic) model with this part as its variant; what is
//! modelled and what is guessed is documented there.
use super::i2s_mic::{I2sMic, Variant};

/// `right`: SELECT is tied high.
pub fn new(right: bool) -> I2sMic { I2sMic::new(Variant::Sph0645lm4hB, right) }
