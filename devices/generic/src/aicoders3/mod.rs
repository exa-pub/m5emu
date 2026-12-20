//! "AiCoderS3": an ESP32-S3 board with a 240 × 296 ST7789V on SPI, an ES8311 codec (its
//! microphone and the speaker through an amplifier enabled by GPIO 9), a WS2812, BOOT and a
//! battery on a divider.
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 2, 1 | I2C SDA, SCL (ES8311 0x18)    | 4, 8, 6 | I2S MCLK, BCLK, LRCK             |
//! | 18, 17 | LCD SCLK, MOSI              | 5, 7 | I2S data to and from the ES8311     |
//! | 21, 16 | LCD CS, D/C                 | 15, 13 | LCD reset, backlight (PWM, high = lit) |
//! | 9    | speaker enable (high = on)    | 48   | WS2812                              |
//! | 0    | BOOT key                      | 10   | battery (ADC)                       |
//!
//! Pins from RealDeco's ESPHome configuration (`devices/Under_Development/testing/AiCoderS3.yaml`:
//! the `mipi_spi` ST7789V at 240 × 296, rotated 180° and mirrored in X; the ES8311 at 16 bits on
//! I2C bus A; the speaker's enable on GPIO 9; the battery on GPIO 10 at 12 dB).
//!
//! Guesses (in the README's discrepancies): the glass is taken to be 296 rows of the ST7789V's 320
//! at row 0 and its mounting what the configuration's rotation and mirror put upright; the
//! battery's divider 1:2; the module an N16R8 (the configuration's 16 MB flash and octal PSRAM).
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring};
use chips::audio::es8311::Es8311;
use chips::audio::ns4150b::Ns4150b;
use chips::display::st7789::ST7789;
use chips::display::PanelSpec;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_I2C_SCL: u8 = 1;
pub const PIN_I2C_SDA: u8 = 2;
pub const PIN_I2S_OUT: u8 = 5;
pub const PIN_I2S_IN: u8 = 7;
pub const PIN_SPK_EN: u8 = 9;
pub const PIN_BATTERY: u8 = 10;
pub const PIN_BACKLIGHT: u8 = 13;
pub const PIN_LCD_RST: u8 = 15;
pub const PIN_LCD_DC: u8 = 16;
pub const PIN_LCD_MOSI: u8 = 17;
pub const PIN_LCD_SCLK: u8 = 18;
pub const PIN_LCD_CS: u8 = 21;
pub const PIN_LED: u8 = 48;

/// The 240 × 296 glass: the first 296 rows of the ST7789V's 240 × 320 RAM; true colours without
/// INVON, which the configuration leaves off (`invert_colors: false`).
pub const ST7789_AICODER: PanelSpec = PanelSpec { ips: false, ..ST7789.glass("ST7789V-240x296", 240, 296, 0, 0) };

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct AiCoderWiring { amp: Shared<Ns4150b> }
impl Wiring for AiCoderWiring {
    /// The backlight, the panel's reset and the speaker's enable are SoC pins.
    fn rails(&self, lines: &Lines) -> Rails {
        let en = lines.driven(PIN_SPK_EN) == Some(true);
        self.amp.lock().unwrap().set_ctrl(en);
        Rails { backlight: lines.average(PIN_BACKLIGHT, 0.0), panel_reset: lines.driven(PIN_LCD_RST) == Some(false),
                outputs: vec![("speaker", en as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_SPK_EN | 1 << PIN_BACKLIGHT | 1 << PIN_LCD_RST }
    fn load_ma(&self, r: &Rails) -> f64 { 120.0 + 60.0 * r.backlight }
}

pub fn board() -> Board {
    let (codec, amp) = (shared(Es8311::new()), shared(Ns4150b::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x18, &codec);
    let spi = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(ST7789_AICODER, PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device("aicoders3"), AiCoderWiring { amp: amp.clone() })
        .with_key("boot", PIN_BOOT).with_strip("led", PIN_LED, 1).with_battery_divider(PIN_BATTERY, 0.5)
        .with_audio_chip_out_then(PIN_I2S_OUT, &codec, &amp).with_audio_chip_in(PIN_I2S_IN, &codec)
        .with_i2c(i2c).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("aicoders3"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
