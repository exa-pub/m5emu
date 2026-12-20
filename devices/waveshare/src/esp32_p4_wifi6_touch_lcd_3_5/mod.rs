//! Waveshare ESP32-P4-WIFI6-Touch-LCD-3.5: an ESP32-P4 (v1.x silicon for the factory image, whose
//! bootloader accepts chip revisions 1.00-1.99) with 16 MB of flash and 32 MB of PSRAM, a 3.5"
//! 320 × 480 IPS ST7796 on SPI2 (SCLK 21, MOSI 20, CS 23, D/C 26, reset 27; xiaozhi's
//! `esp32-p4-wifi6-touch-lcd-3.5/config.h`: BGR, inverted, mirrored in X), an FT6336 touch panel
//! (FT5x06 protocol, I2C 0x38, reset 29, INT 50) and the ES8311 (I2C 0x18; I2S MCLK 13, BCLK 12,
//! WS 10, DOUT 9, DIN 11) on the I2C bus at SDA 7, SCL 8, and a bare ESP32-C6 co-processor on SDIO
//! slot 1, its enable on GPIO 54 (ESP-Hosted's default for the P4). Not modelled: the NS4150B's
//! enable (GPIO 53), the backlight's PWM (GPIO 28; LEDC is not modelled on the P4, the backlight is
//! taken as on), the AXP2101 the schematic shows (no firmware here talks to it), the OV5647 on the
//! MIPI-CSI connector.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring};
use chips::audio::es8311::{self, Es8311};
use chips::display::st7796::ST7796;
use chips::display::PanelSpec;
use chips::touch::ft6336u::{self, Ft6336u};
use esp_soc::coproc::CoprocessorWiring;
use chips::storage::sdcard::SdCard;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 35;
pub const PIN_I2C_SDA: u8 = 7;
pub const PIN_I2C_SCL: u8 = 8;
pub const PIN_I2S_DOUT: u8 = 9;
pub const PIN_I2S_DIN: u8 = 11;
pub const PIN_LCD_MOSI: u8 = 20;
pub const PIN_LCD_SCLK: u8 = 21;
pub const PIN_LCD_CS: u8 = 23;
pub const PIN_LCD_DC: u8 = 26;
pub const PIN_TOUCH_INT: u8 = 50;
pub const PIN_C6_ENABLE: u8 = 54;

/// The IPS glass in front of the ST7796: the firmware inverts it, sets BGR and mirrors X for an
/// upright, true-coloured picture.
pub const ST7796_P4_3_5: PanelSpec = PanelSpec { name: "ST7796-P4-3.5", ips: true, bgr_glass: true, cols_reversed: true, ..ST7796 };

pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct Lcd35Wiring;
impl Wiring for Lcd35Wiring {
    fn rails(&self, _: &Lines) -> Rails { Rails { powered: true, panel_power: true, backlight: 1.0, ..Rails::default() } }
    fn watched_pins(&self) -> u64 { 0 }
    fn load_ma(&self, _: &Rails) -> f64 { 220.0 }
}

pub fn board() -> Board {
    let (codec, touch) = (shared(Es8311::new()), shared(Ft6336u::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(es8311::address(false), &codec).chip(ft6336u::ADDRESS, &touch);
    let spi = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(ST7796_P4_3_5, PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device("esp32-p4-wifi6-touch-lcd-3.5"), Lcd35Wiring)
        .with_touch(&touch, Some(PIN_TOUCH_INT), 320, 480)
        .with_key("boot", PIN_BOOT)
        .with_audio_chip_out(PIN_I2S_DOUT, &codec).with_audio_chip_in(PIN_I2S_DIN, &codec)
        .with_i2c(i2c).with_spi(spi)
        .with_coprocessor(CoprocessorWiring { soc: "esp32c6", enable_pin: PIN_C6_ENABLE, sdio_slot: 1, flash_mb: 8 })
        // the microSD socket on slot 0's IO MUX pins (Waveshare-ESP32-components f4968653,
        // `bsp/esp32_p4_wifi6_touch_lcd_3_5/include/bsp/esp32_p4_wifi6_touch_lcd_3_5.h` L60-65),
        // its supply switch on by default as on the 4B (the board's schematic: Q1, R27 to GND)
        .with_sd_card(crate::esp32_p4_wifi6_touch_lcd::SD_PINS, Some(SdCard::formatted(64)))
        .ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("esp32-p4-wifi6-touch-lcd-3.5"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
