//! Espressif ESP-SparkBot: a small robot head on an ESP32-S3-WROOM-1-N16R8 (16 MB flash, 8 MB
//! octal PSRAM) with a 1.54" 240 × 240 ST7789 on SPI, an ES8311 codec, an OV2640 camera on a
//! fold-out arm, a BMI270 and the BOOT key; its tracked chassis (an ESP32-C2) listens on a UART.
//!
//! | GPIO | wired to                          | GPIO | wired to                          |
//! | ---- | --------------------------------- | ---- | --------------------------------- |
//! | 4, 5 | I2C SDA, SCL (ES8311 0x18, OV2640 0x30, BMI270 0x68) | 0 | BOOT key       |
//! | 21, 47 | LCD SCLK, MOSI                  | 44, 43 | LCD CS, D/C (no reset line)     |
//! | 46   | backlight (PWM, high = lit) and the codec's PA line | 45 | I2S MCLK      |
//! | 41, 39 | I2S LRCK, BCLK                  | 42, 40 | I2S data to and from the ES8311 |
//! | 15, 13 | camera XCLK (16 MHz), PCLK      | 6, 7 | camera VSYNC, HREF                |
//! | 11, 9, 8, 10, 12, 18, 17, 16 | camera D0..D7 | 38, 48 | chassis UART TX, RX     |
//!
//! Pins from xiaozhi-esp32 `main/boards/espressif/esp-sparkbot` (config.h and
//! `esp_sparkbot_board.cc`: the camera's SCCB on the codec's I2C bus, the ST7789 inverted with no
//! offset, the chassis commands on UART1 at 115200 baud). The BMI270's address is the README's.
//!
//! Guesses (README, known discrepancies): xiaozhi names GPIO 46 both the backlight's PWM and the
//! codec's PA line; the board's speaker stage is not documented, so the ES8311's output is taken
//! to reach the speaker directly. Not modelled: the chassis, the touch pads on the head (no
//! driver in xiaozhi), the battery.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring};
use chips::audio::es8311::{self, Es8311};
use chips::camera::ov2640::{self, Ov2640};
use chips::display::st7789::ST7789_240X240;
use chips::motion::bmi270::Bmi270;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_I2C_SDA: u8 = 4;
pub const PIN_I2C_SCL: u8 = 5;
pub const PIN_LCD_SCLK: u8 = 21;
pub const PIN_I2S_IN: u8 = 40;
pub const PIN_I2S_OUT: u8 = 42;
pub const PIN_LCD_DC: u8 = 43;
pub const PIN_LCD_CS: u8 = 44;
pub const PIN_BACKLIGHT: u8 = 46;
pub const PIN_LCD_MOSI: u8 = 47;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct SparkBotWiring;
impl Wiring for SparkBotWiring {
    fn rails(&self, lines: &Lines) -> Rails { Rails { backlight: lines.average(PIN_BACKLIGHT, 0.0), ..Rails::default() } }
    fn watched_pins(&self) -> u64 { 1 << PIN_BACKLIGHT }
    fn load_ma(&self, r: &Rails) -> f64 { 140.0 + 80.0 * r.backlight }
}

pub fn board() -> Board {
    let (codec, camera, imu) = (shared(Es8311::new()), shared(Ov2640::new()), shared(Bmi270::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(es8311::address(false), &codec).chip(ov2640::ADDRESS, &camera).chip(0x68, &imu);
    let spi = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(ST7789_240X240, PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device("esp-sparkbot"), SparkBotWiring)
        .with_imu(&imu).with_camera(&camera, None, None).with_key("boot", PIN_BOOT)
        .with_audio_chip_in(PIN_I2S_IN, &codec).with_audio_chip_out(PIN_I2S_OUT, &codec)
        .with_i2c(i2c).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("esp-sparkbot"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
