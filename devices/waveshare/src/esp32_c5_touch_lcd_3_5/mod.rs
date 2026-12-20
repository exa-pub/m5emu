//! Waveshare ESP32-C5-Touch-LCD-3.5: an ESP32-C5-WROOM-1U-N32R8 (32 MB flash, 8 MB PSRAM) in a
//! black case, a 320 × 480 ST7796 IPS panel and a microSD slot on one SPI bus, and on one I2C bus
//! an AXP2101, a CH32V006 running Waveshare's expander firmware (the panel's and the touch
//! controller's resets, the amplifier's enable, the PWR key, the backlight's PWM), an FT6336 touch
//! controller, an ES8311 codec with an NS4150B amplifier, a PCF85063A, a QMI8658 and an SHTC3;
//! BOOT and PWR keys. The -C kits add a BF3901 camera on a two-wire SPI camera port.
//!
//! | GPIO | wired to                     | GPIO | wired to                            |
//! | ---- | ---------------------------- | ---- | ----------------------------------- |
//! | 27, 26 | I2C SDA, SCL               | 9    | microSD CS                          |
//! | 3    | touch interrupt              | 23, 10 | I2S BCLK, LRCK (no MCLK)          |
//! | 6, 7, 2 | SPI SCK, MOSI, MISO       | 25, 24 | I2S data to and from the ES8311   |
//! | 5, 8 | LCD D/C, CS                  | 28   | BOOT key (low = pressed)            |
//! | 12, 11, 0, 1 | camera CS, SCLK, D0, D1 (-C kits) |  |                            |
//!
//! CH32V006 pins: EXIO0 touch reset, EXIO1 LCD reset, EXIO5 amplifier enable (all low = reset /
//! off), EXIO6 the PWR key (an input); its PWM is the backlight. From xiaozhi-esp32
//! (`main/boards/waveshare/esp32-c5-touch-lcd-3.5`: config.h, every pin above; the `.cc`: the
//! AXP2101 at 0x34, the ST7796 driven BGR, inverted and mirrored in X, the FT6336 through the
//! FT5x06 driver at 0x38, the expander through `custom_io_expander_ch32v003`) and Waveshare's
//! schematic (the CH32V006K8U7, the AXP2101, the SHTC3, the RTC and the IMU on the bus). QMI8658
//! at 0x6B, PCF85063A 0x51, SHTC3 0x70, as on Waveshare's other boards.
//!
//! Guesses (README): the QMI8658's address; that the PWR key reaches the expander's EXIO6 as well
//! as the AXP2101's PWRON; the AXP2101's start-up programming (its defaults). The BF3901 on the
//! C5's PARLIO camera port is not modelled: this is the kit without a camera.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring};
use chips::audio::es8311::{self, Es8311};
use chips::audio::ns4150b::Ns4150b;
use chips::display::st7796::ST7796;
use chips::display::PanelSpec;
use chips::io_expander::ch32v006::{self, Ch32v003};
use chips::io_expander::IoExpander;
use chips::motion::qmi8658::Qmi8658;
use chips::power::axp2101::Axp2101;
use chips::rtc::pcf85063a::Pcf85063a;
use chips::sensor::shtc3::{Shtc3, Variant as EnvVariant};
use chips::storage::sdcard::SdCard;
use chips::touch::ft6336u::{self, Ft6336u};
use std::sync::OnceLock;

pub const PIN_MISO: u8 = 2;
pub const PIN_TOUCH_INT: u8 = 3;
pub const PIN_LCD_DC: u8 = 5;
pub const PIN_SCLK: u8 = 6;
pub const PIN_MOSI: u8 = 7;
pub const PIN_LCD_CS: u8 = 8;
pub const PIN_SD_CS: u8 = 9;
pub const PIN_I2S_IN: u8 = 24;
pub const PIN_I2S_OUT: u8 = 25;
pub const PIN_I2C_SCL: u8 = 26;
pub const PIN_I2C_SDA: u8 = 27;
pub const PIN_BOOT: u8 = 28;
/// CH32V006 pins
const IO_TOUCH_RESET: u8 = 0;
const IO_LCD_RESET: u8 = 1;
const IO_PA: u8 = 5;
const IO_PWR_KEY: u8 = 6;

/// The IPS glass in front of the ST7796: the firmware inverts it, sets BGR and mirrors X for an
/// upright, true-coloured picture (as on Waveshare's ESP32-P4 3.5" board).
pub const ST7796_C5_3_5: PanelSpec = PanelSpec { name: "ST7796-C5-3.5", ips: true, bgr_glass: true, cols_reversed: true, ..ST7796 };

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct C5Lcd35Wiring { pmic: Shared<Axp2101>, io: Shared<Ch32v003>, pa: Shared<Ns4150b> }
impl Wiring for C5Lcd35Wiring {
    fn rails(&self, _lines: &Lines) -> Rails {
        let p = self.pmic.lock().unwrap();
        let io = self.io.lock().unwrap();
        let pa = io.output(IO_PA) == Some(true);
        self.pa.lock().unwrap().set_ctrl(pa);
        Rails { powered: p.powered, panel_reset: io.output(IO_LCD_RESET) == Some(false), touch_reset: io.output(IO_TOUCH_RESET) == Some(false),
                backlight: io.duty(), outputs: vec![("speaker", pa as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 0 }
    fn load_ma(&self, r: &Rails) -> f64 { 110.0 + 120.0 * r.backlight }
    /// The PWR key reaches the SoC through the expander's EXIO6 (low = pressed, a guess).
    fn inputs(&self, _: &Rails, _: Option<&chips::display::PanelSpec>) -> Vec<(u8, bool)> {
        let down = self.pmic.lock().unwrap().key_down();
        self.io.lock().unwrap().set_input(IO_PWR_KEY, !down);
        Vec::new()
    }
}

pub fn board() -> Board {
    let (pmic, io, touch, codec, pa) = (shared(Axp2101::new()), shared(ch32v006::new()), shared(Ft6336u::new()), shared(Es8311::new()), shared(Ns4150b::new()));
    let (rtc, imu, env) = (shared(Pcf85063a::new()), shared(Qmi8658::new()), shared(Shtc3::new(EnvVariant::Shtc3)));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x34, &pmic).chip(ch32v006::ADDRESS, &io).chip(ft6336u::ADDRESS, &touch)
        .chip(es8311::address(false), &codec).chip(0x51, &rtc).chip(0x6b, &imu).chip(0x70, &env);
    let spi = SpiBus::new(PIN_SCLK, PIN_MOSI, Some(PIN_MISO)).panel(ST7796_C5_3_5, PIN_LCD_CS, PIN_LCD_DC).card(PIN_SD_CS, Some(SdCard::formatted(64)));
    Board::new(family().device("esp32-c5-touch-lcd-3.5"), C5Lcd35Wiring { pmic: pmic.clone(), io: io.clone(), pa: pa.clone() })
        .with_pmic(&pmic).with_touch(&touch, Some(PIN_TOUCH_INT), 320, 480).with_rtc(&rtc).with_imu(&imu).with_env(&env)
        .with_key("boot", PIN_BOOT)
        .with_audio_chip_in(PIN_I2S_IN, &codec).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &pa)
        .with_i2c(i2c).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("esp32-c5-touch-lcd-3.5"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
