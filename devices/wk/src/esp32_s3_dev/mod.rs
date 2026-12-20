//! WK ESP32-S3 Dev Board (维控智能开发板): an ESP32-S3 N16R8 with a display chosen in menuconfig —
//! the published xiaozhi image is built with Kconfig's defaults: a 0.91" SSD1306 128 × 32 OLED on
//! I2C — an I2S microphone and an I2S amplifier on ports of their own, a WS2812, BOOT and two
//! volume keys.
//!
//! | GPIO | wired to                         | GPIO | wired to                           |
//! | ---- | -------------------------------- | ---- | ---------------------------------- |
//! | 8, 9 | I2C SDA, SCL (SSD1306 0x3C)      | 14   | WS2812                             |
//! | 40, 42, 41 | microphone WS, SCK, data   | 48, 47, 21 | amplifier LRCK, BCLK, data |
//! | 0    | BOOT key (low = pressed)         | 38, 39 | volume + and − (low = pressed)   |
//!
//! Pins from xiaozhi-esp32 v2.6.0 `main/boards/wk-esp32s3-dev` (config.h L10-130: the OLED build's
//! pins, the no-motor variant's volume keys; the `.cc` L91-153: the SSD1306 at 0x3C mirrored in X
//! and Y) and its `Kconfig.projbuild` L790-880 (the defaults: SSD1306 128 × 32, no motor), which the
//! image's strings confirm.
//!
//! Guesses (README, known discrepancies): the microphone's and the amplifier's parts (generic I2S
//! parts); the board's other display choices are not modelled.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Wiring};
use chips::audio::i2s_amp::{I2sAmp, Variant as AmpVariant};
use chips::audio::i2s_mic::{I2sMic, Variant as MicVariant};
use chips::audio::Src;
use chips::display::ssd1306::{Oled, SSD1306_128X32};
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_I2C_SDA: u8 = 8;
pub const PIN_I2C_SCL: u8 = 9;
pub const PIN_LED: u8 = 14;
pub const PIN_SPK_DATA: u8 = 21;
pub const PIN_VOL_UP: u8 = 38;
pub const PIN_VOL_DOWN: u8 = 39;
pub const PIN_MIC_DATA: u8 = 41;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct DevWiring;
impl Wiring for DevWiring {
    /// An OLED makes its own light.
    fn rails(&self, _: &Lines) -> Rails { Rails { backlight: 1.0, ..Rails::default() } }
    fn watched_pins(&self) -> u64 { 0 }
    fn load_ma(&self, _: &Rails) -> f64 { 90.0 }
}

pub fn board() -> Board {
    let oled = shared(Oled::new(SSD1306_128X32));
    Board::new(family().device("wk-esp32-s3-dev"), DevWiring)
        .with_key("boot", PIN_BOOT).with_key("vol+", PIN_VOL_UP).with_key("vol-", PIN_VOL_DOWN).with_strip("led", PIN_LED, 1)
        .with_audio_chip_in(PIN_MIC_DATA, &shared(I2sMic::new(MicVariant::Generic, false)))
        .with_audio_chip_out(PIN_SPK_DATA, &shared(I2sAmp::new(AmpVariant::Generic, Src::Left)))
        .with_display(&oled).with_i2c(I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x3c, &oled)).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("wk-esp32-s3-dev"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
