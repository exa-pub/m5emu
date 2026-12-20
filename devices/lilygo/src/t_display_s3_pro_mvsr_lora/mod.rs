//! LILYGO T-Display-S3-Pro MVSR LoRa: an ESP32-S3R8 with 16 MB flash, a 2.33" 222 × 480 ST7796U
//! IPS panel on SPI shared with a microSD slot (and the LR1121 LoRa radio), a CST226SE touch
//! panel, an SY6970 charger, a PCF85063A clock and an LTR-553 light sensor on I2C, a MAX98357A
//! amplifier, an MP34DT05-A PDM microphone, a vibration motor, BOOT and two keys.
//!
//! | GPIO | wired to                          | GPIO | wired to                          |
//! | ---- | --------------------------------- | ---- | --------------------------------- |
//! | 18, 17, 8 | SPI SCLK, MOSI, MISO         | 5, 6 | I2C SDA, SCL                      |
//! | 39, 9, 47 | LCD CS, D/C, reset           | 21   | interrupts (touch, SY6970, RTC)   |
//! | 48   | backlight (PWM, high = lit)       | 13   | touch reset                       |
//! | 14   | microSD CS                        | 7    | LR1121 CS (not modelled)          |
//! | 4, 15, 11 | MAX98357A BCLK, LRCLK, data  | 41   | MAX98357A enable (high = on)      |
//! | 1, 2 | microphone clock, data            | 3    | microphone enable (low = on)      |
//! | 45   | vibration motor (PWM)             | 0, 12, 16 | BOOT and the two keys        |
//!
//! Pins from xiaozhi-esp32 `main/boards/lilygo/t-display-s3-pro-mvsrlora/pin_config.h` (its
//! audio enables in `tdisplays3promvsrlora_audio_codec.cc`: the microphone's driven low to
//! listen, the amplifier's high to play); the keys and the LTR-553 from LilyGO's T-Display-S3-Pro
//! README. I2C: CST226SE 0x5A, SY6970 0x6A, PCF85063A 0x51, LTR-553 0x23.
//!
//! Not modelled (in the README's discrepancies): the LR1121 radio, the ICM-20948 at 0x28 of the
//! LilyGO tables (no model), the RT9080 regulator enable on GPIO 42.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring};
use chips::audio::{max98357a, mp34dt05_a, Src};
use chips::display::st7796::ST7796_222X480;
use chips::display::PanelSpec;
use chips::power::sy6970::{Sy6970, Variant as ChargerVariant};
use chips::rtc::pcf85063a::Pcf85063a;
use chips::sensor::ltr553::{Ltr553, Variant as LightVariant};
use chips::storage::sdcard::SdCard;
use chips::touch::cst226se;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_MIC_DATA: u8 = 2;
pub const PIN_MIC_EN: u8 = 3;
pub const PIN_I2C_SDA: u8 = 5;
pub const PIN_I2C_SCL: u8 = 6;
pub const PIN_MISO: u8 = 8;
pub const PIN_LCD_DC: u8 = 9;
pub const PIN_AMP_DATA: u8 = 11;
pub const PIN_KEY1: u8 = 12;
pub const PIN_TOUCH_RST: u8 = 13;
pub const PIN_SD_CS: u8 = 14;
pub const PIN_KEY2: u8 = 16;
pub const PIN_MOSI: u8 = 17;
pub const PIN_SCLK: u8 = 18;
pub const PIN_INT: u8 = 21;
pub const PIN_LCD_CS: u8 = 39;
pub const PIN_AMP_EN: u8 = 41;
pub const PIN_MOTOR: u8 = 45;
pub const PIN_LCD_RST: u8 = 47;
pub const PIN_BACKLIGHT: u8 = 48;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct ProWiring;
impl Wiring for ProWiring {
    /// The SY6970 supplies the board (the board kit asks it); the panel and touch resets, the
    /// backlight, the audio enables and the motor are SoC pins.
    fn rails(&self, lines: &Lines) -> Rails {
        Rails { panel_reset: lines.driven(PIN_LCD_RST) == Some(false), touch_reset: lines.driven(PIN_TOUCH_RST) == Some(false),
                backlight: lines.average(PIN_BACKLIGHT, 0.0),
                audio_in_power: lines.driven(PIN_MIC_EN) == Some(false), audio_out_power: lines.driven(PIN_AMP_EN) == Some(true),
                outputs: vec![("vibration", lines.average(PIN_MOTOR, 0.0))], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_LCD_RST | 1 << PIN_TOUCH_RST | 1 << PIN_BACKLIGHT | 1 << PIN_MIC_EN | 1 << PIN_AMP_EN | 1 << PIN_MOTOR }
    fn load_ma(&self, r: &Rails) -> f64 { 120.0 + 90.0 * r.backlight }
}

pub fn board_with(panel: PanelSpec) -> Board {
    let (pmic, rtc, light) = (shared(Sy6970::new(ChargerVariant::Sy6970)), shared(Pcf85063a::new()), shared(Ltr553::new(LightVariant::Ltr553)));
    let touch = shared(cst226se::new(222, 480));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x5a, &touch).chip(0x6a, &pmic).chip(0x51, &rtc).chip(0x23, &light);
    let spi = SpiBus::new(PIN_SCLK, PIN_MOSI, Some(PIN_MISO)).panel(panel, PIN_LCD_CS, PIN_LCD_DC).card(PIN_SD_CS, Some(SdCard::formatted(64)));
    Board::new(family().device("t-display-s3-pro-mvsrlora"), ProWiring)
        .with_pmic(&pmic).with_rtc(&rtc).with_light(&light).with_touch(&touch, Some(PIN_INT), 222, 480)
        .with_key("boot", PIN_BOOT).with_key("key1", PIN_KEY1).with_key("key2", PIN_KEY2)
        .with_audio_chip_out(PIN_AMP_DATA, &shared(max98357a::new(Src::Mix)))
        .with_audio_chip_in(PIN_MIC_DATA, &shared(mp34dt05_a::new(false)))
        .with_i2c(i2c).with_spi(spi).ready()
}

/// The board's glass shows the sources mirrored: LilyGO's factory test (Arduino_GFX, B6h with
/// SS set, MADCTL.MX clear) and xiaozhi (esp_lcd, SS clear, MX set) draw the same picture, and
/// both are upright only on a glass whose first column is the controller's last source.
pub const ST7796U_PRO: PanelSpec = PanelSpec { cols_reversed: true, ..ST7796_222X480 };

pub fn board() -> Board { board_with(ST7796U_PRO) }

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("t-display-s3-pro-mvsrlora"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }

    #[test]
    fn the_audio_enables_have_opposite_senses() {
        let mut lines = Lines::default();
        lines.out_enable = 1 << PIN_MIC_EN | 1 << PIN_AMP_EN;
        let r = ProWiring.rails(&lines);
        assert!(r.audio_in_power && !r.audio_out_power);
        lines.out_level = 1 << PIN_MIC_EN | 1 << PIN_AMP_EN;
        let r = ProWiring.rails(&lines);
        assert!(!r.audio_in_power && r.audio_out_power);
    }
}
