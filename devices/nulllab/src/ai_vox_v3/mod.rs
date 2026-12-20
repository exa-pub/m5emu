//! NullLab AI-VOX3: an ESP32-S3R8 development board (16 MB flash, LEGO-pin compatible) with an
//! ES8311 codec, an NS4150B 3 W amplifier for an external speaker, an analog microphone, a
//! WS2812B, BOOT and two user keys, a power key, a microSD slot, a connector for a 1.54"
//! 240 × 240 ST7789 on SPI, and in the 4G build an ML307R on the UART pins.
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 17, 21 | LCD SCLK, MOSI              | 13, 12 | I2C SDA, SCL (ES8311 0x18)        |
//! | 15, 14 | LCD CS, D/C (no reset line) | 11, 10, 8 | I2S MCLK, BCLK, LRCK           |
//! | 16   | backlight (PWM, high = lit)   | 7, 9 | I2S data to and from the ES8311     |
//! | 0, 46, 45 | BOOT, volume up, down    | 41   | WS2812B                             |
//! | 47   | charger status (high = charging) | 18 | battery (ADC)                     |
//! | 43, 44 | ML307 RX, TX (4G build)     |      |                                     |
//!
//! Pins and parts from xiaozhi-esp32 `main/boards/nulllab-ai-vox-v3/config.h` and its README
//! (ESP32-S3R8, 16 MB flash, ES8311, NS4150B, WS2812B, SD card, the header with GPIO 43, 44, 42,
//! 48, 4, 3, 2, 1), `ai_vox3_board.cc` (ST7789 in SPI mode 0, RGB order, inverted, no reset line;
//! a `DualNetworkBoard` starting on Wi-Fi) and `power_manager.h` (GPIO 47 high = charging).
//!
//! Not modelled: the ML307R, the microSD slot (its pins are not in the board code), the battery's
//! ADC and the power key's circuit. Guesses (in the README's discrepancies): the board is taken to
//! be on USB with the charger charging (GPIO 47 high); the NS4150B has no enable pin in the board
//! code and is taken as always on.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring};
use chips::audio::es8311::Es8311;
use chips::display::st7789::ST7789_240X240;
use chips::display::PanelSpec;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_I2S_OUT: u8 = 7;
pub const PIN_I2S_IN: u8 = 9;
pub const PIN_I2C_SCL: u8 = 12;
pub const PIN_I2C_SDA: u8 = 13;
pub const PIN_LCD_DC: u8 = 14;
pub const PIN_LCD_CS: u8 = 15;
pub const PIN_BACKLIGHT: u8 = 16;
pub const PIN_LCD_SCLK: u8 = 17;
pub const PIN_LCD_MOSI: u8 = 21;
pub const PIN_LED: u8 = 41;
pub const PIN_VOL_DOWN: u8 = 45;
pub const PIN_VOL_UP: u8 = 46;
pub const PIN_CHARGING: u8 = 47;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct AiVoxWiring;
impl Wiring for AiVoxWiring {
    /// GPIO 16 lights the panel.
    fn rails(&self, lines: &Lines) -> Rails { Rails { backlight: lines.average(PIN_BACKLIGHT, 0.0), ..Rails::default() } }
    fn watched_pins(&self) -> u64 { 1 << PIN_BACKLIGHT }
    fn load_ma(&self, r: &Rails) -> f64 { 100.0 + 60.0 * r.backlight }
    /// Guess: on USB the charger's status output says charging.
    fn inputs(&self, _: &Rails, _: Option<&PanelSpec>) -> Vec<(u8, bool)> { vec![(PIN_CHARGING, true)] }
}

pub fn board() -> Board {
    let codec = shared(Es8311::new());
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x18, &codec);
    let spi = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(ST7789_240X240, PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device("nulllab-ai-vox-v3"), AiVoxWiring)
        .with_key("boot", PIN_BOOT).with_key("vol+", PIN_VOL_UP).with_key("vol-", PIN_VOL_DOWN).with_strip("led", PIN_LED, 1)
        .with_audio_chip_out(PIN_I2S_OUT, &codec).with_audio_chip_in(PIN_I2S_IN, &codec)
        .with_i2c(i2c).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("nulllab-ai-vox-v3"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
