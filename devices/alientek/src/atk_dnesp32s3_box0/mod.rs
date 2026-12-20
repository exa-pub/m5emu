//! Alientek ATK-DNESP32S3-BOX0 (正点原子): a small ESP32-S3 box with a 1.54" 240 × 240 IPS ST7789 on
//! SPI, an ES8311 codec (no MCLK; its supply switched by GPIO 14) with an analog microphone, three
//! keys (the middle one, active high, also the power key), a power latch on GPIO 2 and a charger.
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 39, 40 | LCD SCLK, MOSI              | 11, 12 | I2C SDA, SCL (ES8311 0x18)        |
//! | 41, 38 | LCD CS, D/C (no reset)      | 5, 10 | I2S BCLK, LRCK (no MCLK)           |
//! | 42   | backlight (PWM, high = lit)   | 9, 6 | I2S data to and from the ES8311     |
//! | 0, 4, 3 | keys R (BOOT), M (high = pressed), L | 14 | codec supply (high = on)      |
//! | 2    | system power latch (high = on) | 47  | charge control                      |
//! | 48   | charger status (low = on USB) | 1    | battery (ADC)                       |
//!
//! Pins from xiaozhi-esp32 `main/boards/alientek/atk-dnesp32s3-box0/config.h` and
//! `atk_dnesp32s3_box0.cc` (the ST7789 in SPI mode 0, RGB order, inverted; the ES8311 without
//! MCLK; GPIO 14 and 2 driven high at start; GPIO 48 read as "on USB" when low; the middle key
//! a `Button` with `active_high`).
//!
//! Not modelled: the battery's ADC and the charge control. Guesses (in the README's
//! discrepancies): the board is taken to be on USB (GPIO 48 low), so the latch's release does not
//! switch it off; the amplifier (GPIO 21 is named for it in config.h but not driven) is taken as
//! always on.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring};
use chips::audio::es8311::Es8311;
use chips::display::st7789::ST7789_240X240;
use chips::display::PanelSpec;
use std::sync::OnceLock;

pub const PIN_KEY_R: u8 = 0;
pub const PIN_KEY_L: u8 = 3;
pub const PIN_KEY_M: u8 = 4;
pub const PIN_I2S_IN: u8 = 6;
pub const PIN_I2S_OUT: u8 = 9;
pub const PIN_I2C_SDA: u8 = 11;
pub const PIN_I2C_SCL: u8 = 12;
pub const PIN_CODEC_POWER: u8 = 14;
pub const PIN_LCD_DC: u8 = 38;
pub const PIN_LCD_SCLK: u8 = 39;
pub const PIN_LCD_MOSI: u8 = 40;
pub const PIN_LCD_CS: u8 = 41;
pub const PIN_BACKLIGHT: u8 = 42;
pub const PIN_CHRG: u8 = 48;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(Default, emu_snap::Snap)]
struct Box0Wiring { m_down: bool }
impl Wiring for Box0Wiring {
    /// GPIO 42 lights the panel; GPIO 14 supplies the codec.
    fn rails(&self, lines: &Lines) -> Rails {
        let codec = lines.driven(PIN_CODEC_POWER) == Some(true);
        Rails { backlight: lines.average(PIN_BACKLIGHT, 0.0), audio_in_power: codec, audio_out_power: codec, ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_BACKLIGHT | 1 << PIN_CODEC_POWER }
    fn load_ma(&self, r: &Rails) -> f64 { 100.0 + 60.0 * r.backlight }
    /// The middle key pulls GPIO 4 up while held; on USB the charger's status reads low.
    fn inputs(&self, _: &Rails, _: Option<&PanelSpec>) -> Vec<(u8, bool)> { vec![(PIN_KEY_M, self.m_down), (PIN_CHRG, false)] }
    fn key(&mut self, id: &str, down: bool) -> bool {
        if id != "m" { return false; }
        self.m_down = down;
        true
    }
}

pub fn board() -> Board {
    let codec = shared(Es8311::new());
    let spi = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(ST7789_240X240, PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device("atk-dnesp32s3-box0"), Box0Wiring::default())
        .with_key("r", PIN_KEY_R).with_key("l", PIN_KEY_L)
        .with_audio_chip_out(PIN_I2S_OUT, &codec).with_audio_chip_in(PIN_I2S_IN, &codec)
        .with_i2c(I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x18, &codec)).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("atk-dnesp32s3-box0"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }

    #[test]
    fn the_middle_key_is_active_high() {
        let mut w = Box0Wiring::default();
        assert_eq!(w.inputs(&Rails::default(), None)[0], (PIN_KEY_M, false));
        assert!(w.key("m", true));
        assert_eq!(w.inputs(&Rails::default(), None)[0], (PIN_KEY_M, true));
    }
}
