//! Espressif ESP32-S31-Function-CoreBoard-1: an ESP32-S31-WROOM-3 (16 MB flash, 16 MB PSRAM) with
//! a BOOT key on GPIO 61 (the user guide) and no display. Modelled: the SoC and the ES8311 codec
//! on I2C (SDA 51, SCL 50: xiaozhi's `config.h` for the board), playing I2S DOUT 56 and recording
//! onto DIN 54 (MCLK 52, BCLK 53, WS 55), and the WS2812 on GPIO 60 through the RMT. The key,
//! the NS4150B and the Ethernet PHY are not modelled.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Wiring};
use chips::audio::es8311::{self, Es8311};
use std::sync::OnceLock;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct CoreBoardWiring;
impl Wiring for CoreBoardWiring {
    fn rails(&self, _: &Lines) -> Rails { Rails { powered: true, ..Rails::default() } }
    fn watched_pins(&self) -> u64 { 0 }
    fn load_ma(&self, _: &Rails) -> f64 { 80.0 }
}

pub const PIN_I2C_SDA: u8 = 51;
pub const PIN_I2C_SCL: u8 = 50;
pub const PIN_I2S_DOUT: u8 = 56;
pub const PIN_I2S_DIN: u8 = 54;
/// the WS2812 (`BUILTIN_LED_GPIO` of xiaozhi's board code)
pub const PIN_LED: u8 = 60;
/// the BOOT key (`BOOT_BUTTON_GPIO`, xiaozhi-esp32 2aadcead `main/boards/espressif/esp32-s31-function-coreboard-1/config.h` L23,
/// <https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/espressif/esp32-s31-function-coreboard-1/config.h#L23>)
pub const PIN_BOOT: u8 = 61;

pub fn board() -> Board {
    let codec = shared(Es8311::new());
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(es8311::address(false), &codec);
    Board::new(family().device("esp32-s31-function-coreboard-1"), CoreBoardWiring).with_i2c(i2c)
        .with_strip("led", PIN_LED, 1).with_key("boot", PIN_BOOT)
        .with_audio_chip_out(PIN_I2S_DOUT, &codec).with_audio_chip_in(PIN_I2S_DIN, &codec).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("esp32-s31-function-coreboard-1"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
