//! Waveshare ESP32-S3-Touch-AMOLED-1.32: a round bare module on an ESP32-S3-PICO-1-N8R8 (8 MB
//! flash, 8 MB octal PSRAM) with a 1.32" 466 × 466 AMOLED with a CO5300 on quad SPI and a CST820
//! touch panel over it, an ES8311 codec with an NS4150B amplifier, a microphone, BOOT and PWR keys,
//! and a battery behind a power latch.
//!
//! | GPIO | wired to                         | GPIO | wired to                           |
//! | ---- | -------------------------------- | ---- | ---------------------------------- |
//! | 47, 48 | I2C SDA, SCL (ES8311 0x18, CST820 0x15) | 46 | NS4150B CTRL (high = on)     |
//! | 38, 39, 41 | I2S MCLK, BCLK, LRCK       | 42, 40 | I2S data to and from the ES8311  |
//! | 11, 10 | AMOLED SCLK, CS                | 12..15 | AMOLED QSPI data 0..3            |
//! | 8    | AMOLED reset (low)               | 0    | BOOT key (low = pressed)           |
//! | 17   | PWR key (low = pressed)          | 18   | power latch (high = keep running)  |
//! | 6, 7 | touch INT, RST (low = reset)     | 16   | codec enable (pulled up)           |
//! | 9    | AMOLED TE                        | 4    | battery voltage (ADC)              |
//!
//! Pins from xiaozhi-esp32 v2.6.0 `main/boards/waveshare/esp32-s3-touch-amoled-1.32` (config.h;
//! the `.cc`: the panel through the SH8601 driver with a column gap of 6 and turned half a turn in
//! MADCTL (`SetMIRROR_XY(0xC0)`), the latch driven high at start and low on a long PWR press, the
//! start waiting for the PWR key's line to read high), and Waveshare's wiki pin table and schematic
//! (touch INT 6 and RST 7, CODEC_EN 16 with a 10K pull-up, TE 9, the battery ADC 4). The factory
//! image turns its picture with MADCTL C0h as well.
//!
//! Guesses (README, known discrepancies): the glass is mounted half a turn (the firmware turns its
//! picture with MADCTL); the latch is shown but does not cut the supply; the battery voltage is not
//! modelled.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring, NO_PIN};
use chips::audio::es8311::Es8311;
use chips::audio::ns4150b::Ns4150b;
use chips::display::co5300::CO5300_466X466;
use chips::display::PanelSpec;
use chips::touch::cst816;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_LCD_RESET: u8 = 8;
pub const PIN_LCD_CS: u8 = 10;
pub const PIN_LCD_SCLK: u8 = 11;
pub const PIN_LCD_D0: u8 = 12;
pub const PIN_PWR_KEY: u8 = 17;
pub const PIN_LATCH: u8 = 18;
pub const PIN_TOUCH_INT: u8 = 6;
pub const PIN_TOUCH_RESET: u8 = 7;
pub const PIN_LCD_TE: u8 = 9;
pub const PIN_CODEC_EN: u8 = 16;
pub const PIN_I2S_IN: u8 = 40;
pub const PIN_I2S_OUT: u8 = 42;
pub const PIN_PA: u8 = 46;
pub const PIN_I2C_SDA: u8 = 47;
pub const PIN_I2C_SCL: u8 = 48;

/// The round glass, mounted half a turn from the CO5300's scan (the firmware rotates with MADCTL
/// C0h). Both images draw 6..471 × 0..465 under that MADCTL and fill the glass on the board, so
/// the controller is taken to scan 478 sources and 466 gates here (its mirrors turn the picture
/// within the glass): a guess, the CO5300's resolution setting is not in the sources.
pub const CO5300_132: PanelSpec = PanelSpec { name: "CO5300-466x466-1.32", upside_down: true, mem_width: 478, mem_height: 466, ..CO5300_466X466 };

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct Amoled132Wiring { pa: Shared<Ns4150b> }
impl Wiring for Amoled132Wiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let pa = lines.driven(PIN_PA) == Some(true);
        self.pa.lock().unwrap().set_ctrl(pa);
        // CODEC_EN has a pull-up: the codec runs unless the pin is driven low
        let codec = lines.driven(PIN_CODEC_EN) != Some(false);
        Rails { panel_reset: lines.driven(PIN_LCD_RESET) == Some(false), touch_reset: lines.driven(PIN_TOUCH_RESET) == Some(false), backlight: 1.0,
                audio_in_power: codec, audio_out_power: codec,
                outputs: vec![("speaker", pa as u8 as f64), ("power latch", (lines.driven(PIN_LATCH) == Some(true)) as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_PA | 1 << PIN_LCD_RESET | 1 << PIN_LATCH | 1 << PIN_TOUCH_RESET | 1 << PIN_CODEC_EN }
    fn load_ma(&self, _: &Rails) -> f64 { 130.0 }
}

pub fn board() -> Board {
    let (codec, pa, touch) = (shared(Es8311::new()), shared(Ns4150b::new()), shared(chips::touch::cst820::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(chips::audio::es8311::address(false), &codec).chip(cst816::ADDRESS, &touch);
    let lcd = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_D0, None).panel(CO5300_132, PIN_LCD_CS, NO_PIN).te(PIN_LCD_TE);
    Board::new(family().device("esp32-s3-touch-amoled-1.32"), Amoled132Wiring { pa: pa.clone() })
        .with_touch(&touch, Some(PIN_TOUCH_INT), 466, 466).with_key("boot", PIN_BOOT).with_key("power", PIN_PWR_KEY)
        .with_audio_chip_in(PIN_I2S_IN, &codec).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &pa)
        .with_i2c(i2c).with_spi(lcd).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("esp32-s3-touch-amoled-1.32"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
