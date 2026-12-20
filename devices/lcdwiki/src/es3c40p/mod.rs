//! LCDWIKI ES3C40P (also sold as Freenove's FNK0104 4.0" ESP32-S3 Display): the 4.0" sibling of the
//! ES3C28P, a bare ESP32-S3R8 with 16 MB of flash behind a 4.0" 320 × 480 IPS ST7796S on SPI with
//! an FT6336U touch panel, an ES8311 codec with an SC8002B amplifier (enabled by GPIO 1) and an
//! LMA2718B381-OA7 microphone, a WS2812B, the BOOT key and a microSD slot.
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 12, 11, 13 | LCD SCLK, MOSI, MISO    | 16, 15 | I2C SDA, SCL (ES8311 0x18, FT6336U 0x38) |
//! | 10, 46 | LCD CS, D/C (no reset)      | 4, 5, 7 | I2S MCLK, BCLK, LRCK             |
//! | 45   | backlight (PWM, high = lit)   | 8, 6 | I2S data to and from the ES8311     |
//! | 0    | BOOT key                      | 1    | SC8002B SHUTDOWN (low = on)         |
//! | 42   | WS2812B                       | 17, 18 | touch INT, RST                    |
//!
//! Pins from xiaozhi-esp32 (commit 2aadcea) `main/boards/quandong/esp32-s3-spi-4.0/config.h` and
//! its `.cc` (the ST7796 in SPI mode 0, BGR order, inverted, mirrored in X; the touch panel through
//! the FT5x06 driver, unmirrored; "IO1 is the audio enable, active low"), which the vendor's
//! schematic matches (see the README).
//!
//! Not modelled: the microSD slot (SDIO), the battery. Guesses (in the README's discrepancies): the
//! glass's source direction and colour filter are what xiaozhi's mirror and BGR settings imply; the
//! SC8002B's shutdown line is taken as the speaker's supply.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring};
use chips::audio::es8311::Es8311;
use chips::display::st7796::ST7796;
use chips::display::PanelSpec;
use chips::touch::ft6336u::{self, Ft6336u};
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_PA: u8 = 1;
pub const PIN_I2S_IN: u8 = 6;
pub const PIN_I2S_OUT: u8 = 8;
pub const PIN_LCD_CS: u8 = 10;
pub const PIN_LCD_MOSI: u8 = 11;
pub const PIN_LCD_SCLK: u8 = 12;
pub const PIN_LCD_MISO: u8 = 13;
pub const PIN_I2C_SCL: u8 = 15;
pub const PIN_I2C_SDA: u8 = 16;
pub const PIN_TOUCH_INT: u8 = 17;
pub const PIN_LED: u8 = 42;
pub const PIN_BACKLIGHT: u8 = 45;
pub const PIN_LCD_DC: u8 = 46;

/// The 4.0" IPS glass in front of the ST7796S: xiaozhi mirrors X and sets BGR for an upright,
/// true-coloured picture, so its source lines run the other way and its filter is BGR.
pub const ST7796S_ES3C40P: PanelSpec = PanelSpec { name: "ST7796S-ES3C40P", ips: true, bgr_glass: true, cols_reversed: true, ..ST7796 };

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct Es3c40pWiring;
impl Wiring for Es3c40pWiring {
    /// GPIO 45 lights the panel; GPIO 1 low takes the SC8002B out of shutdown.
    fn rails(&self, lines: &Lines) -> Rails {
        Rails { backlight: lines.average(PIN_BACKLIGHT, 0.0), audio_out_power: lines.driven(PIN_PA) == Some(false), ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_BACKLIGHT | 1 << PIN_PA }
    fn load_ma(&self, r: &Rails) -> f64 { 120.0 + 140.0 * r.backlight }
}

pub fn board() -> Board {
    let (codec, touch) = (shared(Es8311::new()), shared(Ft6336u::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x18, &codec).chip(ft6336u::ADDRESS, &touch);
    let spi = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, Some(PIN_LCD_MISO)).panel(ST7796S_ES3C40P, PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device("es3c40p"), Es3c40pWiring)
        .with_touch(&touch, Some(PIN_TOUCH_INT), 320, 480)
        .with_key("boot", PIN_BOOT).with_strip("led", PIN_LED, 1)
        .with_audio_chip_out(PIN_I2S_OUT, &codec).with_audio_chip_in(PIN_I2S_IN, &codec)
        .with_i2c(i2c).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("es3c40p"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
