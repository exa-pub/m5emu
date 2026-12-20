//! Waveshare ESP32-C6-Touch-LCD-1.83: an ESP32-C6 with 16 MB of flash, a 240 × 284 ST7789P IPS
//! panel and a microSD slot on one SPI bus, and on one I2C bus an AXP2101 (the 3.3 V and the
//! analog audio supply), a CST816D touch controller, an ES8311 codec (through an NS4150B), an
//! ES7210 microphone ADC, a PCF85063A and a QMI8658; a BOOT and a PWR key.
//!
//! | GPIO | wired to                     | GPIO | wired to                            |
//! | ---- | ---------------------------- | ---- | ----------------------------------- |
//! | 0    | NS4150B CTRL (high = on)     | 9    | BOOT key (low = pressed)            |
//! | 1, 2, 16 | SPI SCK, MOSI, MISO      | 11   | touch interrupt                     |
//! | 3, 4, 5 | LCD D/C, reset, CS        | 17   | microSD CS                          |
//! | 6    | backlight (PWM, high = lit)  | 18   | PWR key (low = pressed)             |
//! | 7, 8 | I2C SDA, SCL                 | 19, 20, 22 | I2S MCLK, BCLK, LRCK          |
//! |      |                              | 21, 23 | I2S in from the ES7210, out to the ES8311 |
//!
//! Pins from xiaozhi-esp32 (`main/boards/waveshare/esp32-c6-touch-lcd-1.83/config.h`: the
//! AXP2101 set up as on the S3 version, CST816S at 0x15 without a reset line) and Waveshare's
//! examples (`examples/ESP-IDF/mp3_play_03/main/hardeware_driver/bsp_board.h`: the SD slot on
//! the LCD's bus with CS 17 and MISO 16, I2C SDA 7 and SCL 8). The addresses are the S3 version's
//! (ES8311 0x18, ES7210 0x40, PCF85063A 0x51, QMI8658 0x6B, AXP2101 0x34).
//!
//! Guesses (README): the AXP2101 starts ALDO1 on as on the S3 version; the PWR key reads low
//! while held (xiaozhi treats it as an ordinary active-low button).
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring};
use chips::audio::es7210::Es7210;
use chips::audio::es8311::Es8311;
use chips::audio::ns4150b::Ns4150b;
use chips::display::st7789::ST7789_240X284;
use chips::motion::qmi8658::Qmi8658;
use chips::power::axp2101::{Axp2101, Ldo};
use chips::rtc::pcf85063a::Pcf85063a;
use chips::storage::sdcard::SdCard;
use chips::touch::cst816::{Cst816, Variant as TouchVariant};
use std::sync::OnceLock;

pub const PIN_PA: u8 = 0;
pub const PIN_SCLK: u8 = 1;
pub const PIN_MOSI: u8 = 2;
pub const PIN_LCD_DC: u8 = 3;
pub const PIN_LCD_RESET: u8 = 4;
pub const PIN_LCD_CS: u8 = 5;
pub const PIN_BACKLIGHT: u8 = 6;
pub const PIN_I2C_SDA: u8 = 7;
pub const PIN_I2C_SCL: u8 = 8;
pub const PIN_BOOT: u8 = 9;
pub const PIN_TOUCH_INT: u8 = 11;
pub const PIN_MISO: u8 = 16;
pub const PIN_SD_CS: u8 = 17;
pub const PIN_PWR: u8 = 18;
pub const PIN_I2S_IN: u8 = 21;
pub const PIN_I2S_OUT: u8 = 23;

/// The S3 version's AXP2101 start-up (ALDO1 on at 3.3 V; a guess carried over).
const AXP2101_OTP: &[(u8, u8)] = &[(0x90, 0x01), (0x92, 0x1c)];

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct Lcd183Wiring { pmic: Shared<Axp2101>, pa: Shared<Ns4150b> }
impl Wiring for Lcd183Wiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let p = self.pmic.lock().unwrap();
        let pa = lines.driven(PIN_PA) == Some(true);
        self.pa.lock().unwrap().set_ctrl(pa);
        Rails { powered: p.powered, panel_reset: lines.driven(PIN_LCD_RESET) == Some(false), backlight: lines.average(PIN_BACKLIGHT, 0.0),
                audio_in_power: p.ldo_on(Ldo::Aldo1), outputs: vec![("speaker", pa as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_PA | 1 << PIN_LCD_RESET | 1 << PIN_BACKLIGHT }
    fn load_ma(&self, r: &Rails) -> f64 { 90.0 + 60.0 * r.backlight }
}

pub fn board() -> Board {
    let (pmic, touch, rtc, imu) = (shared(Axp2101::with_otp(AXP2101_OTP)), shared(Cst816::new(TouchVariant::Cst816d)), shared(Pcf85063a::new()), shared(Qmi8658::new()));
    let (codec, adc, pa) = (shared(Es8311::new()), shared(Es7210::new()), shared(Ns4150b::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x34, &pmic).chip(0x15, &touch).chip(0x51, &rtc).chip(0x6b, &imu)
        .chip(chips::audio::es8311::address(false), &codec).chip(0x40, &adc);
    let spi = SpiBus::new(PIN_SCLK, PIN_MOSI, Some(PIN_MISO)).panel(ST7789_240X284, PIN_LCD_CS, PIN_LCD_DC).card(PIN_SD_CS, Some(SdCard::formatted(64)));
    Board::new(family().device("esp32-c6-touch-lcd-1.83"), Lcd183Wiring { pmic: pmic.clone(), pa: pa.clone() })
        .with_pmic(&pmic).with_rtc(&rtc).with_imu(&imu).with_touch(&touch, Some(PIN_TOUCH_INT), 240, 284)
        .with_key("boot", PIN_BOOT).with_key("pwr", PIN_PWR)
        // echo reference: the ES8311's OUTP into ADC_MIC3_P through the AEC divider (2.2k, 470 nF,
        // 10k/20k, 220 nF), ESP32-C6-Touch-LCD-1.83 Rev1.2 schematic, block "AEC"
        .with_audio_in(PIN_I2S_IN, &adc).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &pa).with_audio_reference(PIN_I2S_IN, PIN_I2S_OUT, chips::audio::es7210::MIC3)
        .with_i2c(i2c).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("esp32-c6-touch-lcd-1.83"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
