//! Waveshare ESP32-C5-Touch-LCD-1.69: an ESP32-C5HR8 (8 MB PSRAM in the package) with 16 MB of
//! flash, a 240 × 280 ST7789V2 IPS panel on SPI2, a BOOT key, and on one I2C bus a CST816T touch
//! controller, an ES8311 codec, a TCA9554 IO expander (amplifier enable, touch reset), a
//! BQ27220 fuel gauge, a PCF85063A clock and a QMI8658 IMU.
//!
//! | GPIO | wired to          | GPIO | wired to                      |
//! | ---- | ----------------- | ---- | ----------------------------- |
//! | 0, 1, 3, 2, 10 | I2S MCLK, BCLK, WS, in, out (ES8311) | 23 | LCD SCK |
//! | 5    | touch interrupt   | 24   | LCD D/C                       |
//! | 7    | LCD MOSI          | 26   | backlight (high = lit)        |
//! | 8, 9 | I2C SDA, SCL      | 27   | LCD CS                        |
//! | 28   | BOOT key (low = pressed) |  |                             |
//!
//! Pins from xiaozhi-esp32's board configuration (`main/boards/waveshare/esp32-c5-touch-lcd-1.69/config.h`).
//! The TCA9554 (0x20, `ESP_IO_EXPANDER_I2C_TCA9554_ADDRESS_000`) drives the amplifier enable on
//! P0 and the touch reset on P1 (`AUDIO_CODEC_PA_PIN`, `DISPLAY_TOUCH_RST_PIN`); the panel has no
//! reset line of its own. Addresses: CST816S 0x15, ES8311 0x18, PCF85063A 0x51, BQ27220 0x55;
//! the QMI8658 at 0x6B (SA0 high) is a guess from Waveshare's other boards.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring};
use chips::audio::es8311::{self, Es8311};
use chips::display::PanelSpec;
use chips::io_expander::tca9554::{Pca953x, Variant as ExpanderVariant};
use chips::io_expander::IoExpander;
use chips::motion::qmi8658::Qmi8658;
use chips::power::bq27220::Bq27220;
use chips::power::Cell;
use chips::rtc::pcf85063a::Pcf85063a;
use chips::touch::cst816::{Cst816, Variant as TouchVariant};
use std::sync::OnceLock;

pub const PIN_I2S_DIN: u8 = 2;
pub const PIN_TOUCH_INT: u8 = 5;
pub const PIN_MOSI: u8 = 7;
pub const PIN_I2C_SDA: u8 = 8;
pub const PIN_I2C_SCL: u8 = 9;
pub const PIN_I2S_DOUT: u8 = 10;
pub const PIN_SCLK: u8 = 23;
pub const PIN_LCD_DC: u8 = 24;
pub const PIN_BACKLIGHT: u8 = 26;
pub const PIN_LCD_CS: u8 = 27;
pub const PIN_BOOT: u8 = 28;
/// TCA9554 pins
const IO_PA: u8 = 0;
const IO_TOUCH_RESET: u8 = 1;

/// The ST7789V2 behind a 240 × 280 glass: rows 20..300 of its 240 × 320 RAM (xiaozhi's
/// `DISPLAY_OFFSET_Y` 0x14). IPS, driven with inversion on and RGB order.
pub const ST7789V2_240X280: PanelSpec = PanelSpec { bgr_glass: false, ips: true, ..chips::display::st7789::ST7789.glass("ST7789V2", 240, 280, 0, 20) };

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct C5Lcd169Wiring { io: Shared<Pca953x> }
impl Wiring for C5Lcd169Wiring {
    /// USB (or the cell through the ETA6098) powers the board; the backlight follows GPIO 26
    /// (PWM from LEDC), the touch reset and the amplifier the expander's P1 and P0.
    fn rails(&self, lines: &Lines) -> Rails {
        let io = self.io.lock().unwrap();
        Rails { powered: true, panel_power: true, backlight: lines.average(PIN_BACKLIGHT, 0.0),
                touch_reset: io.output(IO_TOUCH_RESET) == Some(false),
                audio_out_power: io.output(IO_PA) == Some(true), audio_in_power: true, ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_BACKLIGHT }
    fn load_ma(&self, r: &Rails) -> f64 { 90.0 + 40.0 * r.backlight }
}

pub fn board() -> Board {
    let io = shared(Pca953x::new(ExpanderVariant::Tca9554));
    let touch = shared(Cst816::new(TouchVariant::Cst816s));
    let gauge = shared(Bq27220::new(Cell::new(400.0, 0.8)));
    let rtc = shared(Pcf85063a::new());
    let imu = shared(Qmi8658::new());
    let codec = shared(Es8311::new());
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x20, &io).chip(0x15, &touch).chip(es8311::address(false), &codec)
        .chip(0x51, &rtc).chip(0x55, &gauge).chip(0x6b, &imu);
    let spi = SpiBus::new(PIN_SCLK, PIN_MOSI, None).panel(ST7789V2_240X280, PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device("esp32-c5-touch-lcd-1.69"), C5Lcd169Wiring { io })
        .with_pmic(&gauge).with_rtc(&rtc).with_imu(&imu).with_touch(&touch, Some(PIN_TOUCH_INT), 240, 280)
        .with_audio_chip_out(PIN_I2S_DOUT, &codec).with_audio_chip_in(PIN_I2S_DIN, &codec)
        .with_i2c(i2c).with_spi(spi).with_key("boot", PIN_BOOT).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("esp32-c5-touch-lcd-1.69"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }

    #[test]
    fn the_backlight_follows_gpio26() {
        let w = C5Lcd169Wiring { io: shared(Pca953x::new(ExpanderVariant::Tca9554)) };
        let mut lines = Lines::default();
        assert_eq!(w.rails(&lines).backlight, 0.0);
        lines.out_enable = 1 << PIN_BACKLIGHT; lines.out_level = 1 << PIN_BACKLIGHT;
        assert_eq!(w.rails(&lines).backlight, 1.0);
    }

    #[test]
    fn every_chip_answers_on_the_bus() {
        let mut b = board();
        let addrs: Vec<u8> = esp_soc::board::BoardModel::i2c_devices(&mut b).into_iter().map(|(_, a, _)| a).collect();
        for a in [0x15, 0x18, 0x20, 0x51, 0x55, 0x6b] { assert!(addrs.contains(&a), "{a:#x}"); }
    }
}
