//! Waveshare ESP32-C6-Touch-AMOLED-2.06: an ESP32-C6 with 16 MB of flash in a black watch case, a
//! 2.06" 410 × 502 AMOLED with a CO5300 on quad SPI (its glass 22 columns into the RAM) and an
//! FT3168 touch panel over it, and on one I2C bus an AXP2101, an ES8311 codec with an NS4150B
//! amplifier, an ES7210 with two microphones, a PCF85063A clock and a QMI8658 IMU; BOOT and PWR
//! (the AXP2101's PWRON) keys.
//!
//! | GPIO | wired to                         | GPIO | wired to                           |
//! | ---- | -------------------------------- | ---- | ---------------------------------- |
//! | 8, 7 | I2C SDA, SCL (AXP2101 0x34, ES8311 0x18, ES7210 0x40, FT3168 0x38, PCF85063A 0x51, QMI8658 0x6B) | 15 | touch INT |
//! | 0, 5 | AMOLED SCLK, CS                  | 1..4 | AMOLED QSPI data 0..3              |
//! | 11, 10 | AMOLED and touch resets (low)  | 6    | NS4150B CTRL (high = on)           |
//! | 19, 20, 22 | I2S MCLK, BCLK, LRCK       | 23, 21 | I2S data to the ES8311, from the ES7210 |
//! | 9    | BOOT key (low = pressed)         |      |                                    |
//!
//! Pins from Waveshare's ESP-IDF BSP (`waveshare/esp32_c6_touch_amoled_2_06` 2.0.1: header L34-55,
//! `.c` L415, L442-486, the FT3168 at 0x38) and xiaozhi-esp32 v2.6.0
//! `main/boards/waveshare/esp32-c6-touch-amoled-2.06` (config.h; the `.cc`: the AXP2101 at 0x34 with
//! ALDO1 and ALDO2 at 3.3 V, the panel through the SH8601 driver with a column gap of 22).
//!
//! Guesses (README, known discrepancies): the AXP2101's start-up programming (ALDO1..3 on, as on
//! the S3 sibling, whose factory image never writes them); the QMI8658's address.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring, NO_PIN};
use chips::audio::es7210::Es7210;
use chips::audio::es8311::Es8311;
use chips::audio::ns4150b::Ns4150b;
use chips::display::co5300::CO5300_410X502;
use chips::motion::qmi8658::Qmi8658;
use chips::power::axp2101::{Axp2101, Ldo};
use chips::rtc::pcf85063a::Pcf85063a;
use std::sync::OnceLock;

pub const PIN_LCD_SCLK: u8 = 0;
pub const PIN_LCD_D0: u8 = 1;
pub const PIN_LCD_CS: u8 = 5;
pub const PIN_PA: u8 = 6;
pub const PIN_I2C_SCL: u8 = 7;
pub const PIN_I2C_SDA: u8 = 8;
pub const PIN_BOOT: u8 = 9;
pub const PIN_TOUCH_RESET: u8 = 10;
pub const PIN_LCD_RESET: u8 = 11;
pub const PIN_TOUCH_INT: u8 = 15;
pub const PIN_I2S_IN: u8 = 21;
pub const PIN_I2S_OUT: u8 = 23;

/// ALDO1..ALDO3 start at 3.3 V, as on the ESP32-S3-Touch-AMOLED-2.06 (a guess).
const AXP2101_OTP: &[(u8, u8)] = &[(0x90, 0x07), (0x92, 0x1c), (0x93, 0x1c), (0x94, 0x1c)];

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct C6Amoled206Wiring { pmic: Shared<Axp2101>, pa: Shared<Ns4150b> }
impl Wiring for C6Amoled206Wiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let p = self.pmic.lock().unwrap();
        // the NS4150B's CTRL follows GPIO6 (held off while the pin floats: a guess)
        let pa = lines.driven(PIN_PA) == Some(true);
        self.pa.lock().unwrap().set_ctrl(pa);
        Rails { powered: p.powered, panel_reset: lines.driven(PIN_LCD_RESET) == Some(false), touch_reset: lines.driven(PIN_TOUCH_RESET) == Some(false),
                // an AMOLED makes its own light: the brightness is its WRDISBV register
                backlight: 1.0, audio_in_power: p.ldo_on(Ldo::Aldo1), audio_out_power: true,
                outputs: vec![("speaker", pa as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_PA | 1 << PIN_LCD_RESET | 1 << PIN_TOUCH_RESET }
    fn load_ma(&self, _: &Rails) -> f64 { 130.0 }
}

pub fn board() -> Board {
    let (pmic, imu, rtc) = (shared(Axp2101::with_otp(AXP2101_OTP)), shared(Qmi8658::new()), shared(Pcf85063a::new()));
    let (codec, adc, pa) = (shared(Es8311::new()), shared(Es7210::new()), shared(Ns4150b::new()));
    let touch = shared(chips::touch::ft3168::new());
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x34, &pmic).chip(0x6b, &imu).chip(0x51, &rtc)
        .chip(chips::audio::es8311::address(false), &codec).chip(0x40, &adc).chip(chips::touch::ft3168::ADDRESS, &touch);
    let lcd = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_D0, None).panel(CO5300_410X502, PIN_LCD_CS, NO_PIN);
    Board::new(family().device("esp32-c6-touch-amoled-2.06"), C6Amoled206Wiring { pmic: pmic.clone(), pa: pa.clone() })
        .with_pmic(&pmic).with_imu(&imu).with_rtc(&rtc).with_touch(&touch, Some(PIN_TOUCH_INT), 410, 502)
        .with_key("boot", PIN_BOOT)
        // echo reference: the ES8311's OUTP into ADC_MIC3_P through the AEC divider (2.2k, 470 nF,
        // 10k/20k, 220 nF), ESP32-C6-Touch-AMOLED-2.06 schematic, block "AEC"
        .with_audio_in(PIN_I2S_IN, &adc).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &pa).with_audio_reference(PIN_I2S_IN, PIN_I2S_OUT, chips::audio::es7210::MIC3)
        .with_i2c(i2c).with_spi(lcd).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("esp32-c6-touch-amoled-2.06"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
