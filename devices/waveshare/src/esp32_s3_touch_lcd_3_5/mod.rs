//! Waveshare ESP32-S3-Touch-LCD-3.5 and 3.5B: an ESP32-S3R8 (8 MB octal PSRAM) with 16 MB of
//! flash behind a 3.5" 320 × 480 IPS panel — an ST7796 on SPI with an FT6336 touch controller on
//! the 3.5, an AXS15231B on quad SPI with its own touch side on the 3.5B — and on one I2C bus an
//! AXP2101, a TCA9554 expander (the panel's reset, the amplifier's enable), an ES8311 codec with
//! an NS4150B amplifier, a PCF85063A clock and a QMI8658 IMU; BOOT and PWR keys.
//!
//! | GPIO | wired to                         | GPIO | wired to                           |
//! | ---- | -------------------------------- | ---- | ---------------------------------- |
//! | 8, 7 | I2C SDA, SCL (AXP2101 0x34, TCA9554 0x20, ES8311 0x18, PCF85063A 0x51, QMI8658 0x6B; FT6336 0x38 / AXS15231B touch 0x3B) | 6 | backlight (PWM, high = lit) |
//! | 5    | panel SCLK                       | 1, 2, 3 | 3.5: MOSI, MISO, D/C (no CS); 3.5B: QSPI data 0..2 |
//! | 4, 12 | 3.5B: QSPI data 3, CS           | 13, 15 | I2S BCLK, LRCK                    |
//! | 12 / 44 | I2S MCLK (3.5 / 3.5B)         | 16, 14 | I2S data to and from the ES8311  |
//! | 0    | BOOT key (low = pressed)         | 11, 10, 9 | microSD CLK, CMD, D0 (SDMMC)    |
//!
//! TCA9554 (0x20): EXIO1 the panel's reset (low = reset), EXIO7 the NS4150B's CTRL (high = on);
//! EXIO0 is pulsed with EXIO1, its use not documented. The PWR key is the AXP2101's PWRON.
//!
//! Pins from xiaozhi-esp32 v2.6.0 `main/boards/waveshare/esp32-s3-touch-lcd-3.5` and `-3.5b`
//! (config.h; the `.cc`: the AXP2101 at 0x34 with ALDO1, BLDO1 and BLDO2 on, the TCA9554's EXIO0
//! and EXIO1 low for 100 ms then EXIO1 and EXIO7 high, the 3.5's ST7796 driven BGR and inverted
//! with its rows and columns exchanged, the FT6336 through the FT5x06 driver, the 3.5B's
//! AXS15231B and its touch side) and Waveshare's wiki (both revisions, the camera of the -C kit
//! on the DVP pins 38, 17, 18, 41 and 45..21).
//!
//! Guesses (README, known discrepancies): the AXP2101's start-up programming (ALDO1 on); the
//! camera of the -C kit and the microSD card (SDMMC) are not modelled: this is the bare board.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring, NO_PIN};
use chips::audio::es8311::Es8311;
use chips::audio::ns4150b::Ns4150b;
use chips::display::axs15231b::AXS15231B_320X480;
use chips::touch::axs15231b::Axs15231bTouch;
use chips::display::st7796::ST7796;
use chips::display::PanelSpec;
use chips::io_expander::tca9554::{Pca953x, Variant as ExpanderVariant};
use chips::io_expander::IoExpander;
use chips::motion::qmi8658::Qmi8658;
use chips::power::axp2101::Axp2101;
use chips::rtc::pcf85063a::Pcf85063a;
use chips::touch::ft6336u::{self, Ft6336u};
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_LCD_D0: u8 = 1;
pub const PIN_LCD_MISO: u8 = 2;
pub const PIN_LCD_DC: u8 = 3;
pub const PIN_LCD_SCLK: u8 = 5;
pub const PIN_BACKLIGHT: u8 = 6;
pub const PIN_I2C_SCL: u8 = 7;
pub const PIN_I2C_SDA: u8 = 8;
pub const PIN_QSPI_CS: u8 = 12;
pub const PIN_I2S_IN: u8 = 14;
pub const PIN_I2S_OUT: u8 = 16;
/// TCA9554 pins
const EXIO_LCD_RESET: u8 = 1;
const EXIO_PA: u8 = 7;

/// ALDO1 starts at 3.3 V (a guess: xiaozhi enables it itself).
const AXP2101_OTP: &[(u8, u8)] = &[(0x90, 0x01), (0x92, 0x1c)];

/// The 3.5's IPS glass in front of the ST7796: the factory image inverts it, sets BGR and mirrors
/// X (MADCTL 48h) for an upright, true-coloured picture (as on Waveshare's C5 and P4 3.5" boards).
pub const ST7796_S3_3_5: PanelSpec = PanelSpec { name: "ST7796-S3-3.5", ips: true, bgr_glass: true, cols_reversed: true, ..ST7796 };

#[derive(Clone, Copy, PartialEq, Eq, Debug, emu_snap::Snap)]
pub enum Model { Lcd35, Lcd35b }
impl Model {
    fn id(self) -> &'static str { match self { Model::Lcd35 => "esp32-s3-touch-lcd-3.5", Model::Lcd35b => "esp32-s3-touch-lcd-3.5b" } }
}

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct Lcd35Wiring { pmic: Shared<Axp2101>, io: Shared<Pca953x>, pa: Shared<Ns4150b> }
impl Wiring for Lcd35Wiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let p = self.pmic.lock().unwrap();
        let io = self.io.lock().unwrap();
        let pa = io.output(EXIO_PA) == Some(true);
        self.pa.lock().unwrap().set_ctrl(pa);
        Rails { powered: p.powered, panel_reset: io.output(EXIO_LCD_RESET) == Some(false),
                backlight: lines.average(PIN_BACKLIGHT, 0.0), outputs: vec![("speaker", pa as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_BACKLIGHT }
    fn load_ma(&self, r: &Rails) -> f64 { 120.0 + 100.0 * r.backlight }
}

fn build(model: Model) -> Board {
    let (pmic, io, imu, rtc) = (shared(Axp2101::with_otp(AXP2101_OTP)), shared(Pca953x::new(ExpanderVariant::Tca9554)), shared(Qmi8658::new()), shared(Pcf85063a::new()));
    let (codec, pa) = (shared(Es8311::new()), shared(Ns4150b::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x34, &pmic).chip(0x20, &io).chip(chips::audio::es8311::address(false), &codec)
        .chip(0x51, &rtc).chip(0x6b, &imu);
    let b = Board::new(family().device(model.id()), Lcd35Wiring { pmic: pmic.clone(), io, pa: pa.clone() })
        .with_pmic(&pmic).with_imu(&imu).with_rtc(&rtc).with_key("boot", PIN_BOOT)
        .with_audio_chip_in(PIN_I2S_IN, &codec).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &pa);
    match model {
        Model::Lcd35 => {
            let touch = shared(Ft6336u::new());
            b.with_touch(&touch, None, 320, 480).with_i2c(i2c.chip(ft6336u::ADDRESS, &touch))
                .with_spi(SpiBus::new(PIN_LCD_SCLK, PIN_LCD_D0, Some(PIN_LCD_MISO)).panel(ST7796_S3_3_5, NO_PIN, PIN_LCD_DC))
        }
        Model::Lcd35b => {
            let touch = shared(Axs15231bTouch::default());
            b.with_touch(&touch, None, 320, 480).with_i2c(i2c.chip(chips::touch::axs15231b::ADDRESS, &touch))
                .with_spi(SpiBus::new(PIN_LCD_SCLK, PIN_LCD_D0, None).panel(AXS15231B_320X480, PIN_QSPI_CS, NO_PIN))
        }
    }.ready()
}

pub fn devices() -> Vec<Device> {
    vec![Device { info: family().device(Model::Lcd35.id()), build: Box::new(|| build(Model::Lcd35)) }, Device { info: family().device(Model::Lcd35b.id()), build: Box::new(|| build(Model::Lcd35b)) }]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
