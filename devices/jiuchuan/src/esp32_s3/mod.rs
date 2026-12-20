//! Jiuchuan (九川智能) ESP32-S3: a xiaozhi smart speaker with a 240 × 296 GC9309NA on SPI, an
//! ES8311 codec with an amplifier enabled by GPIO 42, a WS2812, BOOT, power and two volume keys,
//! and a power latch on GPIO 5.
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 41, 40 | LCD SCLK, MOSI              | 1, 2 | I2C SDA, SCL (ES8311 0x18)          |
//! | 9, 39 | LCD CS, D/C (no reset line)  | 38, 14, 13 | I2S MCLK, BCLK, LRCK          |
//! | 46   | backlight (PWM, high = lit)   | 12, 11 | I2S data to and from the ES8311   |
//! | 0    | BOOT                          | 42   | amplifier enable (high = on)        |
//! | 3    | power key (high = pressed)    | 5    | power latch (held high)             |
//! | 6, 7 | volume up, down               | 4    | battery voltage, charge status      |
//! | 10   | WS2812                        |      |                                     |
//!
//! Pins and parts from xiaozhi-esp32 (commit 2aadcea) `main/boards/jiuchuan-s3/config.h` and
//! `jiuchuan_dev_board.cc` (the GC9309NA in SPI mode 3, BGR order, not inverted, no reset line; the
//! power key configured with a pull-down and `Button(PWR_BUTTON_GPIO, true)`, active high),
//! `power_controller.h` (GPIO 5 driven high through the RTC domain at start, low to switch off),
//! `power_manager.h` (GPIO 4 read as the charge status, high = charging, and as ADC1 channel 3).
//!
//! Not modelled: the battery's ADC, the TF card the board's later code reaches over SDMMC in 1-bit
//! mode on GPIO 47, 48, 21 (xiaozhi v2.6.0 does not use it). Guesses (in the README's
//! discrepancies): the board is taken to be on USB and charging (GPIO 4 high); the amplifier and
//! the microphone are not named.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring};
use chips::audio::es8311::Es8311;
use chips::display::gc9309na::GC9309NA;
use chips::display::PanelSpec;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_I2C_SDA: u8 = 1;
pub const PIN_I2C_SCL: u8 = 2;
pub const PIN_POWER_KEY: u8 = 3;
pub const PIN_CHARGING: u8 = 4;
pub const PIN_VOL_UP: u8 = 6;
pub const PIN_VOL_DOWN: u8 = 7;
pub const PIN_LCD_CS: u8 = 9;
pub const PIN_LED: u8 = 10;
pub const PIN_I2S_IN: u8 = 11;
pub const PIN_I2S_OUT: u8 = 12;
pub const PIN_LCD_DC: u8 = 39;
pub const PIN_LCD_MOSI: u8 = 40;
pub const PIN_LCD_SCLK: u8 = 41;
pub const PIN_PA: u8 = 42;
pub const PIN_BACKLIGHT: u8 = 46;

/// The glass: the GC9309NA's 240 × 296 RAM. The driver writes MADCTL 48h (MX, BGR) and ignores
/// the mirror and swap requests, so the picture is upright only when the glass's source lines run
/// the other way and its filter is BGR (inferred from the driver, not from a drawing).
pub const GC9309NA_JIUCHUAN: PanelSpec = PanelSpec { cols_reversed: true, bgr_glass: true, ..GC9309NA.glass("GC9309NA-240x296", 240, 296, 0, 0) };

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(Default, emu_snap::Snap)]
struct JiuchuanWiring { power_down: bool }
impl Wiring for JiuchuanWiring {
    /// GPIO 46 lights the panel, GPIO 42 enables the amplifier.
    fn rails(&self, lines: &Lines) -> Rails {
        Rails { backlight: lines.average(PIN_BACKLIGHT, 0.0), audio_out_power: lines.driven(PIN_PA) == Some(true), ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_BACKLIGHT | 1 << PIN_PA }
    fn load_ma(&self, r: &Rails) -> f64 { 110.0 + 60.0 * r.backlight }
    /// The power key pulls GPIO 3 up while held; guess: on USB the charge status reads high.
    fn inputs(&self, _: &Rails, _: Option<&PanelSpec>) -> Vec<(u8, bool)> { vec![(PIN_POWER_KEY, self.power_down), (PIN_CHARGING, true)] }
    fn key(&mut self, id: &str, down: bool) -> bool {
        if id != "power" { return false; }
        self.power_down = down;
        true
    }
}

pub fn board() -> Board {
    let codec = shared(Es8311::new());
    let spi = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(GC9309NA_JIUCHUAN, PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device("jiuchuan-s3"), JiuchuanWiring::default())
        .with_key("boot", PIN_BOOT).with_key("vol+", PIN_VOL_UP).with_key("vol-", PIN_VOL_DOWN).with_strip("led", PIN_LED, 1)
        .with_audio_chip_out(PIN_I2S_OUT, &codec).with_audio_chip_in(PIN_I2S_IN, &codec)
        .with_i2c(I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x18, &codec)).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("jiuchuan-s3"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }

    #[test]
    fn the_power_key_is_active_high() {
        let mut w = JiuchuanWiring::default();
        assert_eq!(w.inputs(&Rails::default(), None)[0], (PIN_POWER_KEY, false));
        assert!(w.key("power", true));
        assert_eq!(w.inputs(&Rails::default(), None)[0], (PIN_POWER_KEY, true));
    }
}
