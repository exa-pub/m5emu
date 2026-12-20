//! Waveshare ESP32-S3-ePaper-3.97: an ESP32-S3-WROOM-1-N16R8 (16 MB flash, 8 MB octal PSRAM) behind
//! a 3.97" 800 × 480 e-paper with an SSD1677 on SPI, and on one I2C bus a TG28 power chip (driven
//! as an AXP2101), an ES8311 codec with an amplifier, a PCF85063A clock, an SHTC3 and a QMI8658;
//! BOOT, PWR and a three-way dial; two LEDs; a microSD slot (SDMMC).
//!
//! | GPIO | wired to                         | GPIO | wired to                           |
//! | ---- | -------------------------------- | ---- | ---------------------------------- |
//! | 41, 42 | I2C SDA, SCL (TG28 0x34, ES8311 0x18, PCF85063A 0x51, SHTC3 0x70, QMI8658 0x6B) | 38 | TG28 IRQ |
//! | 11, 12 | e-paper SCK, MOSI              | 10, 9 | e-paper CS, D/C                   |
//! | 46, 3 | e-paper reset (low), BUSY (high = busy) | 39 | amplifier enable (high = on)    |
//! | 13, 14, 47 | I2S MCLK, BCLK, LRCK       | 48, 21 | I2S data to and from the ES8311  |
//! | 0    | BOOT key (low = pressed)         | 1    | PWR key (high = pressed)           |
//! | 4, 5, 6 | dial up, press, down (low = pressed) | 45 | RTC INT                        |
//! | 2    | charge status                    | 43, 44 | LEDs                             |
//!
//! Pins from xiaozhi-esp32 v2.6.0 `main/boards/waveshare/esp32-s3-epaper-3.97` (config.h L9-40; the
//! `.cc` L22-53: the power chip at 0x34 programmed through the AXP2101 class, DC1 and ALDO1..3 at
//! 3.3 V; L138 the PWR key read active high; `custom_lcd_display.cc` L117-313: the SSD1677's
//! set-up, BUSY high while busy) and Waveshare's wiki (the dial, the LEDs, the sensors).
//!
//! The glass's first gate line is at the bottom (`rows_reversed`): both firmwares set the SSD1677
//! up the same way (01h with TB = 0, data entry 01h: X up, Y down, the window from row 479 to 0,
//! the Y counter at 0), and LovyanGFX's driver for this glass says why ("Gates are reversed on
//! this panel -> reverse Y and use Y-decrement", Panel_SSD1677.inl L285-312). Waveshare's
//! `epaper_port.c` (ESP32-S3-ePaper-3.97 examples/esp-idf/08, the factory application, and
//! the Arduino `EPD_3in97.cpp` L146-176) and xiaozhi's `custom_lcd_display.cc` L278-313 send
//! the same sequence; with the rows taken in the controller's order the factory picture came out
//! mirrored and xiaozhi's upside down.
//!
//! Guesses (README, known discrepancies): the TG28 is modelled as the AXP2101 its driver takes it
//! for; the QMI8658's address (0x6A and 0x6B both appear in the sources); the amplifier is taken
//! as an NS4150B-like enable; the dial's keys read low while pressed; the microSD card (SDMMC) and
//! the LEDs (on the UART pins) are not modelled.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring};
use chips::audio::es8311::Es8311;
use chips::audio::ns4150b::Ns4150b;
use chips::display::ssd1677::SSD1677;
use chips::display::PanelSpec;
use chips::motion::qmi8658::Qmi8658;
use chips::power::axp2101::Axp2101;
use chips::rtc::pcf85063a::Pcf85063a;
use chips::sensor::shtc3::{Shtc3, Variant as Shtc3Variant};
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_PWR_KEY: u8 = 1;
pub const PIN_EPD_BUSY: u8 = 3;
pub const PIN_DIAL_UP: u8 = 4;
pub const PIN_DIAL_PRESS: u8 = 5;
pub const PIN_DIAL_DOWN: u8 = 6;
pub const PIN_EPD_DC: u8 = 9;
pub const PIN_EPD_CS: u8 = 10;
pub const PIN_EPD_SCK: u8 = 11;
pub const PIN_EPD_MOSI: u8 = 12;
pub const PIN_I2S_IN: u8 = 21;
pub const PIN_PA: u8 = 39;
pub const PIN_I2C_SDA: u8 = 41;
pub const PIN_I2C_SCL: u8 = 42;
pub const PIN_EPD_RESET: u8 = 46;
pub const PIN_I2S_OUT: u8 = 48;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct Epaper397Wiring { pmic: Shared<Axp2101>, pa: Shared<Ns4150b> }
impl Wiring for Epaper397Wiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let pa = lines.driven(PIN_PA) == Some(true);
        self.pa.lock().unwrap().set_ctrl(pa);
        Rails { powered: self.pmic.lock().unwrap().powered, panel_reset: lines.driven(PIN_EPD_RESET) == Some(false), backlight: 0.0,
                outputs: vec![("speaker", pa as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_PA | 1 << PIN_EPD_RESET }
    fn load_ma(&self, _: &Rails) -> f64 { 70.0 }
    /// The PWR key reads high on GPIO1 while it is pressed.
    fn inputs(&self, _: &Rails, _: Option<&chips::display::PanelSpec>) -> Vec<(u8, bool)> { vec![(PIN_PWR_KEY, self.pmic.lock().unwrap().key_down())] }
}

pub fn board() -> Board {
    let (pmic, codec, pa) = (shared(Axp2101::new()), shared(Es8311::new()), shared(Ns4150b::new()));
    let (rtc, env, imu) = (shared(Pcf85063a::new()), shared(Shtc3::new(Shtc3Variant::Shtc3)), shared(Qmi8658::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x34, &pmic).chip(chips::audio::es8311::address(false), &codec)
        .chip(0x51, &rtc).chip(0x70, &env).chip(0x6b, &imu);
    // the glass's gates run bottom to top (see above)
    let epd = SpiBus::new(PIN_EPD_SCK, PIN_EPD_MOSI, None).panel_with_busy(PanelSpec { rows_reversed: true, ..SSD1677 }, PIN_EPD_CS, PIN_EPD_DC, PIN_EPD_BUSY);
    Board::new(family().device("esp32-s3-epaper-3.97"), Epaper397Wiring { pmic: pmic.clone(), pa: pa.clone() })
        .with_pmic(&pmic).with_rtc(&rtc).with_env(&env).with_imu(&imu)
        .with_key("boot", PIN_BOOT).with_key("up", PIN_DIAL_UP).with_key("press", PIN_DIAL_PRESS).with_key("down", PIN_DIAL_DOWN)
        .with_audio_chip_in(PIN_I2S_IN, &codec).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &pa)
        .with_i2c(i2c).with_spi(epd).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("esp32-s3-epaper-3.97"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
