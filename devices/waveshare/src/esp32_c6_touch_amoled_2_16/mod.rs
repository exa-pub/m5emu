//! Waveshare ESP32-C6-Touch-AMOLED-2.16: an ESP32-C6 with 16 MB of flash in a white cube case, a
//! 2.16" 480 × 480 AMOLED with a CO5300 on quad SPI and a CST9220 touch panel over it, a microSD
//! slot on the panel's bus, and on one I2C bus an AXP2101 (whose ALDO2 and ALDO3 are the
//! amplifier's enable and the AMOLED's reset), an ES8311 codec with an NS4150B amplifier, an
//! ES7210 with two microphones, a PCF85063A clock and a QMI8658 IMU; BOOT, KEY and PWR keys.
//!
//! | GPIO | wired to                         | GPIO | wired to                           |
//! | ---- | -------------------------------- | ---- | ---------------------------------- |
//! | 8, 7 | I2C SDA, SCL (AXP2101 0x34, ES8311 0x18, ES7210 0x40, CST9220 0x5A, PCF85063A 0x51, QMI8658 0x6B) | 5 | touch INT |
//! | 0, 15 | AMOLED SCLK, CS (and the card's SCLK) | 1..4 | AMOLED QSPI data 0..3 (D0, D1 the card's MOSI, MISO) |
//! | 6    | microSD CS                       | 11   | touch reset (low)                  |
//! | 19, 20, 22 | I2S MCLK, BCLK, LRCK       | 23, 21 | I2S data to the ES8311, from the ES7210 |
//! | 9    | BOOT key (low = pressed)         | 10   | KEY (low = pressed)                |
//! | 18   | the AXP2101's SYS_OUT            |      |                                    |
//!
//! Pins from Waveshare's wiki (docs.waveshare.com/ESP32-C6-Touch-AMOLED-2.16, the pin table) and
//! schematic (LCD_RESET on ALDO3 through R16, PA_CTRL on ALDO2 through R14, ALDO1 the codecs'
//! supply) and xiaozhi-esp32 v2.6.0 `main/boards/waveshare/esp32-c6-touch-amoled-2.16` (config.h;
//! the `.cc`: ALDO1..4 at 3.3 V, the panel's reset pulsed on ALDO3, MADCTL A0h in the panel's
//! initialisation, the CST9217 driver), like its ESP32-S3 sibling's glass a quarter turn from the
//! CO5300's scan.
//!
//! Guesses (README, known discrepancies): which way the quarter turn goes (the one that shows
//! xiaozhi upright, as on the S3 sibling); the AXP2101's start-up programming (its defaults:
//! nothing on the ALDOs until the firmware enables them).
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring, NO_PIN};
use chips::audio::es7210::Es7210;
use chips::audio::es8311::Es8311;
use chips::audio::ns4150b::Ns4150b;
use chips::display::co5300::CO5300_480X480;
use chips::display::PanelSpec;
use chips::motion::qmi8658::Qmi8658;
use chips::power::axp2101::{Axp2101, Ldo};
use chips::rtc::pcf85063a::Pcf85063a;
use chips::storage::sdcard::SdCard;
use chips::touch::cst9220::{self, Hynitron, Variant as TouchVariant};
use std::sync::OnceLock;

pub const PIN_LCD_SCLK: u8 = 0;
pub const PIN_LCD_D0: u8 = 1;
pub const PIN_LCD_D1: u8 = 2;
pub const PIN_TOUCH_INT: u8 = 5;
pub const PIN_SD_CS: u8 = 6;
pub const PIN_I2C_SCL: u8 = 7;
pub const PIN_I2C_SDA: u8 = 8;
pub const PIN_BOOT: u8 = 9;
pub const PIN_KEY: u8 = 10;
pub const PIN_TOUCH_RESET: u8 = 11;
pub const PIN_LCD_CS: u8 = 15;
pub const PIN_I2S_IN: u8 = 21;
pub const PIN_I2S_OUT: u8 = 23;

/// The 480 × 480 glass, mounted a quarter turn from the CO5300's scan, as on the
/// ESP32-S3-Touch-AMOLED-2.16: xiaozhi draws with MADCTL A0h (MV and MY) for an upright picture.
pub const CO5300_C6_216: PanelSpec = PanelSpec { name: "CO5300-480x480-C6-2.16", swap_xy: true, cols_reversed: true, mem_height: 480, ..CO5300_480X480 };

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct C6Amoled216Wiring { pmic: Shared<Axp2101>, pa: Shared<Ns4150b> }
impl Wiring for C6Amoled216Wiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let p = self.pmic.lock().unwrap();
        // ALDO2 is the NS4150B's CTRL, ALDO3 the AMOLED's reset line (low = reset)
        let pa = p.ldo_on(Ldo::Aldo2);
        self.pa.lock().unwrap().set_ctrl(pa);
        Rails { powered: p.powered, card_power: true, panel_reset: !p.ldo_on(Ldo::Aldo3), touch_reset: lines.driven(PIN_TOUCH_RESET) == Some(false),
                // an AMOLED makes its own light: the brightness is its WRDISBV register
                backlight: 1.0, audio_in_power: p.ldo_on(Ldo::Aldo1), audio_out_power: p.ldo_on(Ldo::Aldo1),
                outputs: vec![("speaker", pa as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_TOUCH_RESET }
    fn load_ma(&self, _: &Rails) -> f64 { 150.0 }
}

pub fn board() -> Board {
    let (pmic, imu, rtc) = (shared(Axp2101::new()), shared(Qmi8658::new()), shared(Pcf85063a::new()));
    let (codec, adc, pa) = (shared(Es8311::new()), shared(Es7210::new()), shared(Ns4150b::new()));
    let touch = shared(Hynitron::new(TouchVariant::Cst9220, 480, 480));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x34, &pmic).chip(chips::audio::es8311::address(false), &codec)
        .chip(0x40, &adc).chip(cst9220::ADDRESS, &touch).chip(0x51, &rtc).chip(0x6b, &imu);
    let lcd = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_D0, Some(PIN_LCD_D1)).panel(CO5300_C6_216, PIN_LCD_CS, NO_PIN)
        .card(PIN_SD_CS, Some(SdCard::formatted(64)));
    Board::new(family().device("esp32-c6-touch-amoled-2.16"), C6Amoled216Wiring { pmic: pmic.clone(), pa: pa.clone() })
        .with_pmic(&pmic).with_imu(&imu).with_rtc(&rtc).with_touch(&touch, Some(PIN_TOUCH_INT), 480, 480)
        .with_key("boot", PIN_BOOT).with_key("key", PIN_KEY)
        // echo reference: the ES8311's OUTP into ADC_MIC3_P through the AEC divider (2.2k, 470 nF,
        // 10k/20k, 220 nF), ESP32-C6-Touch-AMOLED-2.16 schematic, block "AEC"
        .with_audio_in(PIN_I2S_IN, &adc).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &pa).with_audio_reference(PIN_I2S_IN, PIN_I2S_OUT, chips::audio::es7210::MIC3)
        .with_i2c(i2c).with_spi(lcd).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("esp32-c6-touch-amoled-2.16"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
