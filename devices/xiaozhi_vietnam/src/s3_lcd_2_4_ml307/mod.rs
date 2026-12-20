//! Xiaozhi AI-IoT Vietnam S3 LCD 2.4 ML307: an ESP32-S3 with a 2.4" 320 × 240 ILI9341 on SPI, an
//! ES8311 codec and an ES7210 (the microphones and the echo reference) on I2C, a WS2812, BOOT and
//! two volume keys. Despite its name the board's code is a Wi-Fi board: no modem is driven.
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 1, 2 | I2C SDA, SCL (ES8311 0x18, ES7210 0x41) | 38, 14, 13 | I2S MCLK, BCLK, LRCK |
//! | 5, 8 | LCD SCLK, MOSI                | 45, 12 | I2S data to the ES8311, from the ES7210 |
//! | 7, 6 | LCD CS, D/C                   | 4, 42 | LCD reset, backlight (PWM, high = lit) |
//! | 0    | BOOT key                      | 3, 46 | volume up, down keys               |
//! | 48   | WS2812                        |      |                                     |
//!
//! Pins from the fork's `main/boards/xiaozhi-ai-iot-vietnam-s3-lcd-2.4-ml307/config.h` (the
//! ES7210 at 82h, 8-bit) and its board code (the ILI9341 driver in SPI mode 0 at 40 MHz, RGB
//! order, not inverted; landscape by default: X and Y swapped, both mirrored; no amplifier
//! enable).
//!
//! Guesses (in the README's discrepancies): the glass's mounting is what xiaozhi's swap and
//! mirrors imply; the amplifier, if any, is always on.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring};
use chips::audio::es7210::Es7210;
use chips::audio::es8311::Es8311;
use chips::display::ili9341::ILI9341;
use chips::display::PanelSpec;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_I2C_SDA: u8 = 1;
pub const PIN_I2C_SCL: u8 = 2;
pub const PIN_VOL_UP: u8 = 3;
pub const PIN_LCD_RST: u8 = 4;
pub const PIN_LCD_SCLK: u8 = 5;
pub const PIN_LCD_DC: u8 = 6;
pub const PIN_LCD_CS: u8 = 7;
pub const PIN_LCD_MOSI: u8 = 8;
pub const PIN_I2S_IN: u8 = 12;
pub const PIN_BACKLIGHT: u8 = 42;
pub const PIN_I2S_OUT: u8 = 45;
pub const PIN_VOL_DOWN: u8 = 46;
pub const PIN_LED: u8 = 48;

/// The 2.4" glass: the ILI9341's 240 × 320 mounted landscape and half a turn (xiaozhi mirrors both
/// axes as well as swapping them).
pub const ILI9341_LCD24: PanelSpec = PanelSpec { swap_xy: true, upside_down: true, ..ILI9341.glass("ILI9341-320x240", 240, 320, 0, 0) };

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct Lcd24Wiring;
impl Wiring for Lcd24Wiring {
    fn rails(&self, lines: &Lines) -> Rails {
        Rails { backlight: lines.average(PIN_BACKLIGHT, 0.0), panel_reset: lines.driven(PIN_LCD_RST) == Some(false), ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_BACKLIGHT | 1 << PIN_LCD_RST }
    fn load_ma(&self, r: &Rails) -> f64 { 130.0 + 80.0 * r.backlight }
}

pub fn board() -> Board {
    let (codec, adc) = (shared(Es8311::new()), shared(Es7210::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x18, &codec).chip(0x41, &adc);
    let spi = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(ILI9341_LCD24, PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device("xiaozhi-vietnam-s3-lcd-2.4-ml307"), Lcd24Wiring)
        .with_key("boot", PIN_BOOT).with_key("vol+", PIN_VOL_UP).with_key("vol-", PIN_VOL_DOWN).with_strip("led", PIN_LED, 1)
        // echo reference: xiaozhi's xiaozhi-ai-iot-vietnam-s3-lcd-2.4-ml307/config.h (TienHuyIoT
        // fork) sets AUDIO_INPUT_REFERENCE (BoxAudioCodec takes the reference from TDM slot 1, the
        // ES7210's MIC3); no schematic is published: unverified
        .with_audio_in(PIN_I2S_IN, &adc).with_audio_chip_out(PIN_I2S_OUT, &codec).with_audio_reference(PIN_I2S_IN, PIN_I2S_OUT, chips::audio::es7210::MIC3)
        .with_i2c(i2c).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("xiaozhi-vietnam-s3-lcd-2.4-ml307"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
