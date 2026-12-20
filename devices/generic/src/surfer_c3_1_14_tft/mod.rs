//! Surfer ESP32-C3 1.14" TFT: an unbranded ESP32-C3 board (16 MB flash) after LCKFB's SZPI C3,
//! with a 1.14" 135 × 240 ST7789 on SPI (its backlight moved to GPIO 13), an ES8311 codec, the
//! BOOT key and a battery monitored on GPIO 2.
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 3, 5 | LCD SCLK, MOSI                | 0, 1 | I2C SDA, SCL (ES8311 0x18)          |
//! | 4, 6 | LCD CS, D/C (no reset)        | 10, 8, 12 | I2S MCLK, BCLK, LRCK           |
//! | 13   | backlight (PWM, high = lit)   | 11, 7 | I2S data to and from the ES8311    |
//! | 9    | BOOT key                      | 2    | battery (ADC1_CH2)                  |
//!
//! Pins from xiaozhi-esp32 `main/boards/surfer-c3-1.14tft/config.h`, its README (after the SZPI C3,
//! the backlight pin changed, an ADC battery input added, 16 MB of flash) and the board's `.cc`
//! (the ST7789 in SPI mode 0, RGB order, inverted, X and Y swapped, X mirrored, offsets 40 / 53).
//!
//! Not modelled: the battery (the firmware reads 0 V on GPIO 2). Guesses (in the README's
//! discrepancies): the 1.14" glass sits at (52, 40) of the ST7789's RAM, the usual 135 × 240 module
//! (xiaozhi's swapped offsets 40 / 53), turned as the swap and mirror need; the amplifier, if any,
//! has no enable pin in the board code and is taken as always on.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring};
use chips::audio::es8311::Es8311;
use chips::display::st7789::ST7789;
use chips::display::PanelSpec;
use std::sync::OnceLock;

pub const PIN_I2C_SDA: u8 = 0;
pub const PIN_I2C_SCL: u8 = 1;
pub const PIN_LCD_SCLK: u8 = 3;
pub const PIN_LCD_CS: u8 = 4;
pub const PIN_LCD_MOSI: u8 = 5;
pub const PIN_LCD_DC: u8 = 6;
pub const PIN_I2S_IN: u8 = 7;
pub const PIN_BOOT: u8 = 9;
pub const PIN_I2S_OUT: u8 = 11;
pub const PIN_BACKLIGHT: u8 = 13;

/// The 1.14" glass: 135 × 240 at (52, 40) of the ST7789's RAM, drawn landscape.
pub const ST7789_135X240_SURFER: PanelSpec = PanelSpec { swap_xy: true, rows_reversed: true, ..ST7789.glass("ST7789-135x240-Surfer", 135, 240, 52, 40) };

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct SurferWiring;
impl Wiring for SurferWiring {
    /// GPIO 13 lights the panel.
    fn rails(&self, lines: &Lines) -> Rails { Rails { backlight: lines.average(PIN_BACKLIGHT, 0.0), ..Rails::default() } }
    fn watched_pins(&self) -> u64 { 1 << PIN_BACKLIGHT }
    fn load_ma(&self, r: &Rails) -> f64 { 70.0 + 40.0 * r.backlight }
}

pub fn board() -> Board {
    let codec = shared(Es8311::new());
    let spi = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(ST7789_135X240_SURFER, PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device("surfer-c3-1.14tft"), SurferWiring)
        .with_key("boot", PIN_BOOT)
        .with_audio_chip_out(PIN_I2S_OUT, &codec).with_audio_chip_in(PIN_I2S_IN, &codec)
        .with_i2c(I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x18, &codec)).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("surfer-c3-1.14tft"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
