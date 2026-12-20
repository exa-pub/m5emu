//! Waveshare ESP32-C6-ePaper-1.54: an ESP32-C6 with 16 MB of flash in a white case, a 1.54" 200 ×
//! 200 e-paper with an SSD1681 and a microSD slot on one SPI bus, and on one I2C bus a TCA9554
//! expander (the e-paper's and the audio's supplies, the amplifier, an LED, the battery latch), an
//! ES8311 codec with an NS4150B amplifier, a PCF85063A clock and an SHTC3; BOOT and PWR keys.
//!
//! | GPIO | wired to                         | GPIO | wired to                           |
//! | ---- | -------------------------------- | ---- | ---------------------------------- |
//! | 18, 8 | I2C SDA, SCL (TCA9554 0x20, ES8311 0x18, PCF85063A 0x51, SHTC3 0x70) | 1 | TCA9554 INT |
//! | 6, 5, 4 | SPI SCK, MOSI, MISO       | 7, 3 | e-paper CS, microSD CS             |
//! | 15, 11, 10 | e-paper D/C, RST, BUSY (high = busy) | 0 | battery voltage (ADC, × 2) |
//! | 19, 21, 22 | I2S MCLK, BCLK, LRCK       | 23, 20 | I2S data to and from the ES8311  |
//! | 9    | BOOT key (low = pressed)         | 2    | PWR key (low = pressed)            |
//!
//! TCA9554 (0x20): EXIO0 the e-paper's supply and EXIO1 the audio's (an EA3036's enables, high =
//! on), EXIO2 the clock's INT, EXIO3 the NS4150B's CTRL, EXIO4 the green LED, EXIO5 the battery
//! latch (high = keep running).
//!
//! Pins from Waveshare's wiki (docs.waveshare.com/ESP32-C6-ePaper-1.54, the pin table) and
//! schematic (the EA3036's EN pins on EXIO0 and EXIO1) and xiaozhi-esp32 v2.6.0
//! `main/boards/waveshare/esp32-c6-epaper-1.54` (config.h; `board_power_bsp.cc` L25-42: EXIO0, 1
//! and 5 high, EXIO3 with the audio's supply, the LED blinked on EXIO4; `custom_lcd_display.cc`:
//! the SSD1681's set-up, BUSY high while busy; the start waiting while GPIO2 reads low).
//!
//! Guesses (README, known discrepancies): the LED lights while EXIO4 is high; the latch is shown but
//! does not cut the supply.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring};
use chips::audio::es8311::Es8311;
use chips::audio::ns4150b::Ns4150b;
use chips::display::ssd1681::SSD1681;
use chips::io_expander::tca9554::{Pca953x, Variant as ExpanderVariant};
use chips::io_expander::IoExpander;
use chips::power::eta6098::Eta6098;
use chips::rtc::pcf85063a::Pcf85063a;
use chips::sensor::shtc3::{Shtc3, Variant as Shtc3Variant};
use chips::storage::sdcard::SdCard;
use std::sync::OnceLock;

pub const PIN_BATTERY: u8 = 0;
pub const PIN_PWR_KEY: u8 = 2;
pub const PIN_SD_CS: u8 = 3;
pub const PIN_MISO: u8 = 4;
pub const PIN_MOSI: u8 = 5;
pub const PIN_SCLK: u8 = 6;
pub const PIN_EPD_CS: u8 = 7;
pub const PIN_I2C_SCL: u8 = 8;
pub const PIN_BOOT: u8 = 9;
pub const PIN_EPD_BUSY: u8 = 10;
pub const PIN_EPD_RESET: u8 = 11;
pub const PIN_EPD_DC: u8 = 15;
pub const PIN_I2C_SDA: u8 = 18;
pub const PIN_I2S_IN: u8 = 20;
pub const PIN_I2S_OUT: u8 = 23;
/// TCA9554 pins
const EXIO_EPD_POWER: u8 = 0;
const EXIO_AUDIO_POWER: u8 = 1;
const EXIO_PA: u8 = 3;
const EXIO_LED: u8 = 4;
const EXIO_LATCH: u8 = 5;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct C6EpaperWiring { io: Shared<Pca953x>, pa: Shared<Ns4150b> }
impl Wiring for C6EpaperWiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let io = self.io.lock().unwrap();
        let on = |n| io.output(n) == Some(true);
        let audio = on(EXIO_AUDIO_POWER);
        let pa = audio && on(EXIO_PA);
        self.pa.lock().unwrap().set_ctrl(pa);
        Rails { powered: true, panel_power: on(EXIO_EPD_POWER), card_power: true,
                panel_reset: lines.driven(PIN_EPD_RESET) == Some(false), backlight: 0.0,
                audio_in_power: audio, audio_out_power: audio,
                outputs: vec![("led", on(EXIO_LED) as u8 as f64), ("speaker", pa as u8 as f64), ("power latch", on(EXIO_LATCH) as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_EPD_RESET }
    fn load_ma(&self, _: &Rails) -> f64 { 50.0 }
}

pub fn board() -> Board {
    let io = shared(Pca953x::new(ExpanderVariant::Tca9554));
    let (codec, pa) = (shared(Es8311::new()), shared(Ns4150b::new()));
    let (rtc, env) = (shared(Pcf85063a::new()), shared(Shtc3::new(Shtc3Variant::Shtc3)));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x20, &io).chip(chips::audio::es8311::address(false), &codec).chip(0x51, &rtc).chip(0x70, &env);
    let spi = SpiBus::new(PIN_SCLK, PIN_MOSI, Some(PIN_MISO)).panel_with_busy(SSD1681, PIN_EPD_CS, PIN_EPD_DC, PIN_EPD_BUSY)
        .card(PIN_SD_CS, Some(SdCard::formatted(64)));
    Board::new(family().device("esp32-c6-epaper-1.54"), C6EpaperWiring { io: io.clone(), pa: pa.clone() })
        .with_pmic(&shared(Eta6098::new())).with_battery_divider(PIN_BATTERY, 0.5)
        .with_rtc(&rtc).with_env(&env).with_key("boot", PIN_BOOT).with_key("pwr", PIN_PWR_KEY)
        .with_audio_chip_in(PIN_I2S_IN, &codec).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &pa)
        .with_i2c(i2c).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("esp32-c6-epaper-1.54"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
