//! Silan SC7A20 three-axis accelerometer (I2C 0x19): register-compatible with the LIS2DH12
//! apart from its WHO_AM_I (11h) and its ±16 g scale, modelled by `motion::lis2dh12` with
//! `Variant::Sc7a20`, where the registers, data format and guesses are described.
pub use super::lis2dh12::{Lis2dh12, Variant};

pub fn new() -> Lis2dh12 { Lis2dh12::new(Variant::Sc7a20) }
