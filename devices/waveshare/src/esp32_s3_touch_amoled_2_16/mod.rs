//! Waveshare ESP32-S3-Touch-AMOLED-2.16: an ESP32-S3R8 (8 MB octal PSRAM) with 16 MB of flash in a
//! white cube case, a 2.16" 480 × 480 AMOLED with a CO5300 on quad SPI and a CST9220 touch panel
//! over it, and on one I2C bus an AXP2101, a TCA9554 expander, an ES8311 codec with an NS4150B
//! amplifier, an ES7210 with two microphones, a PCF85063A clock and a QMI8658 IMU; a microSD slot,
//! BOOT, KEY and PWR keys.
//!
//! | GPIO | wired to                         | GPIO | wired to                           |
//! | ---- | -------------------------------- | ---- | ---------------------------------- |
//! | 15, 14 | I2C SDA, SCL (AXP2101 0x34, TCA9554 0x20, ES8311 0x18, ES7210 0x40, CST9220 0x5A, PCF85063A 0x51, QMI8658 0x6B) | 11 | touch INT |
//! | 38, 12 | AMOLED SCLK, CS                | 4..7 | AMOLED QSPI data 0..3              |
//! | 39, 40 | AMOLED reset, touch reset (low) | 42, 9, 45 | I2S MCLK, BCLK, LRCK          |
//! | 8, 10 | I2S data to the ES8311, from the ES7210 | 46 | NS4150B CTRL (high = on)       |
//! | 0    | BOOT key (low = pressed)         | 18   | KEY (low = pressed)                |
//! | 2, 1, 3 | microSD CLK, CMD, D0 (SDMMC)  |      |                                    |
//!
//! Pins from Waveshare's ESP-IDF BSP (`bsp/esp32_s3_touch_amoled_2_16`, commit f496865) and xiaozhi
//! v2.6.0 `main/boards/waveshare/esp32-s3-touch-amoled-2.16` (config.h; the `.cc`: the TCA9554's
//! EXIO4 an input, the AXP2101 programmed at 0x34 with ALDO1 enabled, the CST9217 driver, the
//! ES8311 and ES7210 through `BoxAudioCodec`); the README's research (KEY on GPIO 18).
//!
//! Guesses (README, known discrepancies): the TCA9554's EXIO4 is taken to be the PWR key, as on the
//! AMOLED-1.75; the AXP2101's start-up programming (ALDO1 on); the QMI8658's address; the microSD
//! card in SDMMC mode is not modelled.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring, NO_PIN};
use chips::audio::es7210::Es7210;
use chips::audio::es8311::Es8311;
use chips::audio::ns4150b::Ns4150b;
use chips::display::co5300::CO5300_480X480;
use chips::io_expander::tca9554::{Pca953x, Variant as ExpanderVariant};
use chips::io_expander::IoExpander;
use chips::motion::qmi8658::Qmi8658;
use chips::power::axp2101::{Axp2101, Ldo};
use chips::rtc::pcf85063a::Pcf85063a;
use chips::touch::cst9220::{self, Hynitron, Variant as TouchVariant};
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_LCD_D0: u8 = 4;
pub const PIN_I2S_OUT: u8 = 8;
pub const PIN_I2S_IN: u8 = 10;
pub const PIN_TOUCH_INT: u8 = 11;
pub const PIN_LCD_CS: u8 = 12;
pub const PIN_I2C_SCL: u8 = 14;
pub const PIN_I2C_SDA: u8 = 15;
pub const PIN_KEY: u8 = 18;
pub const PIN_LCD_SCLK: u8 = 38;
pub const PIN_LCD_RESET: u8 = 39;
pub const PIN_TOUCH_RESET: u8 = 40;
pub const PIN_PA: u8 = 46;
const EXIO_PWR_KEY: u8 = 4;

/// ALDO1 (the ES7210's supply, as on the AMOLED-1.75) starts at 3.3 V: a guess.
const AXP2101_OTP: &[(u8, u8)] = &[(0x90, 0x01), (0x92, 0x1c)];

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

struct Amoled216Wiring { pmic: Shared<Axp2101>, pa: Shared<Ns4150b>, io: Shared<Pca953x> }
impl Wiring for Amoled216Wiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let p = self.pmic.lock().unwrap();
        let pa = lines.driven(PIN_PA) == Some(true);
        self.pa.lock().unwrap().set_ctrl(pa);
        Rails { powered: p.powered, panel_reset: lines.driven(PIN_LCD_RESET) == Some(false), touch_reset: lines.driven(PIN_TOUCH_RESET) == Some(false),
                // an AMOLED makes its own light: the brightness is its WRDISBV register
                backlight: 1.0, audio_in_power: p.ldo_on(Ldo::Aldo1), audio_out_power: true,
                outputs: vec![("speaker", pa as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_PA | 1 << PIN_LCD_RESET | 1 << PIN_TOUCH_RESET }
    fn load_ma(&self, _: &Rails) -> f64 { 160.0 }
    fn inputs(&self, _: &Rails, _: Option<&chips::display::PanelSpec>) -> Vec<(u8, bool)> {
        let down = self.pmic.lock().unwrap().key_down();
        self.io.lock().unwrap().set_input(EXIO_PWR_KEY, down);
        Vec::new()
    }
}

pub fn board() -> Board {
    let (pmic, io, imu, rtc) = (shared(Axp2101::with_otp(AXP2101_OTP)), shared(Pca953x::new(ExpanderVariant::Tca9554)), shared(Qmi8658::new()), shared(Pcf85063a::new()));
    let (codec, adc, pa) = (shared(Es8311::new()), shared(Es7210::new()), shared(Ns4150b::new()));
    let touch = shared(Hynitron::new(TouchVariant::Cst9220, 480, 480));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x34, &pmic).chip(0x20, &io).chip(chips::audio::es8311::address(false), &codec)
        .chip(0x40, &adc).chip(cst9220::ADDRESS, &touch).chip(0x51, &rtc).chip(0x6b, &imu);
    let lcd = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_D0, None).panel(CO5300_480X480, PIN_LCD_CS, NO_PIN);
    Board::new(family().device("esp32-s3-touch-amoled-2.16"), Amoled216Wiring { pmic: pmic.clone(), pa: pa.clone(), io })
        .with_pmic(&pmic).with_imu(&imu).with_rtc(&rtc).with_touch(&touch, Some(PIN_TOUCH_INT), 480, 480)
        .with_key("boot", PIN_BOOT).with_key("key", PIN_KEY)
        .with_audio_in(PIN_I2S_IN, &adc).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &pa)
        .with_i2c(i2c).with_spi(lcd).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("esp32-s3-touch-amoled-2.16"), build: board }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
