//! Waveshare ESP32-Touch-LCD-3.5: a classic ESP32-D0WDR2-V3 (2 MB of PSRAM in the package) with
//! 16 MB of flash in a black case, a 320 × 480 ST7796 IPS panel and a microSD slot on one SPI bus,
//! and on one I2C bus an AXP2101, a TCA9554 expander (the panel's and the touch controller's
//! resets, the amplifier's enable), an FT6336 touch controller, an ES8311 codec with an NS4150B
//! amplifier and a PCF85063A clock; BOOT and PWR keys.
//!
//! | GPIO | wired to                         | GPIO | wired to                           |
//! | ---- | -------------------------------- | ---- | ---------------------------------- |
//! | 21, 22 | I2C SDA, SCL (AXP2101 0x34, TCA9554 0x20, FT6336 0x38, ES8311 0x18, PCF85063A 0x51) | 37 | touch INT |
//! | 18, 23, 19 | SPI SCLK, MOSI, MISO       | 5, 27 | LCD CS, D/C                       |
//! | 15   | microSD CS                       | 25   | backlight (PWM, high = lit)        |
//! | 2, 4 | I2S BCLK, LRCK                   | 12, 34 | I2S data to and from the ES8311  |
//! | 0    | BOOT key (low = pressed)         | 36   | PWR key (high = pressed)           |
//!
//! TCA9554 (0x20): EXIO0 the LCD's reset, EXIO1 the touch controller's (low = reset), EXIO2 the
//! NS4150B's CTRL (high = on).
//!
//! Pins from xiaozhi-esp32 v2.6.0 `main/boards/waveshare/esp32-touch-lcd-3.5` (config.h; the `.cc`:
//! the AXP2101 at 0x34, the expander's pins, the ST7796 driven BGR and inverted with its rows and
//! columns exchanged, the PWR key read high on GPIO36 at L291) and Waveshare's wiki (the Arduino
//! examples' expander pins). xiaozhi names GPIO3 (U0RXD) as I2S MCLK; the factory image uses no
//! MCLK, and the ES8311 is taken to clock from BCLK.
//!
//! Guesses (README, known discrepancies): the AXP2101's start-up programming (ALDO1 on); that the
//! PWR key reaches GPIO36 as well as the AXP2101's PWRON.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring};
use chips::audio::es8311::{self, Es8311};
use chips::audio::ns4150b::Ns4150b;
use chips::display::st7796::ST7796;
use chips::display::PanelSpec;
use chips::io_expander::tca9554::{Pca953x, Variant as ExpanderVariant};
use chips::io_expander::IoExpander;
use chips::power::axp2101::Axp2101;
use chips::rtc::pcf85063a::Pcf85063a;
use chips::storage::sdcard::SdCard;
use chips::touch::ft6336u::{self, Ft6336u};
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_LCD_CS: u8 = 5;
pub const PIN_I2S_OUT: u8 = 12;
pub const PIN_SD_CS: u8 = 15;
pub const PIN_SCLK: u8 = 18;
pub const PIN_MISO: u8 = 19;
pub const PIN_I2C_SDA: u8 = 21;
pub const PIN_I2C_SCL: u8 = 22;
pub const PIN_MOSI: u8 = 23;
pub const PIN_BACKLIGHT: u8 = 25;
pub const PIN_LCD_DC: u8 = 27;
pub const PIN_I2S_IN: u8 = 34;
pub const PIN_PWR_KEY: u8 = 36;
pub const PIN_TOUCH_INT: u8 = 37;
/// TCA9554 pins
const EXIO_LCD_RESET: u8 = 0;
const EXIO_TOUCH_RESET: u8 = 1;
const EXIO_PA: u8 = 2;

/// ALDO1 starts at 3.3 V (a guess: xiaozhi enables it itself).
const AXP2101_OTP: &[(u8, u8)] = &[(0x90, 0x01), (0x92, 0x1c)];

/// The IPS glass in front of the ST7796: the firmware inverts it, sets BGR and mirrors X for an
/// upright, true-coloured picture (as on Waveshare's C5 and P4 3.5" boards).
pub const ST7796_ESP32_3_5: PanelSpec = PanelSpec { name: "ST7796-ESP32-3.5", ips: true, bgr_glass: true, cols_reversed: true, ..ST7796 };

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
        Rails { powered: p.powered, card_power: true, panel_reset: io.output(EXIO_LCD_RESET) == Some(false), touch_reset: io.output(EXIO_TOUCH_RESET) == Some(false),
                backlight: lines.average(PIN_BACKLIGHT, 0.0), outputs: vec![("speaker", pa as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_BACKLIGHT }
    fn load_ma(&self, r: &Rails) -> f64 { 110.0 + 100.0 * r.backlight }
    /// The PWR key reads high on GPIO36 while it is pressed.
    fn inputs(&self, _: &Rails, _: Option<&chips::display::PanelSpec>) -> Vec<(u8, bool)> { vec![(PIN_PWR_KEY, self.pmic.lock().unwrap().key_down())] }
}

pub fn board() -> Board {
    let (pmic, io, rtc) = (shared(Axp2101::with_otp(AXP2101_OTP)), shared(Pca953x::new(ExpanderVariant::Tca9554)), shared(Pcf85063a::new()));
    let (codec, pa, touch) = (shared(Es8311::new()), shared(Ns4150b::new()), shared(Ft6336u::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x34, &pmic).chip(0x20, &io).chip(ft6336u::ADDRESS, &touch)
        .chip(es8311::address(false), &codec).chip(0x51, &rtc);
    let spi = SpiBus::new(PIN_SCLK, PIN_MOSI, Some(PIN_MISO)).panel(ST7796_ESP32_3_5, PIN_LCD_CS, PIN_LCD_DC).card(PIN_SD_CS, Some(SdCard::formatted(64)));
    Board::new(family().device("esp32-touch-lcd-3.5"), Lcd35Wiring { pmic: pmic.clone(), io: io.clone(), pa: pa.clone() })
        .with_pmic(&pmic).with_rtc(&rtc).with_touch(&touch, Some(PIN_TOUCH_INT), 320, 480)
        .with_key("boot", PIN_BOOT)
        .with_audio_chip_in(PIN_I2S_IN, &codec).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &pa)
        .with_i2c(i2c).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("esp32-touch-lcd-3.5"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
