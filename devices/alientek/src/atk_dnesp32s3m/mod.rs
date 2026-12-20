//! Alientek ESP32 AI Chat Robot (ATK-DNESP32S3M on its audio carrier): the DNESP32S3M mini
//! system board (an ATK-MWS3S N16R8 module, ESP32-S3R8 with 16 MB flash, and a 0.96" 160 × 80
//! TFT driven with esp_lcd's ST7789 driver) plugged into a carrier with an ES8388 codec, its
//! amplifier and speaker, a microphone, a headphone jack and the BOOT, VOL+ and VOL- keys.
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 4, 5 | I2C SDA, SCL (ES8388 0x10)    | 6, 7, 16 | I2S MCLK, BCLK, LRCK            |
//! | 12, 11 | LCD SCLK, MOSI              | 15, 17 | I2S data to and from the ES8388   |
//! | 39, 40 | LCD CS, D/C                 | 38, 41 | LCD reset, backlight (PWM, high = lit) |
//! | 42   | amplifier enable (high = on)  | 3    | headphone detect (high = unplugged) |
//! | 0    | BOOT key                      | 48, 47 | VOL+, VOL- keys                   |
//! | 1    | LED                           |      |                                     |
//!
//! Pins from xiaozhi-esp32 `main/boards/alientek/atk-dnesp32s3m-wifi/config.h` and
//! `atk_dnesp32s3m.cc` (the panel: SPI mode 0 at 60 MHz, BGR order, inverted, X and Y swapped
//! and Y mirrored, gap (1, 26); GPIO 42 set high while GPIO 3 reads high, low when it falls).
//!
//! Guesses (in the README's discrepancies): the 160 × 80 glass is taken to be the usual
//! ST7735S module (132 × 162 RAM, the glass at column 26, row 1: the gap xiaozhi gives it); what
//! drives GPIO 3 is taken to be the jack's switch to ground when a plug is in, with the SoC's
//! pull-up (xiaozhi enables it) otherwise; the amplifier's part is not known, its enable is GPIO 42
//! high; the LED on GPIO 1 is a plain LED, high = lit, as on the ATK-DNESP32S3.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring};
use chips::audio::es8388::{Es8388, Output};
use chips::display::st7735s::ST7735S_80X160;
use chips::display::PanelSpec;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_LED: u8 = 1;
pub const PIN_I2C_SDA: u8 = 4;
pub const PIN_I2C_SCL: u8 = 5;
pub const PIN_LCD_MOSI: u8 = 11;
pub const PIN_LCD_SCLK: u8 = 12;
pub const PIN_I2S_OUT: u8 = 15;
pub const PIN_I2S_IN: u8 = 17;
pub const PIN_LCD_RST: u8 = 38;
pub const PIN_LCD_CS: u8 = 39;
pub const PIN_LCD_DC: u8 = 40;
pub const PIN_BACKLIGHT: u8 = 41;
pub const PIN_SPK_EN: u8 = 42;
pub const PIN_VOL_DOWN: u8 = 47;
pub const PIN_VOL_UP: u8 = 48;

/// The 0.96" glass mounted landscape: the ST7735S's 80 × 160 window turned a quarter, its source
/// lines the other way (what xiaozhi's swap with MY alone puts upright).
pub const ST7735S_DNESP32S3M: PanelSpec = PanelSpec { swap_xy: true, upside_down: false, cols_reversed: true, ..ST7735S_80X160 };

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct RobotWiring;
impl Wiring for RobotWiring {
    /// The backlight, the panel's reset, the amplifier's enable and the LED are SoC pins.
    fn rails(&self, lines: &Lines) -> Rails {
        Rails { backlight: lines.average(PIN_BACKLIGHT, 0.0), panel_reset: lines.driven(PIN_LCD_RST) == Some(false),
                audio_out_power: lines.driven(PIN_SPK_EN) == Some(true),
                outputs: vec![("led", (lines.driven(PIN_LED) == Some(true)) as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_BACKLIGHT | 1 << PIN_LCD_RST | 1 << PIN_SPK_EN | 1 << PIN_LED }
    fn load_ma(&self, r: &Rails) -> f64 { 110.0 + 30.0 * r.backlight + if r.audio_out_power { 20.0 } else { 0.0 } }
}

pub fn board() -> Board {
    let codec = shared(Es8388::new(Output::Out1));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x10, &codec);
    let spi = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(ST7735S_DNESP32S3M, PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device("atk-dnesp32s3m"), RobotWiring)
        .with_key("boot", PIN_BOOT).with_key("vol+", PIN_VOL_UP).with_key("vol-", PIN_VOL_DOWN)
        .with_audio_chip_out(PIN_I2S_OUT, &codec).with_audio_chip_in(PIN_I2S_IN, &codec)
        .with_i2c(i2c).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("atk-dnesp32s3m"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
