//! CHD (虫洞) ESP32-S3-EYE: an ESP32-S3-WROOM-1 board that keeps the display and camera wiring of
//! Espressif's ESP32-S3-EYE (a 240 × 240 ST7789 on SPI, a DVP camera whose SCCB shares the I2C
//! bus on GPIO 4 and 5) and adds an ES8311 codec with an amplifier enabled by GPIO 40.
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 21, 47 | LCD SCLK, MOSI              | 4, 5 | I2C SDA, SCL (ES8311 0x18, camera)  |
//! | 44, 43 | LCD CS, D/C (no reset line) | 2, 42, 45 | I2S MCLK, BCLK, LRCK           |
//! | 48   | backlight (PWM, high = lit)   | 46, 41 | I2S data to and from the ES8311   |
//! | 0    | BOOT                          | 40   | amplifier enable (high = on)        |
//! | 15, 13 | camera XCLK, PCLK           | 6, 7 | camera VSYNC, HREF                  |
//! | 11, 9, 8, 10, 12, 18, 17, 16 | camera D0..D7 |  |                                   |
//!
//! Pins and parts from xiaozhi-esp32 (commit 2aadcea) `main/boards/chd/chd-esp32s3-eye/config.h`
//! and `chd_esp32s3_eye_board.cc` (ST7789 in SPI mode 0, RGB order, inverted, no reset line; the
//! camera's SCCB on the codec's I2C port, `pin_sscb_sda = -1`; `Es8311AudioCodec` with the PA
//! pin), the module from the board's README.
//!
//! Guesses (in the README's discrepancies): the camera sensor is not named; it is taken to be
//! the OV2640 of the ESP32-S3-EYE, whose camera and display pins this board repeats one for one.
//! The amplifier and the microphone are not named.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring};
use chips::audio::es8311::Es8311;
use chips::camera::ov2640::{self, Ov2640};
use chips::display::st7789::ST7789_240X240;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_I2C_SDA: u8 = 4;
pub const PIN_I2C_SCL: u8 = 5;
pub const PIN_LCD_SCLK: u8 = 21;
pub const PIN_PA: u8 = 40;
pub const PIN_I2S_IN: u8 = 41;
pub const PIN_LCD_DC: u8 = 43;
pub const PIN_LCD_CS: u8 = 44;
pub const PIN_I2S_OUT: u8 = 46;
pub const PIN_LCD_MOSI: u8 = 47;
pub const PIN_BACKLIGHT: u8 = 48;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct EyeWiring;
impl Wiring for EyeWiring {
    /// GPIO 48 lights the panel, GPIO 40 enables the amplifier.
    fn rails(&self, lines: &Lines) -> Rails {
        Rails { backlight: lines.average(PIN_BACKLIGHT, 0.0), audio_out_power: lines.driven(PIN_PA) == Some(true), ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_BACKLIGHT | 1 << PIN_PA }
    fn load_ma(&self, r: &Rails) -> f64 { 140.0 + 60.0 * r.backlight }
}

pub fn board() -> Board {
    let (codec, camera) = (shared(Es8311::new()), shared(Ov2640::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x18, &codec).chip(ov2640::ADDRESS, &camera);
    let spi = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(ST7789_240X240, PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device("chd-esp32s3-eye"), EyeWiring)
        .with_key("boot", PIN_BOOT).with_camera(&camera, None, None)
        .with_audio_chip_out(PIN_I2S_OUT, &codec).with_audio_chip_in(PIN_I2S_IN, &codec)
        .with_i2c(i2c).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("chd-esp32s3-eye"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }

    #[test]
    fn gpio_40_switches_the_amplifier() {
        let mut lines = Lines::default();
        assert!(!EyeWiring.rails(&lines).audio_out_power);
        lines.out_enable = 1 << PIN_PA;
        lines.out_level = 1 << PIN_PA;
        assert!(EyeWiring.rails(&lines).audio_out_power);
    }
}
