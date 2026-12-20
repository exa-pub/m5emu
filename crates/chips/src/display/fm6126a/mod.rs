//! FM6126A (and the ICN2038S, its equal for drivers): the 16-channel constant-current shift driver
//! on the columns of HUB75 panels such as Waveshare's 64 × 64. The panel is `hub75::Hub75Panel`
//! with this driver: data latches as with any shift driver, and LAT held high over 11 or 12 clocks
//! writes one of its two configuration registers (esp-hub75 v0.3.6 `drivers/fm6126a.cpp`
//! <https://github.com/esphome-libs/esp-hub75/blob/a087930a2d1d4b45f43dd8a0118a8804432ed11c/components/hub75/src/drivers/fm6126a.cpp>).
//! See `hub75` for what is modelled and what is guessed.
use super::hub75::{Hub75Panel, ShiftDriver};

/// A chain of FM6126A panels of `width` × `height` placed on a glass of `glass_w` × `glass_h`
/// (`Hub75Panel::new`).
pub fn panel(name: &'static str, width: usize, height: usize, places: &[(usize, usize)], glass_w: usize, glass_h: usize) -> Hub75Panel {
    Hub75Panel::new(name, ShiftDriver::Fm6126a, width, height, places, glass_w, glass_h)
}
