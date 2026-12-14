//! CST820: the CST816 model (`touch::cst816`) with `Variant::Cst820`. SensorLib's CST816
//! driver accepts the CST820 by its chip ID 0xB7 at 0xA7 (`TouchDrvCST816.hpp` L114), and
//! xiaozhi drives a CST820B with esp-bsp's CST816S driver, so the register map is the same.
pub use super::cst816::{Cst816, Variant, ADDRESS};

pub fn new() -> Cst816 { Cst816::new(Variant::Cst820) }
