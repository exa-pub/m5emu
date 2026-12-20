//! Espressif ESP-SensairShuttle: an ESP32-C5-WROOM-1-N16R8 (16 MB flash, 8 MB quad PSRAM) with a
//! 1.83" 240 × 284 ST7789P3 on SPI and a CST816D touch panel over it, an electret microphone on the
//! SoC's ADC, a speaker driven by the SoC's I2S as PDM through an NS4150B, a BMI270 and a BMM350,
//! and the BOOT key.
//!
//! | GPIO | wired to                          | GPIO | wired to                          |
//! | ---- | --------------------------------- | ---- | --------------------------------- |
//! | 24, 23 | LCD SCLK, MOSI                  | 25, 26 | LCD CS, D/C (no reset line)     |
//! | 2, 3 | I2C SDA, SCL (CST816D 0x15)       | 28   | BOOT key (low = pressed)          |
//! | 7, 8 | PDM speaker P, N (N inverted)     | 1    | NS4150B CTRL (high = on)          |
//! | 6    | microphone (ADC1 channel 5)       |      |                                   |
//!
//! Pins from xiaozhi-esp32 v2.6.0 `main/boards/espressif/esp-sensairshuttle` (config.h;
//! `esp-sensairshuttle.cc`: the ST7789 through the ILI9341 driver with its own init table, the axes
//! swapped and Y mirrored with an X gap of 36, inverted; the CST816D polled, a touch released
//! toggling the chat; `adc_pdm_audio_codec.cc`: the ADC continuous mode and I2S PDM TX).
//!
//! Guesses (README, known discrepancies): the glass is the 284 rows of the RAM from row 36 (xiaozhi's
//! gap, on the RAM's rows once it swaps the axes) and its backlight is always lit (no pin in
//! xiaozhi's config); the microphone and the PDM speaker are not modelled; the BMI270 and the
//! BMM350 (addresses not in the sources at hand) and the WS2812 are left out.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring};
use chips::display::st7789::ST7789;
use chips::display::PanelSpec;
use chips::touch::cst816::{self, Cst816, Variant as TouchVariant};
use std::sync::OnceLock;

pub const PIN_PA: u8 = 1;
pub const PIN_I2C_SDA: u8 = 2;
pub const PIN_I2C_SCL: u8 = 3;
pub const PIN_LCD_MOSI: u8 = 23;
pub const PIN_LCD_SCLK: u8 = 24;
pub const PIN_LCD_CS: u8 = 25;
pub const PIN_LCD_DC: u8 = 26;
pub const PIN_BOOT: u8 = 28;

/// The 1.83" glass: 284 rows of the RAM from row 36.
pub const ST7789P3_SENSAIR: PanelSpec = ST7789.glass("ST7789P3-240x284", 240, 284, 0, 36);

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct SensairWiring;
impl Wiring for SensairWiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let pa = lines.driven(PIN_PA) == Some(true);
        Rails { backlight: 1.0, outputs: vec![("speaker", pa as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_PA }
}

pub fn board() -> Board {
    let touch = shared(Cst816::new(TouchVariant::Cst816d));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(cst816::ADDRESS, &touch);
    let spi = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(ST7789P3_SENSAIR, PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device("esp-sensairshuttle"), SensairWiring)
        .with_touch(&touch, None, 240, 284).with_key("boot", PIN_BOOT)
        .with_i2c(i2c).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("esp-sensairshuttle"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
