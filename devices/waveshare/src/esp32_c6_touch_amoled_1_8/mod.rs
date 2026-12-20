//! Waveshare ESP32-C6-Touch-AMOLED-1.8, V1 and V2: an ESP32-C6 with 16 MB of flash in a
//! watch-style case, a 1.8" 368 × 448 AMOLED on quad SPI with a touch panel over it — an SH8601
//! with an FT3168 on V1, a CO5300 (its glass 16 columns into the RAM) with a CST820 on V2 — a
//! microSD slot on SPI pins of its own, and on one I2C bus an AXP2101, a TCA9554 expander, an
//! ES8311 codec with an NS4150B amplifier, a PCF85063A clock and a QMI8658 IMU; BOOT and PWR keys.
//!
//! | GPIO | wired to                         | GPIO | wired to                           |
//! | ---- | -------------------------------- | ---- | ---------------------------------- |
//! | 8, 7 | I2C SDA, SCL (AXP2101 0x34, TCA9554 0x20, ES8311 0x18, PCF85063A 0x51, QMI8658 0x6B; FT3168 0x38 / CST820 0x15) | 15 | touch INT |
//! | 0, 5 | AMOLED SCLK, CS                  | 1..4 | AMOLED QSPI data 0..3              |
//! | 19, 20, 22 | I2S MCLK, BCLK, LRCK       | 23, 21 | I2S data to and from the ES8311  |
//! | 11, 10, 18, 6 | microSD SCK, MOSI, MISO, CS | 9 | BOOT key (low = pressed)          |
//!
//! TCA9554 (0x20): EXIO4 the AMOLED's reset, EXIO5 the touch panel's, EXIO7 the NS4150B's CTRL
//! (high = on), EXIO3 an input (SYS_OUT, the PWR key).
//!
//! Pins from Waveshare's ESP-IDF BSP (`waveshare/esp32_c6_touch_amoled_1_8` 1.0.1: header L44-78,
//! `.c` L160-193, which resets through EXIO4 and EXIO5 and tells the variants apart by probing
//! 0x15, then 0x38) and xiaozhi-esp32 v2.6.0 `main/boards/waveshare/esp32-c6-touch-amoled-1.8`
//! and `-1.8-v2` (config.h; the `.cc`: the TCA9554's set-up, EXIO3 an input, the AXP2101 at 0x34
//! with ALDO1 and ALDO2 at 3.3 V, the SH8601 / CO5300 drivers, the V2's column gap of 16).
//!
//! Guesses (README, known discrepancies): that EXIO3 reads the PWR key high while it is pressed;
//! the AXP2101's start-up programming (ALDO1 on, as on the S3 sibling: the factory image has no
//! AXP2101 code); the QMI8658's address. The V3 board (PCB V1.2, other pins) is not modelled.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring, NO_PIN};
use chips::audio::es8311::Es8311;
use chips::audio::ns4150b::Ns4150b;
use chips::display::co5300::CO5300_368X448;
use chips::display::sh8601::SH8601_368X448;
use chips::io_expander::tca9554::{Pca953x, Variant as ExpanderVariant};
use chips::io_expander::IoExpander;
use chips::motion::qmi8658::Qmi8658;
use chips::power::axp2101::Axp2101;
use chips::rtc::pcf85063a::Pcf85063a;
use chips::storage::sdcard::SdCard;
use std::sync::OnceLock;

pub const PIN_LCD_SCLK: u8 = 0;
pub const PIN_LCD_D0: u8 = 1;
pub const PIN_LCD_CS: u8 = 5;
pub const PIN_SD_CS: u8 = 6;
pub const PIN_I2C_SCL: u8 = 7;
pub const PIN_I2C_SDA: u8 = 8;
pub const PIN_BOOT: u8 = 9;
pub const PIN_SD_MOSI: u8 = 10;
pub const PIN_SD_SCK: u8 = 11;
pub const PIN_TOUCH_INT: u8 = 15;
pub const PIN_SD_MISO: u8 = 18;
pub const PIN_I2S_IN: u8 = 21;
pub const PIN_I2S_OUT: u8 = 23;
/// TCA9554 pins
const EXIO_PWR_KEY: u8 = 3;
const EXIO_LCD_RESET: u8 = 4;
const EXIO_TOUCH_RESET: u8 = 5;
const EXIO_PA: u8 = 7;

/// ALDO1 starts at 3.3 V, as on the S3-Touch-AMOLED-1.8 of the same design (a guess).
const AXP2101_OTP: &[(u8, u8)] = &[(0x90, 0x01), (0x92, 0x1c)];

#[derive(Clone, Copy, PartialEq, Eq, Debug, emu_snap::Snap)]
pub enum Model { V1, V2 }
impl Model {
    fn id(self) -> &'static str { match self { Model::V1 => "esp32-c6-touch-amoled-1.8", Model::V2 => "esp32-c6-touch-amoled-1.8-v2" } }
}

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct C6Amoled18Wiring { pmic: Shared<Axp2101>, pa: Shared<Ns4150b>, io: Shared<Pca953x> }
impl Wiring for C6Amoled18Wiring {
    fn rails(&self, _lines: &Lines) -> Rails {
        let p = self.pmic.lock().unwrap();
        let io = self.io.lock().unwrap();
        let pa = io.output(EXIO_PA) == Some(true);
        self.pa.lock().unwrap().set_ctrl(pa);
        Rails { powered: p.powered, panel_reset: io.output(EXIO_LCD_RESET) == Some(false), touch_reset: io.output(EXIO_TOUCH_RESET) == Some(false),
                // an AMOLED makes its own light: the brightness is its WRDISBV register
                backlight: 1.0, outputs: vec![("speaker", pa as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 0 }
    fn load_ma(&self, _: &Rails) -> f64 { 120.0 }
    /// The PWR key reaches the SoC through the expander's EXIO3 (high = pressed, a guess).
    fn inputs(&self, _: &Rails, _: Option<&chips::display::PanelSpec>) -> Vec<(u8, bool)> {
        let down = self.pmic.lock().unwrap().key_down();
        self.io.lock().unwrap().set_input(EXIO_PWR_KEY, down);
        Vec::new()
    }
}

fn build(model: Model) -> Board {
    let (pmic, io, imu, rtc) = (shared(Axp2101::with_otp(AXP2101_OTP)), shared(Pca953x::new(ExpanderVariant::Tca9554)), shared(Qmi8658::new()), shared(Pcf85063a::new()));
    let (codec, pa) = (shared(Es8311::new()), shared(Ns4150b::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x34, &pmic).chip(0x20, &io).chip(chips::audio::es8311::address(false), &codec)
        .chip(0x51, &rtc).chip(0x6b, &imu);
    let sd = SpiBus::new(PIN_SD_SCK, PIN_SD_MOSI, Some(PIN_SD_MISO)).card(PIN_SD_CS, Some(SdCard::formatted(64)));
    let b = Board::new(family().device(model.id()), C6Amoled18Wiring { pmic: pmic.clone(), pa: pa.clone(), io })
        .with_pmic(&pmic).with_imu(&imu).with_rtc(&rtc).with_key("boot", PIN_BOOT)
        .with_audio_chip_in(PIN_I2S_IN, &codec).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &pa);
    match model {
        Model::V1 => {
            let touch = shared(chips::touch::ft3168::new());
            b.with_touch(&touch, Some(PIN_TOUCH_INT), 368, 448).with_i2c(i2c.chip(chips::touch::ft3168::ADDRESS, &touch))
                .with_spi(SpiBus::new(PIN_LCD_SCLK, PIN_LCD_D0, None).panel(SH8601_368X448, PIN_LCD_CS, NO_PIN))
        }
        Model::V2 => {
            let touch = shared(chips::touch::cst820::new());
            b.with_touch(&touch, Some(PIN_TOUCH_INT), 368, 448).with_i2c(i2c.chip(chips::touch::cst816::ADDRESS, &touch))
                .with_spi(SpiBus::new(PIN_LCD_SCLK, PIN_LCD_D0, None).panel(CO5300_368X448, PIN_LCD_CS, NO_PIN))
        }
    }.with_spi(sd).ready()
}

pub fn devices() -> Vec<Device> {
    vec![Device { info: family().device(Model::V2.id()), build: Box::new(|| build(Model::V2)) }, Device { info: family().device(Model::V1.id()), build: Box::new(|| build(Model::V1)) }]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
