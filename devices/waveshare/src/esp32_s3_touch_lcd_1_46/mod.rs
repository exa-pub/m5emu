//! Waveshare ESP32-S3-Touch-LCD-1.46: an ESP32-S3R8 (8 MB octal PSRAM) with 16 MB of flash on a
//! round bare module, a 1.46" 412 × 412 IPS panel with an SPD2010 on quad SPI and its integrated
//! touch, a PCM5101A DAC with an NS8002 amplifier and an MSM261S4030H0R microphone on I2S ports of
//! their own, and on one I2C bus a TCA9554 expander (the resets), a QMI8658 and a PCF85063A; BOOT
//! and PWR keys and a power latch.
//!
//! | GPIO | wired to                         | GPIO | wired to                           |
//! | ---- | -------------------------------- | ---- | ---------------------------------- |
//! | 11, 10 | I2C SDA, SCL (TCA9554 0x20, SPD2010 touch 0x53, QMI8658 0x6B, PCF85063A 0x51) | 4 | touch INT |
//! | 40, 21 | LCD PCLK, CS                   | 46, 45, 42, 41 | LCD QSPI data 0..3       |
//! | 18   | LCD TE                           | 5    | backlight (PWM, high = lit)        |
//! | 48, 38, 47 | speaker I2S BCLK, LRCK, data (PCM5101A) | 15, 2, 39 | microphone I2S SCK, WS, data |
//! | 0    | BOOT key (low = pressed)         | 6    | PWR key (low = pressed)            |
//! | 7    | power latch (high = keep running) | 8   | battery voltage (ADC, × 3)         |
//!
//! TCA9554 (0x20): P0 the touch panel's reset, P1 the LCD's (low = reset), P2 the microSD card's
//! D3, P3/P4 the IMU's INT2/INT1.
//!
//! Pins from xiaozhi-esp32 v2.6.0 `main/boards/waveshare/esp32-s3-touch-lcd-1.46` (config.h L14-57;
//! the `.cc`: the expander's P0 and P1 pulsed high, low, high, 300 ms apart, the SPD2010, the
//! simplex audio with the microphone in the right slot) and Waveshare's Arduino examples
//! (`LVGL_Arduino`: the touch at 0x53, the PWR key and latch, the battery divider).
//!
//! Guesses (README, known discrepancies): the latch is shown but does not cut the supply; the
//! NS8002 is always on; the volume potentiometer and the microSD card (SDMMC) are not modelled.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring, NO_PIN};
use chips::display::spd2010::SPD2010;
use chips::io_expander::tca9554::{Pca953x, Variant as ExpanderVariant};
use chips::io_expander::IoExpander;
use chips::motion::qmi8658::Qmi8658;
use chips::rtc::pcf85063a::Pcf85063a;
use chips::touch::spd2010::{self as touch, Spd2010Touch};
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_TOUCH_INT: u8 = 4;
pub const PIN_BACKLIGHT: u8 = 5;
pub const PIN_PWR_KEY: u8 = 6;
pub const PIN_LATCH: u8 = 7;
pub const PIN_BATTERY: u8 = 8;
pub const PIN_I2C_SCL: u8 = 10;
pub const PIN_I2C_SDA: u8 = 11;
pub const PIN_LCD_TE: u8 = 18;
pub const PIN_LCD_CS: u8 = 21;
pub const PIN_MIC_DATA: u8 = 39;
pub const PIN_LCD_PCLK: u8 = 40;
pub const PIN_LCD_D0: u8 = 46;
pub const PIN_SPK_DATA: u8 = 47;
/// TCA9554 pins
const EXIO_TOUCH_RESET: u8 = 0;
const EXIO_LCD_RESET: u8 = 1;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct Lcd146Wiring { io: Shared<Pca953x> }
impl Wiring for Lcd146Wiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let io = self.io.lock().unwrap();
        Rails { panel_reset: io.output(EXIO_LCD_RESET) == Some(false), touch_reset: io.output(EXIO_TOUCH_RESET) == Some(false),
                backlight: lines.average(PIN_BACKLIGHT, 0.0),
                outputs: vec![("power latch", (lines.driven(PIN_LATCH) == Some(true)) as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_BACKLIGHT | 1 << PIN_LATCH }
    fn load_ma(&self, r: &Rails) -> f64 { 100.0 + 80.0 * r.backlight }
}

pub fn board() -> Board {
    let (io, imu, rtc, tp) = (shared(Pca953x::new(ExpanderVariant::Tca9554)), shared(Qmi8658::new()), shared(Pcf85063a::new()), shared(Spd2010Touch::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x20, &io).chip(touch::ADDRESS, &tp).chip(0x6b, &imu).chip(0x51, &rtc);
    let lcd = SpiBus::new(PIN_LCD_PCLK, PIN_LCD_D0, None).panel(SPD2010, PIN_LCD_CS, NO_PIN).te(PIN_LCD_TE);
    Board::new(family().device("esp32-s3-touch-lcd-1.46"), Lcd146Wiring { io: io.clone() })
        .with_imu(&imu).with_rtc(&rtc).with_touch(&tp, Some(PIN_TOUCH_INT), 412, 412)
        .with_key("boot", PIN_BOOT).with_key("power", PIN_PWR_KEY)
        .with_battery_divider(PIN_BATTERY, 1.0 / 3.0)
        .with_audio_chip_in(PIN_MIC_DATA, &shared(chips::audio::msm261s4030h0r::new(true)))
        .with_audio_chip_out(PIN_SPK_DATA, &shared(chips::audio::pcm5101a::new()))
        .with_i2c(i2c).with_spi(lcd).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("esp32-s3-touch-lcd-1.46"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
