//! FT6146: the FocalTech model (`touch::ft6336u`) with `Variant::Ft6146`. xiaozhi probes it at
//! 0x38 and drives it with esp-bsp's FT5x06 driver. Its chip ID (0x46 here) and its two point
//! records are guesses: no driver checked names them.
pub use super::ft6336u::{Ft6336u, Variant, ADDRESS};

pub fn new() -> Ft6336u { Ft6336u::with_variant(Variant::Ft6146) }
