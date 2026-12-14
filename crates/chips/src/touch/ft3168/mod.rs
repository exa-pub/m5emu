//! FT3168: the FocalTech model (`touch::ft6336u`) with `Variant::Ft3168`. xiaozhi drives it with
//! esp-bsp's FT5x06 driver at 0x38, which reads only the shared report registers. Its chip ID
//! (0x03 here) and its two point records are guesses: no driver checked names them.
pub use super::ft6336u::{Ft6336u, Variant, ADDRESS};

pub fn new() -> Ft6336u { Ft6336u::with_variant(Variant::Ft3168) }
