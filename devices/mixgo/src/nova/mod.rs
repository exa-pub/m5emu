//! MixGo Nova (元控·青春): an ESP32-S3 education board (8 MB flash, 2 MB quad PSRAM) with a 1.77"
//! 128 × 160 TFT on SPI that xiaozhi drives with its ST7789 driver at offsets (2, 1), an ES8374
//! codec, four WS2812, the BOOT key among its six keys, and sensors and ports xiaozhi leaves alone.
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 41, 40 | LCD SCLK, MOSI              | 37, 36 | I2C SDA, SCL (ES8374 0x10)        |
//! | 45, 18 | LCD CS, D/C (no reset)      | 35, 34, 47 | I2S MCLK, BCLK, LRCK          |
//! | 14   | backlight (PWM, high = lit)   | 48, 33 | I2S data to and from the ES8374   |
//! | 0    | BOOT key                      | 38   | WS2812 x4                           |
//!
//! Pins from xiaozhi-esp32 `main/boards/mixgo-nova/config.h`, `config.json` (quad PSRAM, 8 MB flash,
//! `CONFIG_LCD_ST7735_128X160`) and `mixgo-nova.cc` (the panel in SPI mode 0, RGB order, not
//! inverted, mirrored in both axes; a `CircularStrip` of 4 on GPIO 38; no amplifier pin).
//!
//! Not modelled: the MXC6655XA, MMC5603, the two LTR-553ALS, the IR, RFID and touch pads, the other
//! keys (xiaozhi uses none of them). Guesses (in the README's discrepancies): the panel's controller
//! is taken to be an ST7735S (132 × 162 of RAM, the glass at (2, 1), turned half round), as the
//! offsets and mirrors and the menuconfig name say; the amplifier is taken as always on.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring};
use chips::audio::es8374::{self, Es8374};
use chips::display::PanelSpec;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_BACKLIGHT: u8 = 14;
pub const PIN_LCD_DC: u8 = 18;
pub const PIN_I2S_IN: u8 = 33;
pub const PIN_I2C_SCL: u8 = 36;
pub const PIN_I2C_SDA: u8 = 37;
pub const PIN_LED: u8 = 38;
pub const PIN_LCD_MOSI: u8 = 40;
pub const PIN_LCD_SCLK: u8 = 41;
pub const PIN_LCD_CS: u8 = 45;
pub const PIN_I2S_OUT: u8 = 48;

/// Guess: an ST7735S (RAM 132 × 162) behind the 128 × 160 glass at (2, 1), turned half round.
pub const ST7735S_NOVA: PanelSpec = PanelSpec { upside_down: true, ..PanelSpec::dcs("ST7735S", 132, 162, [0x7c, 0x89, 0xf0]).glass("ST7735S-128x160-Nova", 128, 160, 2, 1) };

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct NovaWiring;
impl Wiring for NovaWiring {
    /// GPIO 14 lights the panel.
    fn rails(&self, lines: &Lines) -> Rails { Rails { backlight: lines.average(PIN_BACKLIGHT, 0.0), ..Rails::default() } }
    fn watched_pins(&self) -> u64 { 1 << PIN_BACKLIGHT }
    fn load_ma(&self, r: &Rails) -> f64 { 110.0 + 40.0 * r.backlight }
}

pub fn board() -> Board {
    let codec = shared(Es8374::new());
    let spi = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(ST7735S_NOVA, PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device("mixgo-nova"), NovaWiring)
        .with_key("boot", PIN_BOOT).with_strip("led", PIN_LED, 4)
        .with_audio_chip_out(PIN_I2S_OUT, &codec).with_audio_chip_in(PIN_I2S_IN, &codec)
        .with_i2c(I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(es8374::ADDRESS, &codec)).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("mixgo-nova"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
