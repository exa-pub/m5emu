//! AW8737A (Awinic): a mono analog class-K speaker amplifier after a codec's output, with one
//! control pin (shutdown, and gain modes selected by pulses on it). Nothing for firmware to talk
//! to but that pin: the model is the NS4150B's enable ([`ns4150b`](super::ns4150b)), on while the
//! pin is high. Guess (in the README): the pulse-counted gain modes are not modelled (0 dB).
pub use super::ns4150b::Ns4150b as Aw8737a;

/// The amplifier with its pin low (shut down).
pub fn new() -> Aw8737a { Aw8737a::new() }
