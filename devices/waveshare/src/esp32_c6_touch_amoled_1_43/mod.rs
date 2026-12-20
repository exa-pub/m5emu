//! Waveshare ESP32-C6-Touch-AMOLED-1.43: an ESP32-C6 with 16 MB of flash on a round board (in a
//! round case in the -B kit), a 1.43" 466 × 466 AMOLED with a CO5300 on quad SPI (its glass 6
//! columns into the RAM) and an FT6146 touch panel over it, a microSD slot on the panel's bus, and
//! on one I2C bus a TCA9554 expander, an ES8311 codec with an NS4150B amplifier, an ES7210 with
//! two microphones, a PCF85063A clock and a QMI8658 IMU; BOOT and PWR keys and a battery latch.
//!
//! | GPIO | wired to                         | GPIO | wired to                           |
//! | ---- | -------------------------------- | ---- | ---------------------------------- |
//! | 18, 8 | I2C SDA, SCL (TCA9554 0x20, ES8311 0x18, ES7210 0x40, FT6146 0x38, PCF85063A 0x51, QMI8658 0x6B) | 3 | AMOLED reset (low) |
//! | 11, 10 | AMOLED SCLK, CS (and the card's SCLK) | 4..7 | AMOLED QSPI data 0..3 (D0, D1 the card's MOSI, MISO) |
//! | 15   | microSD CS                       | 0    | battery voltage (ADC)              |
//! | 19, 21, 22 | I2S MCLK, BCLK, LRCK       | 23, 20 | I2S data to the ES8311, from the ES7210 |
//! | 9    | BOOT key (low = pressed)         | 2    | PWR key (low = pressed)            |
//!
//! TCA9554 (0x20): EXIO0 the touch panel's INT, EXIO1 the clock's INT, EXIO2 the AMOLED's enable,
//! EXIO3 its TE, EXIO4/5 the IMU's INT1/INT2, EXIO6 the battery latch (high = keep running), EXIO7
//! the NS4150B's CTRL (high = on).
//!
//! Pins from Waveshare's wiki (docs.waveshare.com/ESP32-C6-Touch-AMOLED-1.43, the pin table),
//! its factory sources (`waveshareteam/ESP32-C6-Touch-AMOLED-1.43` `11_FactoryProgram`:
//! `user_config.h` L28, L45-51 for the addresses, `button_bsp.c` for the PWR key, `user_app.cpp`
//! L244-245 setting EXIO0, EXIO6 and EXIO7 high, `main.cpp` L77-78 the column gap of 6) and
//! xiaozhi-esp32 v2.6.0 `main/boards/waveshare/esp32-c6-touch-amoled-1.43` (config.h; the `.cc`:
//! EXIO6 and EXIO7 high, `set_gap(6, 0)`).
//!
//! Guesses (README, known discrepancies): EXIO2 (the AMOLED's enable) is never driven by either
//! image, so it is taken to be pulled up; the touch panel's INT reaches the SoC only through the
//! expander and is not modelled; the latch is shown but does not cut the supply.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring, NO_PIN};
use chips::audio::es7210::Es7210;
use chips::audio::es8311::Es8311;
use chips::audio::ns4150b::Ns4150b;
use chips::display::co5300::CO5300_466X466;
use chips::io_expander::tca9554::{Pca953x, Variant as ExpanderVariant};
use chips::io_expander::IoExpander;
use chips::motion::qmi8658::Qmi8658;
use chips::rtc::pcf85063a::Pcf85063a;
use chips::storage::sdcard::SdCard;
use std::sync::OnceLock;

pub const PIN_PWR_KEY: u8 = 2;
pub const PIN_LCD_RESET: u8 = 3;
pub const PIN_LCD_D0: u8 = 4;
pub const PIN_LCD_D1: u8 = 5;
pub const PIN_I2C_SCL: u8 = 8;
pub const PIN_BOOT: u8 = 9;
pub const PIN_LCD_CS: u8 = 10;
pub const PIN_LCD_SCLK: u8 = 11;
pub const PIN_SD_CS: u8 = 15;
pub const PIN_I2C_SDA: u8 = 18;
pub const PIN_I2S_IN: u8 = 20;
pub const PIN_I2S_OUT: u8 = 23;
/// TCA9554 pins
const EXIO_LCD_EN: u8 = 2;
const EXIO_LATCH: u8 = 6;
const EXIO_PA: u8 = 7;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct C6Amoled143Wiring { io: Shared<Pca953x>, pa: Shared<Ns4150b> }
impl Wiring for C6Amoled143Wiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let io = self.io.lock().unwrap();
        let pa = io.output(EXIO_PA) == Some(true);
        self.pa.lock().unwrap().set_ctrl(pa);
        Rails { panel_power: io.output(EXIO_LCD_EN) != Some(false), card_power: true,
                panel_reset: lines.driven(PIN_LCD_RESET) == Some(false),
                // an AMOLED makes its own light: the brightness is its WRDISBV register
                backlight: 1.0,
                outputs: vec![("speaker", pa as u8 as f64), ("power latch", (io.output(EXIO_LATCH) == Some(true)) as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_LCD_RESET }
    fn load_ma(&self, _: &Rails) -> f64 { 120.0 }
}

pub fn board() -> Board {
    let (io, imu, rtc) = (shared(Pca953x::new(ExpanderVariant::Tca9554)), shared(Qmi8658::new()), shared(Pcf85063a::new()));
    let (codec, adc, pa) = (shared(Es8311::new()), shared(Es7210::new()), shared(Ns4150b::new()));
    let touch = shared(chips::touch::ft6146::new());
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x20, &io).chip(0x6b, &imu).chip(0x51, &rtc)
        .chip(chips::audio::es8311::address(false), &codec).chip(0x40, &adc).chip(chips::touch::ft6146::ADDRESS, &touch);
    let lcd = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_D0, Some(PIN_LCD_D1)).panel(CO5300_466X466, PIN_LCD_CS, NO_PIN)
        .card(PIN_SD_CS, Some(SdCard::formatted(64)));
    Board::new(family().device("esp32-c6-touch-amoled-1.43"), C6Amoled143Wiring { io: io.clone(), pa: pa.clone() })
        .with_imu(&imu).with_rtc(&rtc).with_touch(&touch, None, 466, 466)
        .with_key("boot", PIN_BOOT).with_key("power", PIN_PWR_KEY)
        // echo reference: the ES8311's OUTP into ADC_MIC3_P through the AEC divider (2.2k, 470 nF,
        // 10k/20k, 220 nF), ESP32-C6-Touch-AMOLED-1.43 Rev1.3 schematic, block "AEC"
        .with_audio_in(PIN_I2S_IN, &adc).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &pa).with_audio_reference(PIN_I2S_IN, PIN_I2S_OUT, chips::audio::es7210::MIC3)
        .with_i2c(i2c).with_spi(lcd).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("esp32-c6-touch-amoled-1.43"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
