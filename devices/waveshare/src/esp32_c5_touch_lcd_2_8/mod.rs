//! Waveshare ESP32-C5-Touch-LCD-2.8: an ESP32-C5-WROOM-1-N32R8 (32 MB flash, 8 MB PSRAM), a
//! 240 × 320 ST7789 IPS panel and a microSD slot on one SPI bus, and on one I2C bus a CH32V003
//! running Waveshare's expander firmware (the panel's and the touch controller's resets, the
//! amplifier's enable, the backlight's PWM), a CST3530 touch controller, an ES8311 codec with an
//! NS4150B amplifier, a PCF85063A, a QMI8658 and an SHTC3; BOOT and a PWR key on the cell's latch.
//!
//! | GPIO | wired to                     | GPIO | wired to                            |
//! | ---- | ---------------------------- | ---- | ----------------------------------- |
//! | 0, 1 | I2C SDA, SCL                 | 10   | LCD CS                              |
//! | 4    | QMI8658 INT1                 | 23   | microSD CS                          |
//! | 5    | touch interrupt              | 24, 25 | I2S BCLK, LRCK (no MCLK)          |
//! | 6, 7, 8 | SPI SCK, MOSI, MISO       | 26, 27 | I2S data to and from the ES8311   |
//! | 9    | LCD D/C                      | 28   | BOOT key (low = pressed)            |
//!
//! CH32V003 pins: EXIO0 touch reset, EXIO1 LCD reset, EXIO2 the RTC's interrupt, EXIO3 amplifier
//! enable; its PWM is the backlight. From Waveshare's wiki (docs.waveshare.com/ESP32-C5-Touch-LCD-2.8,
//! "Onboard Resources", every pin above) and xiaozhi-esp32 (`main/boards/waveshare/
//! esp32-c5-touch-lcd-2.8`: the panel inverted, RGB order; the CST3530 at 0x58, the address of Waveshare's
//! `esp_lcd_touch_cst3530` component; the expander's
//! pins set high before the panel's reset pulse). QMI8658 at 0x6B, PCF85063A 0x51, SHTC3 0x70, as
//! on the C6-Touch-LCD-2.8 of the same design.
//!
//! Guesses (README): the board runs as on USB, so the PWR key changes nothing; the QMI8658's
//! address.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring};
use chips::audio::es8311::{self, Es8311};
use chips::audio::ns4150b::Ns4150b;
use chips::display::st7789::ST7789;
use chips::io_expander::ch32v003::{self, Ch32v003};
use chips::io_expander::IoExpander;
use chips::motion::qmi8658::Qmi8658;
use chips::rtc::pcf85063a::Pcf85063a;
use chips::sensor::shtc3::{Shtc3, Variant as EnvVariant};
use chips::storage::sdcard::SdCard;
use chips::touch::cst3530::{self, Cst3530};
use std::sync::OnceLock;

pub const PIN_I2C_SDA: u8 = 0;
pub const PIN_I2C_SCL: u8 = 1;
pub const PIN_TOUCH_INT: u8 = 5;
pub const PIN_SCLK: u8 = 6;
pub const PIN_MOSI: u8 = 7;
pub const PIN_MISO: u8 = 8;
pub const PIN_LCD_DC: u8 = 9;
pub const PIN_LCD_CS: u8 = 10;
pub const PIN_SD_CS: u8 = 23;
pub const PIN_I2S_OUT: u8 = 26;
pub const PIN_I2S_IN: u8 = 27;
pub const PIN_BOOT: u8 = 28;
/// CH32V003 pins
const IO_TOUCH_RESET: u8 = 0;
const IO_LCD_RESET: u8 = 1;
const IO_PA: u8 = 3;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct C5Lcd28Wiring { io: Shared<Ch32v003>, pa: Shared<Ns4150b> }
impl Wiring for C5Lcd28Wiring {
    fn rails(&self, _lines: &Lines) -> Rails {
        let io = self.io.lock().unwrap();
        let pa = io.output(IO_PA) == Some(true);
        self.pa.lock().unwrap().set_ctrl(pa);
        Rails { panel_reset: io.output(IO_LCD_RESET) == Some(false), touch_reset: io.output(IO_TOUCH_RESET) == Some(false),
                backlight: io.duty(), outputs: vec![("speaker", pa as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 0 }
    fn load_ma(&self, r: &Rails) -> f64 { 90.0 + 80.0 * r.backlight }
    /// The PWR key works the cell's latch; on USB it changes nothing the SoC sees.
    fn key(&mut self, id: &str, _down: bool) -> bool { id == "pwr" }
}

pub fn board() -> Board {
    let (io, touch, codec, pa) = (shared(Ch32v003::new()), shared(Cst3530::new(240, 320)), shared(Es8311::new()), shared(Ns4150b::new()));
    let (rtc, imu, env) = (shared(Pcf85063a::new()), shared(Qmi8658::new()), shared(Shtc3::new(EnvVariant::Shtc3)));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(ch32v003::ADDRESS, &io).chip(cst3530::ADDRESS_ALT, &touch).chip(es8311::address(false), &codec)
        .chip(0x51, &rtc).chip(0x6b, &imu).chip(0x70, &env);
    let spi = SpiBus::new(PIN_SCLK, PIN_MOSI, Some(PIN_MISO)).panel(ST7789, PIN_LCD_CS, PIN_LCD_DC).card(PIN_SD_CS, Some(SdCard::formatted(64)));
    Board::new(family().device("esp32-c5-touch-lcd-2.8"), C5Lcd28Wiring { io: io.clone(), pa: pa.clone() })
        .with_touch(&touch, Some(PIN_TOUCH_INT), 240, 320).with_rtc(&rtc).with_imu(&imu).with_env(&env)
        .with_key("boot", PIN_BOOT)
        .with_audio_chip_in(PIN_I2S_IN, &codec).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &pa)
        .with_i2c(i2c).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("esp32-c5-touch-lcd-2.8"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
