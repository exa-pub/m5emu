//! MSM261S4030H0R (MEMSensing): I2S MEMS microphone; L/R picks the slot.
//!
//! The generic [`i2s_mic`](super::i2s_mic) model with this part as its variant; what is
//! modelled and what is guessed is documented there.
use super::i2s_mic::{I2sMic, Variant};

/// `right`: the L/R pin is tied high.
pub fn new(right: bool) -> I2sMic { I2sMic::new(Variant::Msm261s4030h0r, right) }
