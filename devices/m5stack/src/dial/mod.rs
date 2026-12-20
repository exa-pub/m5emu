//! M5Stack Dial: an M5StampS3 (ESP32-S3FN8, 8 MB flash, no PSRAM) in a round case with a 1.28"
//! 240 × 240 GC9A01 on SPI under an FT3267 touch panel, a rotary encoder in the ring round it,
//! a BM8563, a WS1850S RFID reader and a buzzer.
//!
//! Pins from the docs' pin map, the schematic (`Sch_M5Dial`) and M5GFX's Dial data
//! (`generated/esp32s3_board_data.hpp`, `esp32s3_construct.inl`): LCD MOSI 5, SCLK 6, D/C 4,
//! CS 7, reset 8 (shared with the WS1850S's reset), backlight 9 (PWM, high = on); I2C SDA 11,
//! SCL 12 with the FT3267 (0x38, interrupt 14), the BM8563 (0x51) and the WS1850S (0x28,
//! interrupt 10); the encoder's A on G41 and B on G40; the key under the glass on G42 (M5Unified
//! reads it with the StampS3's G0); the buzzer on G3; HOLD on G46.
//!
//! The FT3267 answers as the FocalTech model's FT5x06 variant, which M5GFX drives it as
//! (`Touch_FT5x06`); the chip ID it reports is the FT5336's, a guess for the FT3267. The WS1850S
//! has no model: nothing answers at 0x28. The encoder makes 64 pulses in 16 detents, a full
//! quadrature cycle a detent; which way A leads when turned clockwise is a guess. The board runs
//! as with USB connected: HOLD does not switch it off.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring};
use chips::display::gc9a01::GC9A01;
use chips::rtc::bm8563::Bm8563;
use chips::touch::ft5x06;
use std::sync::OnceLock;

pub const PIN_BUZZER: u8 = 3;
pub const PIN_LCD_DC: u8 = 4;
pub const PIN_MOSI: u8 = 5;
pub const PIN_SCLK: u8 = 6;
pub const PIN_LCD_CS: u8 = 7;
pub const PIN_LCD_RESET: u8 = 8;
pub const PIN_BACKLIGHT: u8 = 9;
pub const PIN_I2C_SDA: u8 = 11;
pub const PIN_I2C_SCL: u8 = 12;
pub const PIN_TOUCH_INT: u8 = 14;
pub const PIN_ENC_B: u8 = 40;
pub const PIN_ENC_A: u8 = 41;
pub const PIN_KEY: u8 = 42;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct DialWiring;
impl Wiring for DialWiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let reset = lines.driven(PIN_LCD_RESET) == Some(false);
        Rails { panel_reset: reset, backlight: lines.average(PIN_BACKLIGHT, 0.0), ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_LCD_RESET | 1 << PIN_BACKLIGHT }
}

pub fn board() -> Board {
    let (touch, rtc) = (shared(ft5x06::new()), shared(Bm8563::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(ft5x06::ADDRESS, &touch).chip(0x51, &rtc);
    let spi = SpiBus::new(PIN_SCLK, PIN_MOSI, None).panel(GC9A01, PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device("dial"), DialWiring)
        .with_touch(&touch, Some(PIN_TOUCH_INT), 240, 240).with_rtc(&rtc)
        .with_key("press", PIN_KEY).with_encoder("dial", PIN_ENC_A, PIN_ENC_B)
        .with_speaker(PIN_BUZZER).with_i2c(i2c).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("dial"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;
    use esp_soc::board::BoardModel;

    #[test]
    fn the_ring_is_the_encoder_on_g41_and_g40() {
        let b = board();
        assert_eq!(b.encoder(), Some((PIN_ENC_A, PIN_ENC_B)));
        assert_eq!(ft5x06::ADDRESS, 0x38);
    }

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
