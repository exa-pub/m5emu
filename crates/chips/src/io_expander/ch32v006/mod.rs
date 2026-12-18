//! CH32V006: a WCH CH32V006 running Waveshare's I/O-expander firmware, the CH32V003 model
//! (`io_expander::ch32v003`). Waveshare's boards with it (the ESP32-C5-Touch-LCD-3.5's schematic
//! names a CH32V006K8U7) are driven with the same `custom_io_expander_ch32v003` component at the
//! same address by Waveshare's factory firmware and by xiaozhi, so the register map is taken to be
//! the same (a guess: the firmware on the part is not published).
pub use super::ch32v003::{Ch32v003, ADDRESS};

pub fn new() -> Ch32v003 { Ch32v003::new() }
