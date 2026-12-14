//! CST226SE: the HYN-series model (`touch::cst9220`) with `Variant::Cst226se`, chip type 0xA8 at
//! 0xD204 and five fingers. SensorLib's `TouchDrvCST226` uses the same identity registers and
//! report layout, read after the one-byte address 0x00 and acknowledged with 0x00 0xAB; the
//! model answers both ways. `Variant::Cst328` (chip type 0x48) shares the driver.
pub use super::cst9220::{Hynitron, Variant, ADDRESS};

pub fn new(width: u16, height: u16) -> Hynitron { Hynitron::new(Variant::Cst226se, width, height) }
