//! LC-S3-WIFI-1.54TFT: an unbranded ESP32-S3 xiaozhi board (it follows GenjuTech's design) with
//! a 240 × 240 ST7789 on SPI, an ES8311 codec (speaker amplifier enabled by GPIO 8, an analog
//! microphone), a single-colour LED, a relay LED output, BOOT and volume keys, a charger whose
//! status reaches GPIO 38.
//!
//! | GPIO | wired to                    | GPIO | wired to                            |
//! | ---- | --------------------------- | ---- | ----------------------------------- |
//! | 14, 15 | LCD SCLK, MOSI            | 7, 6 | I2C SDA, SCL (ES8311 0x18)          |
//! | 13, 10 | LCD CS, D/C               | 5, 4, 2 | I2S MCLK, BCLK, LRCK             |
//! | 16   | LCD reset                   | 1, 3 | I2S data to and from the ES8311     |
//! | 21   | backlight (PWM, high = lit) | 8    | amplifier enable (high = on)        |
//! | 0, 40, 39 | BOOT, volume up, down  | 46   | LED                                 |
//! | 38   | charger status (high = charging) | 17 | relay LED                         |
//!
//! Pins and parts from xiaozhi-esp32 `main/boards/lc-s3-wifi-1.54tft/config.h`, its README
//! (ST7789 in SPI mode 0 at 40 MHz, PA on GPIO 8, LED on GPIO 46, charge detect on GPIO 38) and
//! the board's `.cc` (RGB order, inverted; a `SingleLed`, which is a WS2812, on GPIO 46).
//!
//! Not modelled: the battery's ADC (ADC1 channel 8) and the relay LED on GPIO 17. Guesses (in the
//! README's discrepancies): the board is taken to be on USB with the charger charging (GPIO 38
//! high); the LED is taken to be the WS2812 xiaozhi drives; amplifier and microphone are unnamed.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring};
use chips::audio::es8311::Es8311;
use chips::display::st7789::ST7789_240X240;
use chips::display::PanelSpec;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_I2S_OUT: u8 = 1;
pub const PIN_I2S_IN: u8 = 3;
pub const PIN_I2C_SCL: u8 = 6;
pub const PIN_I2C_SDA: u8 = 7;
pub const PIN_PA: u8 = 8;
pub const PIN_LCD_DC: u8 = 10;
pub const PIN_LCD_CS: u8 = 13;
pub const PIN_LCD_SCLK: u8 = 14;
pub const PIN_LCD_MOSI: u8 = 15;
pub const PIN_LCD_RST: u8 = 16;
pub const PIN_BACKLIGHT: u8 = 21;
pub const PIN_CHARGING: u8 = 38;
pub const PIN_VOL_DOWN: u8 = 39;
pub const PIN_VOL_UP: u8 = 40;
pub const PIN_LED: u8 = 46;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct LcWiring;
impl Wiring for LcWiring {
    /// GPIO 21 lights the panel, GPIO 16 resets it, GPIO 8 enables the amplifier.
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
    Board::new(family().device("lc-s3-wifi-1.54tft"), LcWiring)
        .with_key("boot", PIN_BOOT).with_key("vol+", PIN_VOL_UP).with_key("vol-", PIN_VOL_DOWN).with_strip("led", PIN_LED, 1)
        .with_audio_chip_out(PIN_I2S_OUT, &codec).with_audio_chip_in(PIN_I2S_IN, &codec)
        .with_i2c(i2c).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("lc-s3-wifi-1.54tft"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }

    #[test]
    fn the_amplifier_follows_gpio8() {
        let mut lines = Lines::default();
        lines.out_enable = 1 << PIN_PA;
        assert!(!LcWiring.rails(&lines).audio_out_power);
        lines.out_level = 1 << PIN_PA;
        assert!(LcWiring.rails(&lines).audio_out_power);
    }
}
