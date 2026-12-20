//! GenjuTech (亘具科技) ESP32-S3 1.54" TFT: an ESP32-S3 with a 240 × 240 ST7789 on SPI, an ES8311
//! codec (speaker amplifier enabled by GPIO 21, an analog microphone), a WS2812, BOOT and volume
//! keys, a charger whose status reaches GPIO 16.
//!
//! | GPIO | wired to                    | GPIO | wired to                            |
//! | ---- | --------------------------- | ---- | ----------------------------------- |
//! | 4, 3 | LCD SCLK, MOSI              | 9, 8 | I2C SDA, SCL (ES8311 0x18)          |
//! | 6, 5 | LCD CS, D/C                 | 14, 13, 11 | I2S MCLK, BCLK, LRCK          |
//! | 7    | LCD reset                   | 10, 12 | I2S data to and from the ES8311   |
//! | 2    | backlight (PWM, high = lit) | 21   | amplifier enable (high = on)        |
//! | 0, 42, 41 | BOOT, volume up, down  | 1    | WS2812                              |
//! | 16   | charger status (high = charging) |  |                                    |
//!
//! Pins and parts from xiaozhi-esp32 `main/boards/genjutech-s3-1.54tft/config.h` and the board's
//! `.cc` (ST7789 in SPI mode 3, RGB order, inverted; the codec's output is never disabled because
//! "the display io and PA io conflict"); `power_manager.h` reads GPIO 16 as the charge status.
//!
//! Not modelled: the battery's ADC (ADC1 channel 4, which is GPIO 5, the LCD's D/C line in this
//! configuration). Guesses (in the README's discrepancies): the board is taken to be on USB with
//! the charger charging (GPIO 16 high); the amplifier and the microphone are not named.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring};
use chips::audio::es8311::Es8311;
use chips::display::st7789::ST7789_240X240;
use chips::display::PanelSpec;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_LED: u8 = 1;
pub const PIN_BACKLIGHT: u8 = 2;
pub const PIN_LCD_MOSI: u8 = 3;
pub const PIN_LCD_SCLK: u8 = 4;
pub const PIN_LCD_DC: u8 = 5;
pub const PIN_LCD_CS: u8 = 6;
pub const PIN_LCD_RST: u8 = 7;
pub const PIN_I2C_SCL: u8 = 8;
pub const PIN_I2C_SDA: u8 = 9;
pub const PIN_I2S_OUT: u8 = 10;
pub const PIN_I2S_IN: u8 = 12;
pub const PIN_CHARGING: u8 = 16;
pub const PIN_PA: u8 = 21;
pub const PIN_VOL_DOWN: u8 = 41;
pub const PIN_VOL_UP: u8 = 42;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct GenjuWiring;
impl Wiring for GenjuWiring {
    /// GPIO 2 lights the panel, GPIO 7 resets it, GPIO 21 enables the amplifier.
    fn rails(&self, lines: &Lines) -> Rails {
        Rails { panel_reset: lines.driven(PIN_LCD_RST) == Some(false), backlight: lines.average(PIN_BACKLIGHT, 0.0),
                audio_out_power: lines.driven(PIN_PA) == Some(true), ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_LCD_RST | 1 << PIN_BACKLIGHT | 1 << PIN_PA }
    fn load_ma(&self, r: &Rails) -> f64 { 100.0 + 60.0 * r.backlight }
    /// Guess: on USB the charger's status output says charging.
    fn inputs(&self, _: &Rails, _: Option<&PanelSpec>) -> Vec<(u8, bool)> { vec![(PIN_CHARGING, true)] }
}

pub fn board() -> Board {
    let codec = shared(Es8311::new());
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x18, &codec);
    let spi = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(ST7789_240X240, PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device("genjutech-s3-1.54tft"), GenjuWiring)
        .with_key("boot", PIN_BOOT).with_key("vol+", PIN_VOL_UP).with_key("vol-", PIN_VOL_DOWN).with_strip("led", PIN_LED, 1)
        .with_audio_chip_out(PIN_I2S_OUT, &codec).with_audio_chip_in(PIN_I2S_IN, &codec)
        .with_i2c(i2c).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("genjutech-s3-1.54tft"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }

    #[test]
    fn the_charger_says_charging() { assert_eq!(GenjuWiring.inputs(&Rails::default(), None), vec![(PIN_CHARGING, true)]); }
}
