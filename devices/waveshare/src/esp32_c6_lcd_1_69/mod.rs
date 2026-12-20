//! Waveshare ESP32-C6-LCD-1.69: an ESP32-C6 with 16 MB of flash, a 240 × 280 ST7789V2 IPS panel on
//! SPI2, an ES8311 codec with an NS4150B amplifier, a PCF85063A and a QMI8658 on one I2C bus, a
//! BOOT and a PWR key, and a battery switch the firmware holds on.
//!
//! | GPIO | wired to                     | GPIO | wired to                           |
//! | ---- | ---------------------------- | ---- | ---------------------------------- |
//! | 0    | battery / 3 (ADC)            | 9    | BOOT key (low = pressed)           |
//! | 1, 2 | LCD SCK, MOSI                | 15   | battery power hold (high = on)     |
//! | 3, 4, 5 | LCD D/C, reset, CS        | 18   | PWR key (low = pressed)            |
//! | 6    | backlight (high = lit)       | 19, 20, 22 | I2S MCLK, BCLK, WS (ES8311)  |
//! | 7, 8 | I2C SCL, SDA                 | 21, 23 | I2S data from and to the ES8311  |
//!
//! Pins from xiaozhi-esp32 `main/boards/waveshare/esp32-c6-lcd-1.69/config.h` (the panel at
//! `DISPLAY_OFFSET_Y` 20, inverted, RGB order; the battery divider from its `power_manager.h`,
//! which multiplies the pad voltage by 3). Parts from Waveshare's schematic (ES8311 0x18,
//! PCF85063A 0x51, QMI8658).
//!
//! Guesses (README): the QMI8658 at 0x6B (SA0 high, as on Waveshare's other boards); the
//! amplifier always on (no enable pin in the configuration); the board runs as on USB, whatever
//! GPIO15 says; the cell reads 3.9 V.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring};
use chips::audio::es8311::{self, Es8311};
use chips::display::PanelSpec;
use chips::motion::qmi8658::Qmi8658;
use chips::rtc::pcf85063a::Pcf85063a;
use std::sync::OnceLock;

pub const PIN_BATTERY: u8 = 0;
pub const PIN_SCLK: u8 = 1;
pub const PIN_MOSI: u8 = 2;
pub const PIN_LCD_DC: u8 = 3;
pub const PIN_LCD_RESET: u8 = 4;
pub const PIN_LCD_CS: u8 = 5;
pub const PIN_BACKLIGHT: u8 = 6;
pub const PIN_I2C_SCL: u8 = 7;
pub const PIN_I2C_SDA: u8 = 8;
pub const PIN_BOOT: u8 = 9;
pub const PIN_PWR: u8 = 18;
pub const PIN_I2S_DIN: u8 = 21;
pub const PIN_I2S_DOUT: u8 = 23;
const BATTERY_PAD_VOLTS: f32 = 3.9 / 3.0;

/// The ST7789V2 behind a 240 × 280 glass: rows 20..300 of its 240 × 320 RAM. IPS, driven with
/// inversion on and RGB order.
pub const ST7789V2_240X280: PanelSpec = PanelSpec { bgr_glass: false, ips: true, ..chips::display::st7789::ST7789.glass("ST7789V2", 240, 280, 0, 20) };

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct Lcd169Wiring;
impl Wiring for Lcd169Wiring {
    fn rails(&self, lines: &Lines) -> Rails {
        Rails { panel_reset: lines.driven(PIN_LCD_RESET) == Some(false), backlight: lines.average(PIN_BACKLIGHT, 0.0), ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_LCD_RESET | 1 << PIN_BACKLIGHT }
    fn load_ma(&self, r: &Rails) -> f64 { 80.0 + 40.0 * r.backlight }
}

pub fn board() -> Board {
    let (rtc, imu, codec) = (shared(Pcf85063a::new()), shared(Qmi8658::new()), shared(Es8311::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(es8311::address(false), &codec).chip(0x51, &rtc).chip(0x6b, &imu);
    let spi = SpiBus::new(PIN_SCLK, PIN_MOSI, None).panel(ST7789V2_240X280, PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device("esp32-c6-lcd-1.69"), Lcd169Wiring)
        .with_rtc(&rtc).with_imu(&imu)
        .with_audio_chip_out(PIN_I2S_DOUT, &codec).with_audio_chip_in(PIN_I2S_DIN, &codec)
        .with_key("boot", PIN_BOOT).with_key("pwr", PIN_PWR)
        .with_ladder(PIN_BATTERY, BATTERY_PAD_VOLTS)
        .with_i2c(i2c).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("esp32-c6-lcd-1.69"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }

    #[test]
    fn every_chip_answers_on_the_bus() {
        let mut b = board();
        let addrs: Vec<u8> = esp_soc::board::BoardModel::i2c_devices(&mut b).into_iter().map(|(_, a, _)| a).collect();
        for a in [0x18, 0x51, 0x6b] { assert!(addrs.contains(&a), "{a:#x}"); }
    }
}
