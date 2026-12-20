//! Kevin SP V4 dev board: an ESP32-S3-WROOM-1-N16R8 with a 1.69" 240 × 280 IPS ST7789 on SPI, an
//! ES8311 codec with an NS4150B amplifier (enabled by GPIO 41) and an analog microphone, an OV2640
//! camera on the DVP port sharing the codec's I2C bus, a WS2812 and the BOOT key (held to talk).
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 21, 47 | LCD SCLK, MOSI              | 4, 5 | I2C SDA, SCL (ES8311 0x18, OV2640 0x30) |
//! | 14, 45 | LCD CS, D/C (no reset)      | 42, 46, 1 | I2S MCLK, BCLK, LRCK           |
//! | 48   | backlight (PWM, high = lit)   | 3, 2 | I2S data to and from the ES8311     |
//! | 15, 13 | camera XCLK, PCLK           | 6, 7 | camera VSYNC, HREF                  |
//! | 11, 9, 8, 10, 12, 18, 17, 16 | camera D0..D7 | 41 | NS4150B CTRL (high = on)       |
//! | 0    | BOOT key                      | 38   | WS2812                              |
//!
//! Pins and parts from xiaozhi-esp32 `main/boards/kevin/sp-v4-dev/config.h` and
//! `kevin-sp-v4_board.cc` (the ST7789 in SPI mode 3, RGB order, inverted, the 240 × 280 glass at
//! row 20; the camera on the codec's I2C bus; BOOT held to talk), the research README (the module,
//! the NS4150B, the OV2640; a CST816S on V4 that xiaozhi does not use).
//!
//! Not modelled: the CST816S touch panel (its pins are not in the board code).
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring};
use chips::audio::es8311::Es8311;
use chips::audio::ns4150b::Ns4150b;
use chips::camera::ov2640::Ov2640;
use chips::display::st7789::ST7789_240X280;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_I2S_IN: u8 = 2;
pub const PIN_I2S_OUT: u8 = 3;
pub const PIN_I2C_SDA: u8 = 4;
pub const PIN_I2C_SCL: u8 = 5;
pub const PIN_LCD_CS: u8 = 14;
pub const PIN_LCD_SCLK: u8 = 21;
pub const PIN_LED: u8 = 38;
pub const PIN_PA: u8 = 41;
pub const PIN_LCD_DC: u8 = 45;
pub const PIN_LCD_MOSI: u8 = 47;
pub const PIN_BACKLIGHT: u8 = 48;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct SpWiring { amp: Shared<Ns4150b> }
impl Wiring for SpWiring {
    /// GPIO 48 lights the panel; GPIO 41 is the amplifier's CTRL.
    fn rails(&self, lines: &Lines) -> Rails {
        self.amp.lock().unwrap().set_ctrl(lines.driven(PIN_PA) == Some(true));
        Rails { backlight: lines.average(PIN_BACKLIGHT, 0.0), ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_BACKLIGHT | 1 << PIN_PA }
    fn load_ma(&self, r: &Rails) -> f64 { 130.0 + 60.0 * r.backlight }
}

pub fn board() -> Board {
    let (codec, amp, camera) = (shared(Es8311::new()), shared(Ns4150b::new()), shared(Ov2640::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x18, &codec).chip(0x30, &camera);
    let spi = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(ST7789_240X280, PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device("kevin-sp-v4-dev"), SpWiring { amp: amp.clone() })
        .with_key("boot", PIN_BOOT).with_strip("led", PIN_LED, 1).with_camera(&camera, None, None)
        .with_audio_chip_in(PIN_I2S_IN, &codec).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &amp)
        .with_i2c(i2c).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("kevin-sp-v4-dev"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
