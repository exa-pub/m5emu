//! Movecall Moji 2.0: a desktop robot on an ESP32-C5 with quad PSRAM, a round 1.5" 360 × 360
//! ST77916 on quad SPI, an ES8311 codec with a speaker amplifier on its PA line, a microphone, a
//! WS2812 status LED behind a light guide, the BOOT key and a battery behind a slide switch.
//!
//! | GPIO | wired to                         | GPIO | wired to                           |
//! | ---- | -------------------------------- | ---- | ---------------------------------- |
//! | 26, 27 | I2C SDA, SCL (ES8311 0x18)     | 25   | I2S MCLK                           |
//! | 24, 11 | I2S LRCK, BCLK                 | 23, 12 | I2S data to and from the ES8311  |
//! | 5    | amplifier enable (PA, high = on) | 10   | WS2812 status LED                  |
//! | 0, 3 | LCD SCLK, CS                     | 9, 8, 7, 6 | LCD QSPI data 0..3           |
//! | 1    | LCD reset (low)                  | 2    | backlight (PWM, high = lit)        |
//! | 28   | BOOT key (low = pressed)         | 4    | battery through a 5.1 MΩ / 5.1 MΩ divider (ADC1 channel 3) |
//!
//! Pins from xiaozhi-esp32 v2.6.0 `main/boards/movecall/moji2-esp32c5` (config.h;
//! `movecall_moji2_esp32s3.cc`: the ST77916 neither mirrored nor swapped, the LED a `SingleLed`
//! strip, the battery's `AdcBatteryMonitor` on ADC1 channel 3 with 5.1 MΩ over 5.1 MΩ; config.json: quad PSRAM at 80 MHz).
//!
//! Guesses (README, known discrepancies): the flash (16 MB) and PSRAM (8 MB) sizes are not
//! published; the amplifier is unnamed (2828 4 Ω speaker) and taken as switched by the PA line; the
//! slide switch and the charger are not modelled.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring, NO_PIN};
use chips::audio::es8311::{self, Es8311};
use chips::display::st77916::ST77916;
use std::sync::OnceLock;

pub const PIN_LCD_SCLK: u8 = 0;
pub const PIN_LCD_RESET: u8 = 1;
pub const PIN_BACKLIGHT: u8 = 2;
pub const PIN_LCD_CS: u8 = 3;
pub const PIN_BATTERY: u8 = 4;
pub const PIN_PA: u8 = 5;
pub const PIN_LCD_D0: u8 = 9;
pub const PIN_LED: u8 = 10;
pub const PIN_I2S_IN: u8 = 12;
pub const PIN_I2S_OUT: u8 = 23;
pub const PIN_I2C_SDA: u8 = 26;
pub const PIN_I2C_SCL: u8 = 27;
pub const PIN_BOOT: u8 = 28;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct Moji2Wiring;
impl Wiring for Moji2Wiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let pa = lines.driven(PIN_PA) == Some(true);
        Rails { panel_reset: lines.driven(PIN_LCD_RESET) == Some(false), backlight: lines.average(PIN_BACKLIGHT, 0.0), audio_out_power: pa,
                outputs: vec![("speaker", pa as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_PA | 1 << PIN_LCD_RESET | 1 << PIN_BACKLIGHT }
    fn load_ma(&self, r: &Rails) -> f64 { 90.0 + 100.0 * r.backlight }
}

pub fn board() -> Board {
    let codec = shared(Es8311::new());
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(es8311::address(false), &codec);
    let lcd = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_D0, None).panel(ST77916, PIN_LCD_CS, NO_PIN);
    Board::new(family().device("movecall-moji2"), Moji2Wiring)
        .with_key("boot", PIN_BOOT).with_strip("led", PIN_LED, 1).with_battery_divider(PIN_BATTERY, 0.5)
        .with_audio_chip_out(PIN_I2S_OUT, &codec).with_audio_chip_in(PIN_I2S_IN, &codec)
        .with_i2c(i2c).with_spi(lcd).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("movecall-moji2"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
