//! FT5x06: the FocalTech model (`touch::ft6336u`) with `Variant::Ft5x06`: the same registers
//! with five point records (0x03..0x1E), chip ID 0x14 (the FT5336's, SensorLib
//! `TouchDrvFT6X36.hpp` L216). esp-bsp's `esp_lcd_touch_ft5x06` drives the whole family with
//! this map.
pub use super::ft6336u::{Ft6336u, Variant, ADDRESS};

pub fn new() -> Ft6336u { Ft6336u::with_variant(Variant::Ft5x06) }
