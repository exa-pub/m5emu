//! Movecall CuiCan (璀璨 AI 吊坠): a round pendant around an ESP32-S3-PICO-1-N8R8 with a 1.28"
//! 240 × 240 GC9A01 on SPI, an ES8311 codec with an AW8010 amplifier (enabled by GPIO 17) and an
//! AP2718AT analog microphone, a WS2812 and the BOOT key.
//!
//! | GPIO | wired to                    | GPIO | wired to                            |
//! | ---- | --------------------------- | ---- | ----------------------------------- |
//! | 12, 10 | LCD SCLK, MOSI            | 6, 7 | I2C SDA, SCL (ES8311 0x18)          |
//! | 13, 14 | LCD CS, D/C               | 45, 39, 41 | I2S MCLK, BCLK, LRCK          |
//! | 11   | LCD reset                   | 42, 40 | I2S data to and from the ES8311   |
//! | 16   | backlight (PWM, high = lit) | 17   | amplifier enable (high = on)        |
//! | 0    | BOOT key                    | 21   | WS2812                              |
//!
//! Pins from xiaozhi-esp32 `main/boards/movecall/cuican-esp32s3/config.h` and `config.json`
//! (8 MB flash); the panel's set-up from the board's `.cc` (GC9A01 in BGR order, inverted,
//! mirrored in X, as the Moji); the parts from the research README (the OSHWHub project's BOM).
//!
//! Guesses (in the README's discrepancies): the GC9A01 glass has its source lines reversed (what
//! xiaozhi's mirror in X implies); the AW8010 has no model and is taken as the speaker's supply.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring};
use chips::audio::es8311::Es8311;
use chips::display::gc9a01::GC9A01;
use chips::display::PanelSpec;
use std::sync::OnceLock;

/// The round glass, its source lines reversed: xiaozhi mirrors X for it (as on the Moji).
pub const GC9A01_MOVECALL: PanelSpec = PanelSpec { name: "GC9A01-mirrored", cols_reversed: true, ..GC9A01 };

pub const PIN_BOOT: u8 = 0;
pub const PIN_I2C_SDA: u8 = 6;
pub const PIN_I2C_SCL: u8 = 7;
pub const PIN_LCD_MOSI: u8 = 10;
pub const PIN_LCD_RST: u8 = 11;
pub const PIN_LCD_SCLK: u8 = 12;
pub const PIN_LCD_CS: u8 = 13;
pub const PIN_LCD_DC: u8 = 14;
pub const PIN_BACKLIGHT: u8 = 16;
pub const PIN_PA: u8 = 17;
pub const PIN_LED: u8 = 21;
pub const PIN_I2S_IN: u8 = 40;
pub const PIN_I2S_OUT: u8 = 42;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct CuicanWiring;
impl Wiring for CuicanWiring {
    /// GPIO 16 lights the panel, GPIO 11 resets it, GPIO 17 enables the amplifier.
    fn rails(&self, lines: &Lines) -> Rails {
        Rails { panel_reset: lines.driven(PIN_LCD_RST) == Some(false), backlight: lines.average(PIN_BACKLIGHT, 0.0),
                audio_out_power: lines.driven(PIN_PA) == Some(true), ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_LCD_RST | 1 << PIN_BACKLIGHT | 1 << PIN_PA }
    fn load_ma(&self, r: &Rails) -> f64 { 90.0 + 60.0 * r.backlight }
}

pub fn board() -> Board {
    let codec = shared(Es8311::new());
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x18, &codec);
    let spi = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(GC9A01_MOVECALL, PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device("movecall-cuican"), CuicanWiring)
        .with_key("boot", PIN_BOOT).with_strip("led", PIN_LED, 1)
        .with_audio_chip_out(PIN_I2S_OUT, &codec).with_audio_chip_in(PIN_I2S_IN, &codec)
        .with_i2c(i2c).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("movecall-cuican"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
