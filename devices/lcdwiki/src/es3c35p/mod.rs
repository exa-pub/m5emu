//! LCDWIKI ES3C35P: a bare ESP32-S3 (16 MB flash, 8 MB octal PSRAM) module behind a 3.5" 320 × 480
//! IPS panel with an ST77922 on quad SPI and its touch side on I2C, an ES8311 codec with an
//! SC8002B amplifier, a WS2812, BOOT.
//!
//! | GPIO | wired to                         | GPIO | wired to                           |
//! | ---- | -------------------------------- | ---- | ---------------------------------- |
//! | 38, 39 | I2C SDA, SCL (ES8311 0x18, ST77922 touch 0x55) | 47, 48 | touch INT, reset (low) |
//! | 12, 10 | LCD SCLK, CS                   | 11, 13, 14, 9 | LCD QSPI data 0..3        |
//! | 41   | backlight (high = lit)           | 1    | SC8002B shutdown (low = playing)   |
//! | 17, 18, 21 | I2S MCLK, BCLK, LRCK       | 15, 16 | I2S data to and from the ES8311  |
//! | 40   | WS2812                           | 0    | BOOT key (low = pressed)           |
//!
//! Pins from xiaozhi-esp32 v2.6.0 `main/boards/lcdwiki-es3c35p` (config.h L10-52; the `.cc` L21-70,
//! L228-320: the ST77922 on QSPI with LCDWIKI's initialisation, BGR, not inverted, no rotation;
//! the touch side at 0x55 reset on GPIO48; the amplifier's enable inverted, `pa_inverted`).
//!
//! Guesses (README, known discrepancies): the battery divider and the microSD card are not
//! modelled; the touch controller's interrupt line is not read by the image.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring, NO_PIN};
use chips::audio::es8311::Es8311;
use chips::display::st77922::ST77922;
use chips::display::PanelSpec;
use chips::touch::st77922::{self as touch, St77922Touch};
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_PA: u8 = 1;
pub const PIN_LCD_D0: u8 = 11;
pub const PIN_LCD_CS: u8 = 10;
pub const PIN_LCD_SCLK: u8 = 12;
pub const PIN_I2S_OUT: u8 = 15;
pub const PIN_I2S_IN: u8 = 16;
pub const PIN_I2C_SDA: u8 = 38;
pub const PIN_I2C_SCL: u8 = 39;
pub const PIN_LED: u8 = 40;
pub const PIN_BACKLIGHT: u8 = 41;
pub const PIN_TOUCH_INT: u8 = 47;
pub const PIN_TOUCH_RESET: u8 = 48;

/// The 3.5" glass behind the ST77922: LCDWIKI's image draws it BGR and not inverted.
pub const ST77922_ES3C35P: PanelSpec = PanelSpec { name: "ST77922-ES3C35P", bgr_glass: true, ..ST77922 };

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct Es3c35pWiring;
impl Wiring for Es3c35pWiring {
    /// GPIO 41 lights the panel; GPIO 1 low takes the SC8002B out of shutdown.
    fn rails(&self, lines: &Lines) -> Rails {
        Rails { backlight: lines.average(PIN_BACKLIGHT, 0.0), touch_reset: lines.driven(PIN_TOUCH_RESET) == Some(false),
                audio_out_power: lines.driven(PIN_PA) == Some(false), ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_BACKLIGHT | 1 << PIN_PA | 1 << PIN_TOUCH_RESET }
    fn load_ma(&self, r: &Rails) -> f64 { 120.0 + 140.0 * r.backlight }
}

pub fn board() -> Board {
    let (codec, tp) = (shared(Es8311::new()), shared(St77922Touch::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x18, &codec).chip(touch::ADDRESS, &tp);
    let lcd = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_D0, None).panel(ST77922_ES3C35P, PIN_LCD_CS, NO_PIN);
    Board::new(family().device("es3c35p"), Es3c35pWiring)
        .with_touch(&tp, Some(PIN_TOUCH_INT), 320, 480)
        .with_key("boot", PIN_BOOT).with_strip("led", PIN_LED, 1)
        .with_audio_chip_out(PIN_I2S_OUT, &codec).with_audio_chip_in(PIN_I2S_IN, &codec)
        .with_i2c(i2c).with_spi(lcd).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("es3c35p"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
