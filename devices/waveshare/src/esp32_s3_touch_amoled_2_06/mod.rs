//! Waveshare ESP32-S3-Touch-AMOLED-2.06: a watch. An ESP32-S3R8 (8 MB octal PSRAM) with 32 MB of
//! flash, a 410 × 502 AMOLED with a CO5300 on quad SPI and an FT3168 touch controller over it,
//! and on one I2C bus an AXP2101, an ES8311 codec with an NS4150B amplifier, an ES7210 microphone
//! ADC, a PCF85063A clock and a QMI8658 IMU; a vibration motor, a microSD slot, BOOT and PWR.
//!
//! | GPIO | wired to                       | GPIO | wired to                            |
//! | ---- | ------------------------------ | ---- | ----------------------------------- |
//! | 0    | BOOT key (low = pressed)       | 13   | AMOLED TE                            |
//! | 1, 2, 3, 17 | microSD MOSI, SCK, MISO, CS | 14, 15 | I2C SCL, SDA                  |
//! | 4..7 | AMOLED QSPI data 0..3          | 16, 41, 45 | I2S MCLK, BCLK, LRCK          |
//! | 8    | AMOLED reset (low = reset)     | 18   | motor (high = on, through Q1)       |
//! | 9, 38 | touch reset, interrupt        | 21   | QMI8658 INT1                        |
//! | 10   | PWR key (high = pressed, through T1) | 39 | PCF85063A INT                  |
//! | 11, 12 | AMOLED SCLK, CS              | 40, 42 | I2S out to the ES8311, in from the ES7210 |
//! | 46   | NS4150B CTRL (high = on)       |      |                                     |
//!
//! From the schematic (`ESP32-S3-Touch-AMOLED-2.06.pdf`, page 1: the GPIO table, AXP2101,
//! KEYS, Motor, AMOLED) and xiaozhi-esp32's board
//! (`main/boards/waveshare/esp32-s3-touch-amoled-2.06/config.h`, `esp32-s3-touch-amoled-2.06.cc`).
//! AXP2101: DCDC1 = VCC3V3, ALDO1 = A3V3 (the ES7210's supply), ALDO2 pulls the AMOLED's
//! DSI_PWR_EN high (the panel's own supply), ALDO3 = the motor's supply; xiaozhi switches ALDO1
//! and ALDO2 on. The PWR key pulls PWRON low and, through the BSS138 T1, lets GPIO10 rise.
//! Not modelled: the SD card in SDMMC mode.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring, NO_PIN};
use chips::audio::es7210::Es7210;
use chips::audio::es8311::Es8311;
use chips::audio::ns4150b::Ns4150b;
use chips::display::co5300::CO5300_410X502;
use chips::motion::qmi8658::Qmi8658;
use chips::power::axp2101::{Axp2101, Ldo};
use chips::rtc::pcf85063a::Pcf85063a;
use chips::storage::sdcard::SdCard;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_LCD_D0: u8 = 4;
pub const PIN_LCD_RESET: u8 = 8;
pub const PIN_TOUCH_RESET: u8 = 9;
pub const PIN_PWR_KEY: u8 = 10;
pub const PIN_LCD_SCLK: u8 = 11;
pub const PIN_LCD_CS: u8 = 12;
pub const PIN_LCD_TE: u8 = 13;
pub const PIN_I2C_SCL: u8 = 14;
pub const PIN_I2C_SDA: u8 = 15;
pub const PIN_SD_CS: u8 = 17;
pub const PIN_MOTOR: u8 = 18;
pub const PIN_TOUCH_INT: u8 = 38;
pub const PIN_RTC_INT: u8 = 39;
pub const PIN_I2S_OUT: u8 = 40;
pub const PIN_I2S_IN: u8 = 42;
pub const PIN_PA: u8 = 46;

/// ALDO1 (audio), ALDO2 (the AMOLED's power enable) and ALDO3 (the motor's supply) start at
/// 3.3 V: the factory image shows its screen and its Vibration app drives the motor on GPIO18
/// (`VibrationTest.cpp`, Waveshare's factory sources) without ever writing the LDO enables or
/// voltages (registers 90h..94h). A guess from that; the OTP is not documented, and ALDO3's
/// voltage is not known.
const AXP2101_OTP: &[(u8, u8)] = &[(0x90, 0x07), (0x92, 0x1c), (0x93, 0x1c), (0x94, 0x1c)];

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct Amoled206Wiring { pmic: Shared<Axp2101>, pa: Shared<Ns4150b>, rtc: Shared<Pcf85063a> }
impl Wiring for Amoled206Wiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let p = self.pmic.lock().unwrap();
        // the NS4150B's CTRL follows GPIO46 (held off while the pin floats: a guess)
        let pa = lines.driven(PIN_PA) == Some(true);
        self.pa.lock().unwrap().set_ctrl(pa);
        let motor = p.ldo_on(Ldo::Aldo3) && lines.driven(PIN_MOTOR) == Some(true);
        Rails { powered: p.powered, panel_power: p.ldo_on(Ldo::Aldo2), card_power: true,
                panel_reset: lines.driven(PIN_LCD_RESET) == Some(false), touch_reset: lines.driven(PIN_TOUCH_RESET) == Some(false),
                // an AMOLED makes its own light: the brightness is its WRDISBV register
                backlight: 1.0,
                audio_in_power: p.ldo_on(Ldo::Aldo1), audio_out_power: true,
                outputs: vec![("speaker", pa as u8 as f64), ("vibration", motor as u8 as f64)] }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_PA | 1 << PIN_LCD_RESET | 1 << PIN_TOUCH_RESET | 1 << PIN_MOTOR }
    fn load_ma(&self, r: &Rails) -> f64 { 150.0 + if r.outputs.get(1).is_some_and(|o| o.1 > 0.0) { 80.0 } else { 0.0 } }
    fn inputs(&self, _: &Rails, _: Option<&chips::display::PanelSpec>) -> Vec<(u8, bool)> {
        vec![(PIN_PWR_KEY, self.pmic.lock().unwrap().key_down()), (PIN_RTC_INT, !self.rtc.lock().unwrap().int_low())]
    }
}

pub fn board() -> Board {
    let (pmic, imu, rtc) = (shared(Axp2101::with_otp(AXP2101_OTP)), shared(Qmi8658::new()), shared(Pcf85063a::new()));
    // the echo reference: the ES8311's OUTP into the ES7210's MIC3 through R37 2.2k, C75 0.47 µF, the
    // R38 10k / R39 20k divider and C76 0.22 µF (ESP32-S3-Touch-AMOLED-2.06 schematic, block "AEC")
    let (codec, adc, pa) = (shared(Es8311::new()), shared(Es7210::new()), shared(Ns4150b::new()));
    let touch = shared(chips::touch::ft3168::new());
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x34, &pmic).chip(0x6b, &imu).chip(0x51, &rtc)
        .chip(chips::audio::es8311::address(false), &codec).chip(0x40, &adc).chip(chips::touch::ft3168::ADDRESS, &touch);
    let lcd = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_D0, None).panel(CO5300_410X502, PIN_LCD_CS, NO_PIN).te(PIN_LCD_TE);
    let sd = SpiBus::new(2, 1, Some(3)).card(PIN_SD_CS, Some(SdCard::formatted(64)));
    Board::new(family().device("esp32-s3-touch-amoled-2.06"), Amoled206Wiring { pmic: pmic.clone(), pa: pa.clone(), rtc: rtc.clone() })
        .with_pmic(&pmic).with_imu(&imu).with_rtc(&rtc)
        .with_touch(&touch, Some(PIN_TOUCH_INT), 410, 502)
        .with_key("boot", PIN_BOOT)
        .with_audio_in(PIN_I2S_IN, &adc).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &pa).with_audio_reference(PIN_I2S_IN, PIN_I2S_OUT, chips::audio::es7210::MIC3)
        .with_i2c(i2c).with_spi(lcd).with_spi(sd).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("esp32-s3-touch-amoled-2.06"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;
    use esp_soc::board::BoardModel;

    fn i2c_write(b: &mut Board, addr: u8, reg: u8, v: u8) {
        let mut d = b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == addr).unwrap().2;
        d.start(false); d.write(reg); d.write(v); d.stop(); b.advance_to(0);
    }

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }

    #[test]
    fn aldo2_enables_the_amoled_and_aldo3_feeds_the_motor() {
        // the factory image's Vibration app: GPIO18 alone, the LDOs as they start
        let mut b = board();
        b.gpio_output_at(0, &[(PIN_MOTOR, true)], 1 << PIN_MOTOR, 1 << PIN_MOTOR);
        assert!(b.rails.outputs.contains(&("vibration", 1.0)));
        b.gpio_output_at(0, &[(PIN_MOTOR, false)], 1 << PIN_MOTOR, 1 << PIN_MOTOR);
        assert!(b.rails.panel_power);
        i2c_write(&mut b, 0x34, 0x90, 0x01);                  // ALDO2 off
        assert!(!b.rails.panel_power);
        i2c_write(&mut b, 0x34, 0x90, 0x07);                  // ALDO1..3 on
        b.gpio_output_at(0, &[(PIN_MOTOR, true)], 1 << PIN_MOTOR, 1 << PIN_MOTOR);
        assert!(b.rails.outputs.contains(&("vibration", 1.0)));
    }
}
