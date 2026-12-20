//! HU-087: an unbranded xiaozhi kit in a watch form factor. An ESP32-S3 with a 128 × 64 SSD1306
//! OLED on I2C, an I2S microphone and an I2S amplifier (enabled by GPIO 17) on separate I2S
//! ports, and a touch key on GPIO 18; its USB connector only charges (the README).
//!
//! | GPIO | wired to                    | GPIO | wired to                            |
//! | ---- | --------------------------- | ---- | ----------------------------------- |
//! | 41, 42 | OLED I2C SDA, SCL (SSD1306 0x3C) | 5, 4, 6 | microphone SCK, WS, data   |
//! | 18   | touch key (low = touched)   | 15, 16, 7 | amplifier BCLK, LRCK, data     |
//! | 17   | amplifier enable (high = on) |     |                                     |
//!
//! Pins and parts from xiaozhi-esp32 `main/boards/hu-087/config.h`, `hu_087_board.cc` (the OLED
//! at 0x3C mirrored in both axes, the amplifier control driven high at start, the touch key a
//! xiaozhi `Button`, active low) and its README.
//!
//! Guesses (in the README's discrepancies): the microphone and the amplifier are unnamed parts
//! taken to answer and play in the left slot, as xiaozhi configures them; the touch key's chip is
//! not named and is taken to pull its output low while touched.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Wiring};
use chips::audio::i2s_amp::{I2sAmp, Variant as AmpVariant};
use chips::audio::i2s_mic::{I2sMic, Variant as MicVariant};
use chips::audio::Src;
use chips::display::ssd1306::{Oled, SSD1306};
use std::sync::OnceLock;

pub const PIN_MIC_DATA: u8 = 6;
pub const PIN_SPK_DATA: u8 = 7;
pub const PIN_AMP_EN: u8 = 17;
pub const PIN_TOUCH_KEY: u8 = 18;
pub const PIN_OLED_SDA: u8 = 41;
pub const PIN_OLED_SCL: u8 = 42;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct Hu087Wiring;
impl Wiring for Hu087Wiring {
    /// GPIO 17 enables the amplifier.
    fn rails(&self, lines: &Lines) -> Rails { Rails { audio_out_power: lines.driven(PIN_AMP_EN) == Some(true), ..Rails::default() } }
    fn watched_pins(&self) -> u64 { 1 << PIN_AMP_EN }
    fn load_ma(&self, _: &Rails) -> f64 { 80.0 }
}

pub fn board() -> Board {
    let oled = shared(Oled::new(SSD1306));
    Board::new(family().device("hu-087"), Hu087Wiring)
        .with_key("touch", PIN_TOUCH_KEY).with_display(&oled)
        .with_audio_chip_out(PIN_SPK_DATA, &shared(I2sAmp::new(AmpVariant::Generic, Src::Left)))
        .with_audio_chip_in(PIN_MIC_DATA, &shared(I2sMic::new(MicVariant::Generic, false)))
        .with_i2c(I2cBus::new(PIN_OLED_SDA, PIN_OLED_SCL).chip(0x3c, &oled)).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("hu-087"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
