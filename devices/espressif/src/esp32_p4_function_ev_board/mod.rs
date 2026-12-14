//! Espressif ESP32-P4-Function-EV-Board: an ESP32-P4 with 32 MB of in-package PSRAM and 16 MB of
//! flash, a BOOT key on GPIO 35, I2C on GPIO 7/8 (ES8311 codec, GT911 touch on the panel), a 7"
//! EK79007 panel on MIPI-DSI and an ESP32-C6 for WiFi on SDIO. So far the device is the SoC and
//! the key: the panel, the I2C chips and the co-processor are not modelled (known discrepancies).
use board_kit::{Board, Device, Family, Lines, Rails, Wiring};
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 35;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

struct EvWiring;
impl Wiring for EvWiring {
    fn rails(&self, _: &Lines) -> Rails { Rails { powered: true, ..Rails::default() } }
    fn watched_pins(&self) -> u64 { 0 }
    fn load_ma(&self, _: &Rails) -> f64 { 150.0 }
}

pub fn board() -> Board { build("esp32-p4-function-ev-board") }
pub fn board_v3() -> Board { build("esp32-p4x-function-ev-board") }
fn build(id: &str) -> Board { Board::new(family().device(id), EvWiring).with_key("boot", PIN_BOOT).ready() }

pub fn devices() -> Vec<Device> {
    vec![Device { info: family().device("esp32-p4-function-ev-board"), build: board },
         Device { info: family().device("esp32-p4x-function-ev-board"), build: board_v3 }]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
