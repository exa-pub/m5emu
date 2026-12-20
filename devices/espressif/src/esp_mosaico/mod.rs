//! Espressif ESP-Mosaico (CoreBoard V1.2): an ESP32-S31 with 16 MB flash and 16 MB PSRAM, a
//! 2.16" 480 × 480 AMOLED (CO5300) on QSPI, a CST9220 touch controller, an ES8311 codec with an
//! NS4150B amplifier and one microphone, a BMI270, a BQ27220 fuel gauge.
//!
//! | GPIO | wired to                          | GPIO | wired to                          |
//! | ---- | --------------------------------- | ---- | --------------------------------- |
//! | 56, 3 | I2C SDA, SCL (ES8311 0x19, CST9220 0x5A, BMI270 0x69, BQ27220 0x55) | 6 | touch INT |
//! | 42, 50 | panel QSPI SCLK, CS               | 36, 51, 35, 9 | panel QSPI D0-D3        |
//! | 44   | panel reset                       | 45   | NS4150B enable                    |
//! | 54, 37, 49 | I2S MCLK, BCLK, WS          | 52, 40 | I2S data to and from the ES8311 |
//! | 7    | AI key                            | 61   | BOOT key                          |
//! | 60   | VCC_PW (3.3 V rail, low = on)     | 57   | power off (open drain)            |
//!
//! Pins of V1.2 from xiaozhi-esp32's `main/boards/espressif/esp-mosaico/config.h`, which picks
//! them by the hardware version in the eFuse user data (`device.toml`); V1.0 swaps the panel's
//! clock and reset and has its I2C on GPIO 0/1.
//!
//! Not modelled: the BMM150 magnetometers of the magnetic module detection, the vibration motor,
//! the camera board, the power switch (SAM8108). Guesses: the glass shows the CO5300's scan as it
//! is (xiaozhi neither mirrors nor swaps), the CO5300 and touch are powered whatever VCC_PW does.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring, NO_PIN};
use chips::audio::es8311::Es8311;
use chips::audio::ns4150b::Ns4150b;
use chips::display::co5300::CO5300_480X480;
use chips::motion::bmi270::Bmi270;
use chips::power::bq27220::Bq27220;
use chips::power::Cell;
use chips::touch::cst9220::{self, Hynitron, Variant as TouchVariant};
use std::sync::OnceLock;

pub const PIN_I2C_SCL: u8 = 3;
pub const PIN_TOUCH_INT: u8 = 6;
pub const PIN_AI_KEY: u8 = 7;
pub const PIN_LCD_D0: u8 = 36;
pub const PIN_I2S_IN: u8 = 40;
pub const PIN_LCD_SCLK: u8 = 42;
pub const PIN_LCD_RESET: u8 = 44;
pub const PIN_PA: u8 = 45;
pub const PIN_LCD_CS: u8 = 50;
pub const PIN_I2S_OUT: u8 = 52;
pub const PIN_I2C_SDA: u8 = 56;
pub const PIN_BOOT: u8 = 61;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct MosaicoWiring { pa: Shared<Ns4150b> }
impl Wiring for MosaicoWiring {
    /// GPIO 44 resets the panel; GPIO 45 is the NS4150B's CTRL.
    fn rails(&self, lines: &Lines) -> Rails {
        let pa = lines.driven(PIN_PA) == Some(true);
        self.pa.lock().unwrap().set_ctrl(pa);
        // an AMOLED makes its own light: the brightness is its WRDISBV register
        Rails { panel_reset: lines.driven(PIN_LCD_RESET) == Some(false), backlight: 1.0, outputs: vec![("speaker", pa as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_PA | 1 << PIN_LCD_RESET }
    fn load_ma(&self, _: &Rails) -> f64 { 150.0 }
}

pub fn board() -> Board {
    let (codec, pa, imu) = (shared(Es8311::new()), shared(Ns4150b::new()), shared(Bmi270::new()));
    let gauge = shared(Bq27220::new(Cell::new(65.0, 0.8)));
    let touch = shared(Hynitron::new(TouchVariant::Cst9220, 480, 480));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x19, &codec).chip(cst9220::ADDRESS, &touch).chip(0x69, &imu).chip(0x55, &gauge);
    let lcd = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_D0, None).panel(CO5300_480X480, PIN_LCD_CS, NO_PIN);
    Board::new(family().device("esp-mosaico"), MosaicoWiring { pa: pa.clone() })
        .with_pmic(&gauge).with_imu(&imu).with_touch(&touch, Some(PIN_TOUCH_INT), 480, 480)
        .with_key("ai", PIN_AI_KEY).with_key("boot", PIN_BOOT)
        .with_audio_chip_in(PIN_I2S_IN, &codec).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &pa)
        .with_i2c(i2c).with_spi(lcd).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("esp-mosaico"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
