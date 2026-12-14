//! MSM261D4030H1CPM (MEMSensing): PDM MEMS microphone.
//!
//! The generic [`pdm_mic`](super::pdm_mic) model with this part as its variant; what is
//! modelled and what is guessed is documented there.
use super::pdm_mic::{PdmMic, Variant};

/// `right`: the L/R pin is tied high.
pub fn new(right: bool) -> PdmMic { PdmMic::new(Variant::Msm261d4030h1cpm, right) }
