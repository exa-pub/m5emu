//! Waveshare ESP32-C6-Touch-AMOLED-1.32: a round bare module on an ESP32-C6 with 16 MB of flash, a
//! 1.32" 466 × 466 AMOLED with a CO5300 on quad SPI and a CST820 touch panel over it, an ES8311
//! codec with an NS4150B amplifier, a microphone, BOOT and PWR keys, and a battery behind a power
//! latch.
//!
//! | GPIO | wired to                         | GPIO | wired to                           |
//! | ---- | -------------------------------- | ---- | ---------------------------------- |
//! | 8, 7 | I2C SDA, SCL (ES8311 0x18, CST820 0x15) | 23 | NS4150B CTRL (high = on)       |
//! | 15, 3, 5 | I2S MCLK, BCLK, LRCK         | 6, 4 | I2S data to and from the ES8311    |
//! | 18, 22 | AMOLED SCLK, CS                | 19, 20, 10, 11 | AMOLED QSPI data 0..3    |
//! | 21   | AMOLED reset (low)               | 9    | BOOT key (low = pressed)           |
//! | 1    | PWR key (low = pressed)          | 2    | power latch (high = keep running)  |
//! | 0    | battery voltage (ADC, × 3)       |      |                                    |
//!
//! Pins from Waveshare's ESP-IDF BSP (`waveshare/esp32_c6_touch_amoled_1_32` 2.0.0, header L35-56:
//! the touch panel's INT and RST not connected) and xiaozhi-esp32 v2.6.0
//! `main/boards/waveshare/esp32-c6-touch-amoled-1.32` (config.h; the `.cc`: the column gap of 6,
//! MADCTL C0h, the latch driven high and the start waiting for the PWR key's line to read high),
//! Waveshare's schematic (NS4150B CTRL on GPIO23 with a pull-down).
//!
//! Guesses (README, known discrepancies): the glass is mounted half a turn from the CO5300's scan
//! and the controller scans 478 × 466, as on the ESP32-S3 sibling; the latch is shown but does not
//! cut the supply; the battery voltage is not modelled.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring, NO_PIN};
use chips::audio::es8311::Es8311;
use chips::audio::ns4150b::Ns4150b;
use chips::display::co5300::CO5300_466X466;
use chips::display::PanelSpec;
use chips::touch::cst816;
use std::sync::OnceLock;

pub const PIN_PWR_KEY: u8 = 1;
pub const PIN_LATCH: u8 = 2;
pub const PIN_I2S_IN: u8 = 4;
pub const PIN_I2S_OUT: u8 = 6;
pub const PIN_I2C_SCL: u8 = 7;
pub const PIN_I2C_SDA: u8 = 8;
pub const PIN_BOOT: u8 = 9;
pub const PIN_LCD_SCLK: u8 = 18;
pub const PIN_LCD_D0: u8 = 19;
pub const PIN_LCD_RESET: u8 = 21;
pub const PIN_LCD_CS: u8 = 22;
pub const PIN_PA: u8 = 23;

/// The round glass, mounted half a turn from the CO5300's scan (xiaozhi turns its picture with
/// MADCTL C0h); the controller is taken to scan 478 sources and 466 gates so that the mirrors turn
/// the picture within the glass, as on the ESP32-S3-Touch-AMOLED-1.32 (a guess).
pub const CO5300_C6_132: PanelSpec = PanelSpec { name: "CO5300-466x466-C6-1.32", upside_down: true, mem_width: 478, mem_height: 466, ..CO5300_466X466 };

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct C6Amoled132Wiring { pa: Shared<Ns4150b> }
impl Wiring for C6Amoled132Wiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let pa = lines.driven(PIN_PA) == Some(true);
        self.pa.lock().unwrap().set_ctrl(pa);
        Rails { panel_reset: lines.driven(PIN_LCD_RESET) == Some(false), backlight: 1.0,
                outputs: vec![("speaker", pa as u8 as f64), ("power latch", (lines.driven(PIN_LATCH) == Some(true)) as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_PA | 1 << PIN_LCD_RESET | 1 << PIN_LATCH }
    fn load_ma(&self, _: &Rails) -> f64 { 110.0 }
}

pub fn board() -> Board {
    let (codec, pa, touch) = (shared(Es8311::new()), shared(Ns4150b::new()), shared(chips::touch::cst820::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(chips::audio::es8311::address(false), &codec).chip(cst816::ADDRESS, &touch);
    let lcd = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_D0, None).panel(CO5300_C6_132, PIN_LCD_CS, NO_PIN);
    Board::new(family().device("esp32-c6-touch-amoled-1.32"), C6Amoled132Wiring { pa: pa.clone() })
        .with_touch(&touch, None, 466, 466).with_key("boot", PIN_BOOT).with_key("power", PIN_PWR_KEY)
        .with_audio_chip_in(PIN_I2S_IN, &codec).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &pa)
        .with_i2c(i2c).with_spi(lcd).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("esp32-c6-touch-amoled-1.32"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
