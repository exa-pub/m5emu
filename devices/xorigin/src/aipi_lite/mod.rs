//! XOrigin AiPi-Lite: a small magnetic AI gadget around an ESP32-S3 (WROOM, 16 MB flash, 8 MB
//! PSRAM) with a 128 × 128 TFT on SPI, an ES8311 codec with an amplifier enable and an analog
//! microphone, a WS2812, a right key (talk) and a left key (power), a power latch and a charger
//! whose status reaches GPIO 8.
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 16, 17 | LCD SCLK, MOSI              | 5, 4 | I2C SDA, SCL (ES8311 0x18)          |
//! | 15, 7 | LCD CS, D/C                  | 6, 14, 12 | I2S MCLK, BCLK, LRCK           |
//! | 18   | LCD reset                     | 11, 13 | I2S data to and from the ES8311   |
//! | 3    | backlight (PWM, high = lit)   | 9    | amplifier enable (high = on)        |
//! | 42   | right key (talk)              | 1    | left key (power)                    |
//! | 46   | WS2812                        | 10   | power latch (high = hold on)        |
//! | 8    | charger status (high = charging) | 2 | battery (ADC1_CH1)                 |
//!
//! Pins from xiaozhi-esp32 `main/boards/xorigin/aipi-lite/config.h` and `aipi-lite.cc` (the panel
//! driven by the ST7789 driver in SPI mode 0 at 20 MHz, BGR order, not inverted, X and Y swapped,
//! X mirrored, offsets 0; GPIO 10 held high through the RTC domain until the power key's long
//! press; `power_manager.h`: GPIO 8 high = charging).
//!
//! Guesses (in the README's discrepancies): the panel's controller is unresolved (ST7789 in
//! xiaozhi, ST7735 in a community trace); it is modelled as a DCS controller whose RAM is the
//! glass's 128 × 128, which is what drawing at offset 0 with X mirrored needs, BGR, mounted as the
//! swap and mirror imply; the board is taken to be on USB and charging (GPIO 8 high), so the latch
//! does not switch it off; the battery's ADC is not modelled; the amplifier is not named.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring};
use chips::audio::es8311::Es8311;
use chips::display::PanelSpec;
use std::sync::OnceLock;

pub const PIN_POWER_KEY: u8 = 1;
pub const PIN_BACKLIGHT: u8 = 3;
pub const PIN_I2C_SCL: u8 = 4;
pub const PIN_I2C_SDA: u8 = 5;
pub const PIN_LCD_DC: u8 = 7;
pub const PIN_CHARGING: u8 = 8;
pub const PIN_PA: u8 = 9;
pub const PIN_I2S_OUT: u8 = 11;
pub const PIN_I2S_IN: u8 = 13;
pub const PIN_LCD_CS: u8 = 15;
pub const PIN_LCD_SCLK: u8 = 16;
pub const PIN_LCD_MOSI: u8 = 17;
pub const PIN_LCD_RST: u8 = 18;
pub const PIN_TALK: u8 = 42;
pub const PIN_LED: u8 = 46;

/// Guess: a DCS controller with 128 × 128 of RAM behind the glass, BGR filter, mounted a quarter
/// turn with its gate lines reversed: what xiaozhi's swap of X and Y and mirror of X need to show
/// the picture upright.
pub const PANEL_AIPI: PanelSpec = PanelSpec { bgr_glass: true, swap_xy: true, rows_reversed: true, ..PanelSpec::dcs("TFT-128x128-AiPi", 128, 128, [0, 0, 0]) };

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct AipiWiring;
impl Wiring for AipiWiring {
    /// GPIO 3 lights the panel, GPIO 18 resets it, GPIO 9 enables the amplifier.
    fn rails(&self, lines: &Lines) -> Rails {
        Rails { panel_reset: lines.driven(PIN_LCD_RST) == Some(false), backlight: lines.average(PIN_BACKLIGHT, 0.0),
                audio_out_power: lines.driven(PIN_PA) == Some(true), ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_LCD_RST | 1 << PIN_BACKLIGHT | 1 << PIN_PA }
    fn load_ma(&self, r: &Rails) -> f64 { 90.0 + 40.0 * r.backlight }
    /// Guess: on USB the charger's status output says charging.
    fn inputs(&self, _: &Rails, _: Option<&PanelSpec>) -> Vec<(u8, bool)> { vec![(PIN_CHARGING, true)] }
}

pub fn board() -> Board {
    let codec = shared(Es8311::new());
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x18, &codec);
    let spi = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(PANEL_AIPI, PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device("aipi-lite"), AipiWiring)
        .with_key("talk", PIN_TALK).with_key("power", PIN_POWER_KEY).with_strip("led", PIN_LED, 1)
        .with_audio_chip_out(PIN_I2S_OUT, &codec).with_audio_chip_in(PIN_I2S_IN, &codec)
        .with_i2c(i2c).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("aipi-lite"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
