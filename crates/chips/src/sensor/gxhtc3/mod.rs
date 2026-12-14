//! GXHTC3 temperature and humidity sensor (I2C 0x70): an SHTC3 copy with the same commands and
//! result format, modelled by `sensor::shtc3` with `Variant::Gxhtc3`, where the behaviour and
//! the guesses are described.
pub use super::shtc3::{Shtc3, Variant};

pub fn new() -> Shtc3 { Shtc3::new(Variant::Gxhtc3) }
