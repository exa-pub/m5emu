//! ICS-43434 (TDK InvenSense): I2S MEMS microphone; LR picks the slot.
//!
//! The generic [`i2s_mic`](super::i2s_mic) model with this part as its variant; what is
//! modelled and what is guessed is documented there.
use super::i2s_mic::{I2sMic, Variant};

/// `right`: the LR pin is tied high.
pub fn new(right: bool) -> I2sMic { I2sMic::new(Variant::Ics43434, right) }
