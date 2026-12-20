//! Kevin C3: a screenless xiaozhi board on an ESP32-C3 with an ES8311 codec (amplifier enabled by
//! GPIO 13, an analog microphone), a ring of eight WS2812 and the BOOT key (held to talk).
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 0, 1 | I2C SDA, SCL (ES8311 0x18)    | 10, 8, 12 | I2S MCLK, BCLK, LRCK           |
//! | 6    | BOOT key                      | 11, 7 | I2S data to and from the ES8311    |
//! | 5    | WS2812 ring (8)               | 13   | amplifier enable (high = on)        |
//!
//! Pins from xiaozhi-esp32 `main/boards/kevin/c3/config.h` and `kevin_c3_board.cc` (a
//! `CircularStrip` of 8 LEDs on GPIO 5; BOOT starts listening while held; the board burns the
//! VDD_SPI_AS_GPIO eFuse at start).
//!
//! Guesses (in the README's discrepancies): the amplifier is not named; flash size is xiaozhi's
//! default for the C3 (16 MB partition table).
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Wiring};
use chips::audio::es8311::Es8311;
use std::sync::OnceLock;

pub const PIN_I2C_SDA: u8 = 0;
pub const PIN_I2C_SCL: u8 = 1;
pub const PIN_LED: u8 = 5;
pub const PIN_BOOT: u8 = 6;
pub const PIN_I2S_IN: u8 = 7;
pub const PIN_I2S_OUT: u8 = 11;
pub const PIN_PA: u8 = 13;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct KevinC3Wiring;
impl Wiring for KevinC3Wiring {
    /// GPIO 13 enables the amplifier.
    fn rails(&self, lines: &Lines) -> Rails { Rails { audio_out_power: lines.driven(PIN_PA) == Some(true), ..Rails::default() } }
    fn watched_pins(&self) -> u64 { 1 << PIN_PA }
    fn load_ma(&self, _: &Rails) -> f64 { 80.0 }
}

pub fn board() -> Board {
    let codec = shared(Es8311::new());
    Board::new(family().device("kevin-c3"), KevinC3Wiring)
        .with_key("boot", PIN_BOOT).with_strip("ring", PIN_LED, 8)
        .with_audio_chip_out(PIN_I2S_OUT, &codec).with_audio_chip_in(PIN_I2S_IN, &codec)
        .with_i2c(I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x18, &codec)).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("kevin-c3"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
