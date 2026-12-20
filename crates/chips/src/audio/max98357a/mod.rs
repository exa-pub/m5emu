//! MAX98357A (Analog Devices): mono class-D amplifier with an I2S input. SD_MODE is the enable
//! pin; the slot it plays is strapped on the board.
//!
//! The generic [`i2s_amp`](super::i2s_amp) model with this part as its variant; what is
//! modelled and what is guessed is documented there.
use super::i2s_amp::{I2sAmp, Variant};
use super::Src;

/// `slot`: what the SD_MODE strap selects: `Left`, `Right` or `Mix`.
pub fn new(slot: Src) -> I2sAmp { I2sAmp::new(Variant::Max98357a, slot) }
