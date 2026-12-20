//! Seeed Studio reTerminal Sticky: an ESP32-S3R8 (8 MB octal PSRAM) with 32 MB of flash, a 3.97"
//! 800 × 480 e-paper under a GT911, an LSM6DS3TR-C, an SHT40, a BQ27220 gauge, a PCF8563, a PDM
//! microphone, a buzzer, three keys and a microSD slot on the e-paper's SPI bus; a CH343P bridge
//! carries UART0 to the USB-C.
//!
//! Pins from Seeed's `examples/esp-idf/dashboard/main/pin_config.h`: OK (the power key) on 4, UP
//! on 5, DOWN on 6 (low = pressed); HOLD 45, LOCK 46, the charger's enable on 39 (active low),
//! external power on 9 (high while USB is in); the sensor I2C on SDA 1, SCL 0 with the BQ27220
//! (0x55), the PCF8563 (0x51), the SHT40 (0x44) and the LSM6DS3TR-C (0x6A); the touch I2C on SDA
//! 3, SCL 2 with the GT911 (interrupt 21, reset 41, supply enable 42); the e-paper's SPI on CLK 13,
//! MOSI 14, MISO 12 with CS 15, D/C 16, reset 17, BUSY 18, supply enable 47; the microSD on the
//! same bus with CS 8, detect 11, supply enable 10; the microphone's clock on 19 and data on 20,
//! its enable 38; the buzzer on 48.
//!
//! Seeed's driver tells the panels apart by command 70h: an SSD2677 answers 07h
//! (`epaper_panel.c` resolve_panel_model), anything else is taken for an SSD1677. This device is
//! a unit with the SSD1677 (v1); the SSD2677 has no model. Guesses: the supply enables are high
//! to switch on; the card detect reads low with a card in; USB is in (GPIO9 high).
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring};
use chips::audio::pdm_mic;
use chips::display::ssd1677::SSD1677;
use chips::motion::lsm6ds3tr_c::{self, Lsm6ds3trC};
use chips::power::bq27220::Bq27220;
use chips::power::Cell;
use chips::rtc::pcf8563::Pcf8563;
use chips::sensor::sht40::Sht4x;
use chips::storage::sdcard::SdCard;
use chips::touch::gt911::{self, Gt911, Variant as TouchVariant};
use std::sync::OnceLock;

pub const PIN_SENSOR_SCL: u8 = 0;
pub const PIN_SENSOR_SDA: u8 = 1;
pub const PIN_TOUCH_SCL: u8 = 2;
pub const PIN_TOUCH_SDA: u8 = 3;
pub const PIN_KEY_OK: u8 = 4;
pub const PIN_KEY_UP: u8 = 5;
pub const PIN_KEY_DOWN: u8 = 6;
pub const PIN_SD_CS: u8 = 8;
pub const PIN_EXT_POWER: u8 = 9;
pub const PIN_SD_EN: u8 = 10;
pub const PIN_SD_DETECT: u8 = 11;
pub const PIN_SPI_MISO: u8 = 12;
pub const PIN_SPI_CLK: u8 = 13;
pub const PIN_SPI_MOSI: u8 = 14;
pub const PIN_EPD_CS: u8 = 15;
pub const PIN_EPD_DC: u8 = 16;
pub const PIN_EPD_RST: u8 = 17;
pub const PIN_EPD_BUSY: u8 = 18;
pub const PIN_MIC_DATA: u8 = 20;
pub const PIN_TOUCH_INT: u8 = 21;
pub const PIN_MIC_EN: u8 = 38;
pub const PIN_TOUCH_RST: u8 = 41;
pub const PIN_TOUCH_EN: u8 = 42;
pub const PIN_EPD_EN: u8 = 47;
pub const PIN_BUZZER: u8 = 48;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct StickyWiring;
impl Wiring for StickyWiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let on = |p: u8| lines.driven(p) == Some(true);
        Rails { panel_power: on(PIN_EPD_EN), panel_reset: lines.driven(PIN_EPD_RST) == Some(false), card_power: on(PIN_SD_EN),
                touch_reset: lines.driven(PIN_TOUCH_RST) == Some(false) || !on(PIN_TOUCH_EN), audio_in_power: on(PIN_MIC_EN),
                backlight: 1.0, ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { [PIN_EPD_EN, PIN_EPD_RST, PIN_SD_EN, PIN_TOUCH_RST, PIN_TOUCH_EN, PIN_MIC_EN].iter().fold(0, |m, &p| m | 1 << p) }
    fn inputs(&self, _: &Rails, _: Option<&chips::display::PanelSpec>) -> Vec<(u8, bool)> { vec![(PIN_EXT_POWER, true), (PIN_SD_DETECT, false)] }
}

pub fn board() -> Board {
    let (imu, env, gauge, rtc) = (shared(Lsm6ds3trC::new()), shared(Sht4x::new()), shared(Bq27220::new(Cell::new(750.0, 0.8))), shared(Pcf8563::new()));
    let touch = shared(Gt911::new(TouchVariant::Gt911, 800, 480));
    let sensors = I2cBus::new(PIN_SENSOR_SDA, PIN_SENSOR_SCL).chip(0x55, &gauge).chip(0x51, &rtc).chip(0x44, &env).chip(lsm6ds3tr_c::ADDRESS, &imu);
    let touch_bus = I2cBus::new(PIN_TOUCH_SDA, PIN_TOUCH_SCL).chip(gt911::ADDRESS, &touch);
    let spi = SpiBus::new(PIN_SPI_CLK, PIN_SPI_MOSI, Some(PIN_SPI_MISO)).panel_with_busy(SSD1677, PIN_EPD_CS, PIN_EPD_DC, PIN_EPD_BUSY)
        .card(PIN_SD_CS, Some(SdCard::formatted(64)));
    Board::new(family().device("reterminal-sticky"), StickyWiring)
        .with_pmic(&gauge).with_imu(&imu).with_env(&env).with_rtc(&rtc).with_touch(&touch, Some(PIN_TOUCH_INT), 800, 480)
        .with_key("ok", PIN_KEY_OK).with_key("up", PIN_KEY_UP).with_key("down", PIN_KEY_DOWN)
        .with_speaker(PIN_BUZZER).with_audio_chip_in(PIN_MIC_DATA, &shared(pdm_mic::PdmMic::new(pdm_mic::Variant::Generic, false)))
        .with_i2c(sensors).with_i2c(touch_bus).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("reterminal-sticky"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;
    use esp_soc::board::BoardModel;

    #[test]
    fn the_epaper_is_powered_by_gpio47() {
        let mut b = board();
        assert!(!b.rails.panel_power);
        b.gpio_output_at(0, &[], 1 << PIN_EPD_EN, 1 << PIN_EPD_EN);
        assert!(b.rails.panel_power);
    }

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
