//! Lite-On LTR-303ALS ambient-light sensor (I2C 0x29): the LTR-553's register family without
//! proximity, modelled by `sensor::ltr553` with `Variant::Ltr303`, where the registers, the
//! conversion to counts and the guesses are described.
pub use super::ltr553::{Ltr553, Variant};

pub fn new() -> Ltr553 { Ltr553::new(Variant::Ltr303) }
