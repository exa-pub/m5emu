//! Kevin Box 1: an ESP32-S3 box with a 128 × 64 SSD1306 OLED on its own I2C bus, an ES8311 codec
//! with an amplifier enable and an ES7210 microphone ADC (xiaozhi's `BoxAudioCodec`), a WS2812,
//! BOOT and volume keys, and an ML307 4G module, its only network, enabled by GPIO 15 and 18.
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 4, 5 | OLED I2C SDA, SCL (SSD1306 0x3C) | 39, 38 | I2C SDA, SCL (ES8311 0x18, ES7210 0x40) |
//! | 0, 6, 7 | BOOT, volume up, down      | 42, 48, 47 | I2S MCLK, BCLK, LRCK          |
//! | 8    | WS2812                        | 21, 45 | I2S data to the ES8311, from the ES7210 |
//! | 17   | amplifier enable (high = on)  | 15, 18 | 4G module enables (high = on)     |
//! | 20, 19 | ML307 RX, TX (UART)         |      |                                     |
//!
//! Pins and parts from xiaozhi-esp32 v1.9.4 (the last release with the board)
//! `main/boards/kevin-box-1/config.h` and `kevin_box_board.cc` (the SSD1306 at 0x3C, not mirrored,
//! no reset line; `BoxAudioCodec` with the ES8311 and ES7210 at their default addresses; an
//! `Ml307Board` that drives GPIO 15 and 18 high to enable the modem).
//!
//! Not modelled: the ML307, so the firmware waits for its modem. Guesses (in the README's
//! discrepancies): the amplifier and the microphones are not named; nothing about the board's
//! supply is published, so it is taken to be always on.
use board_kit::{shared, AlwaysOn, Board, Device, Family, I2cBus, Lines, Rails, Wiring};
use chips::audio::es7210::Es7210;
use chips::audio::es8311::Es8311;
use chips::display::ssd1306::{Oled, SSD1306};
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_OLED_SDA: u8 = 4;
pub const PIN_OLED_SCL: u8 = 5;
pub const PIN_VOL_UP: u8 = 6;
pub const PIN_VOL_DOWN: u8 = 7;
pub const PIN_LED: u8 = 8;
pub const PIN_PA: u8 = 17;
pub const PIN_I2S_OUT: u8 = 21;
pub const PIN_I2C_SCL: u8 = 38;
pub const PIN_I2C_SDA: u8 = 39;
pub const PIN_I2S_IN: u8 = 45;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct BoxWiring;
impl Wiring for BoxWiring {
    /// GPIO 17 enables the amplifier; the rest is on with the board.
    fn rails(&self, lines: &Lines) -> Rails {
        Rails { audio_out_power: lines.driven(PIN_PA) == Some(true), ..AlwaysOn.rails(lines) }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_PA }
    fn load_ma(&self, _: &Rails) -> f64 { 90.0 }
}

pub fn board() -> Board {
    let (codec, adc, oled) = (shared(Es8311::new()), shared(Es7210::new()), shared(Oled::new(SSD1306)));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x18, &codec).chip(0x40, &adc);
    let oled_bus = I2cBus::new(PIN_OLED_SDA, PIN_OLED_SCL).chip(0x3c, &oled);
    Board::new(family().device("kevin-box-1"), BoxWiring)
        .with_display(&oled).with_display_turns(2)
        .with_key("boot", PIN_BOOT).with_key("vol+", PIN_VOL_UP).with_key("vol-", PIN_VOL_DOWN).with_strip("led", PIN_LED, 1)
        // echo reference: xiaozhi's kevin-box-1/config.h (Freenove fork) sets AUDIO_INPUT_REFERENCE
        // (BoxAudioCodec takes the reference from TDM slot 1, the ES7210's MIC3); no schematic is
        // published: unverified
        .with_audio_chip_out(PIN_I2S_OUT, &codec).with_audio_in(PIN_I2S_IN, &adc).with_audio_reference(PIN_I2S_IN, PIN_I2S_OUT, chips::audio::es7210::MIC3)
        .with_i2c(i2c).with_i2c(oled_bus).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("kevin-box-1"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
