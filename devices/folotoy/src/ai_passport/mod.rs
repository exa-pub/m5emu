//! FoloToy AI Passport: a card-shaped AI companion on an ESP32-C3 (8 MB flash, no PSRAM) with a
//! 240 × 320 ST7789P3 on SPI, an ES8311 codec driving the speaker, a microphone, a CW2017 fuel
//! gauge on a 500 mAh cell, and three keys (UP, DOWN, OK) on one ADC ladder.
//!
//! | GPIO | wired to                          | GPIO | wired to                          |
//! | ---- | --------------------------------- | ---- | --------------------------------- |
//! | 10, 7 | I2C SDA, SCL (ES8311 0x18, CW2017 0x63) | 6 | I2S MCLK                   |
//! | 3, 5 | I2S LRCK, BCLK                    | 2, 4 | I2S data to and from the ES8311   |
//! | 8, 9 | LCD SCLK, MOSI                    | 1, 20 | LCD CS, D/C (no reset line)      |
//! | 21   | backlight (PWM, high = lit)       | 0    | key ladder (ADC1 channel 0)       |
//!
//! Pins from xiaozhi-esp32 v2.6.0 `main/boards/folotoy/ai-passport` (config.h: the ladder with an
//! external 10 kΩ pull-up — UP about 0 mV, DOWN about 300 mV, OK about 595 mV, released 3.3 V —
//! the panel inverted (`DISPLAY_INVERT_COLOR`), no PA pin; `ai_passport_board.cc`;
//! `cw2017_battery_monitor.cc`, for the gauge: see `chips::power::cw2017`).
//!
//! Not modelled (README, known discrepancies): the NFC part, the hardware power key; the codec is
//! taken to drive the speaker directly (no amplifier is named).
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring};
use chips::audio::es8311::{self, Es8311};
use chips::display::st7789::ST7789;
use chips::power::cw2017::{self, Cw2017};
use chips::power::Cell;
use std::sync::OnceLock;

pub const PIN_LADDER: u8 = 0;
pub const PIN_LCD_CS: u8 = 1;
pub const PIN_I2S_OUT: u8 = 2;
pub const PIN_I2S_IN: u8 = 4;
pub const PIN_I2C_SCL: u8 = 7;
pub const PIN_LCD_SCLK: u8 = 8;
pub const PIN_LCD_MOSI: u8 = 9;
pub const PIN_I2C_SDA: u8 = 10;
pub const PIN_LCD_DC: u8 = 20;
pub const PIN_BACKLIGHT: u8 = 21;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct PassportWiring;
impl Wiring for PassportWiring {
    fn rails(&self, lines: &Lines) -> Rails { Rails { backlight: lines.average(PIN_BACKLIGHT, 0.0), ..Rails::default() } }
    fn watched_pins(&self) -> u64 { 1 << PIN_BACKLIGHT }
    fn load_ma(&self, r: &Rails) -> f64 { 70.0 + 60.0 * r.backlight }
}

pub fn board() -> Board {
    let (codec, gauge) = (shared(Es8311::new()), shared(Cw2017::new(Cell::new(500.0, 0.8))));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(es8311::address(false), &codec).chip(cw2017::ADDRESS, &gauge);
    let spi = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(ST7789, PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device("ai-passport"), PassportWiring)
        .with_pmic(&gauge)
        .with_ladder(PIN_LADDER, 3.3).with_ladder_key("up", PIN_LADDER, 0.0).with_ladder_key("down", PIN_LADDER, 0.3).with_ladder_key("ok", PIN_LADDER, 0.595)
        .with_audio_chip_out(PIN_I2S_OUT, &codec).with_audio_chip_in(PIN_I2S_IN, &codec)
        .with_i2c(i2c).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("ai-passport"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
