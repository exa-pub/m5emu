//! Labplus Ledong V2 (乐动掌控 V2): the mPython V3's ESP32-S3 core (16 MB flash, 8 MB quad PSRAM)
//! with its 320 × 172 JD9853 LCD, ES8388 codec and keys, plus an STM8 co-processor on the I2C
//! bus (motors, the battery and the LCD's reset), a camera and a buzzer.
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 44, 43 | I2C SDA, SCL (ES8388 0x10, STM8 0x11) | 39, 41, 42 | I2S MCLK, BCLK, LRCK |
//! | 36, 37 | LCD SCK, SDA (no CS line)   | 38, 40 | I2S data to and from the ES8388   |
//! | 35   | LCD D/C                       | 34   | LCD backlight (high = lit)          |
//! | 0, 46 | keys A, B (low = pressed)    | 16   | RGB LED                             |
//!
//! Pins from xiaozhi-esp32 `main/boards/labplus/ledong-v2/config.h` and `labplus_ledong_v2.cc`
//! (the panel selected for good, `LCD_CS_PIN GPIO_NUM_NC`; its reset not on the SoC but asked of
//! the STM8 at 0x11 with command 04h; the ST7789 driver, swap and both mirrors, gap 34) and the
//! board's README (8 MB PSRAM switched to quad, keys on IO0 and IO46, the RGB LED on IO16, the
//! buzzer on IO21, the sensors and the camera on I2C).
//!
//! Not modelled: the camera, the sensors and the touch keys (their parts are not named), the
//! buzzer, the sound trigger, the STM8's motors and battery reading; the STM8's reset of the LCD
//! (the panel is out of reset from power-on). Guesses (in the README's discrepancies): the
//! backlight's polarity and the panel's mounting are the mPython V3's (xiaozhi drives both boards
//! alike); the RGB LED is one WS2812.
use crate::mpython_v3::{LabplusWiring, JD9853_MPYTHON};
use board_kit::{shared, Board, Device, Family, I2cBus, SpiBus, NO_PIN};
use chips::audio::es8388::{Es8388, Output};
use chips::io_expander::stm8::{self, Stm8};
use std::sync::OnceLock;

pub const PIN_KEY_A: u8 = 0;
pub const PIN_LED: u8 = 16;
pub const PIN_BACKLIGHT: u8 = 34;
pub const PIN_LCD_DC: u8 = 35;
pub const PIN_LCD_SCLK: u8 = 36;
pub const PIN_LCD_MOSI: u8 = 37;
pub const PIN_I2S_OUT: u8 = 38;
pub const PIN_I2S_IN: u8 = 40;
pub const PIN_I2C_SCL: u8 = 43;
pub const PIN_I2C_SDA: u8 = 44;
pub const PIN_KEY_B: u8 = 46;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

pub fn board() -> Board {
    let (codec, mcu) = (shared(Es8388::new(Output::Out1)), shared(Stm8::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x10, &codec).chip(stm8::ADDRESS, &mcu);
    let spi = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(JD9853_MPYTHON, NO_PIN, PIN_LCD_DC);
    Board::new(family().device("ledong-v2"), LabplusWiring { backlight: PIN_BACKLIGHT })
        .with_key("a", PIN_KEY_A).with_key("b", PIN_KEY_B).with_strip("rgb", PIN_LED, 1)
        .with_audio_chip_out(PIN_I2S_OUT, &codec).with_audio_chip_in(PIN_I2S_IN, &codec)
        .with_i2c(i2c).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("ledong-v2"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
