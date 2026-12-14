//! Aosong AHT30 temperature and humidity sensor (I2C 0x38): the AHT20 command protocol, modelled
//! by `sensor::aht20` with `Variant::Aht30`, where the behaviour and the guesses are described.
pub use super::aht20::{Aht20, Variant};

pub fn new() -> Aht20 { Aht20::new(Variant::Aht30) }
