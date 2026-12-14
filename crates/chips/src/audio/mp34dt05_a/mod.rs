//! MP34DT05-A (STMicroelectronics): PDM MEMS microphone.
//!
//! The generic [`pdm_mic`](super::pdm_mic) model with this part as its variant; what is
//! modelled and what is guessed is documented there.
use super::pdm_mic::{PdmMic, Variant};

/// `right`: LR is tied high.
pub fn new(right: bool) -> PdmMic { PdmMic::new(Variant::Mp34dt05A, right) }
