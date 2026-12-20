//! CST9217: the HYN-series model (`touch::cst9220`) with `Variant::Cst9217`, chip type 0x9217
//! at 0xD204. SensorLib's `TouchDrvCST92xx` and LovyanGFX's `Touch_CST9217` drive it with the
//! CST9220's registers and report.
pub use super::cst9220::{Hynitron, Variant, ADDRESS};

pub fn new(width: u16, height: u16) -> Hynitron { Hynitron::new(Variant::Cst9217, width, height) }
