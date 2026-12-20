//! Movecall Moji (ESP32-S3): a round desk companion around an ESP32-S3-WROOM-1-N16R8 with a
//! 1.28" 240 × 240 GC9A01 on SPI, an ES8311 codec with an NS4150B amplifier (enabled by GPIO 9)
//! and an AP2718AT analog microphone, a WS2812 and the BOOT key.
//!
//! | GPIO | wired to                    | GPIO | wired to                            |
//! | ---- | --------------------------- | ---- | ----------------------------------- |
//! | 16, 17 | LCD SCLK, MOSI            | 5, 4 | I2C SDA, SCL (ES8311 0x18)          |
//! | 15, 7 | LCD CS, D/C                | 6, 14, 12 | I2S MCLK, BCLK, LRCK           |
//! | 18   | LCD reset                   | 11, 13 | I2S data to and from the ES8311   |
//! | 3    | backlight (PWM, high = lit) | 9    | NS4150B CTRL (high = on)            |
//! | 0    | BOOT key                    | 21   | WS2812                              |
//!
//! Pins from xiaozhi-esp32 `main/boards/movecall/moji-esp32s3/config.h`; the panel's set-up from
//! the board's `.cc` (GC9A01 in BGR order, inverted, mirrored in X, as Spotpear's 1.28" Box
//! with the same glass); the parts from the research README (the OSHWHub project's BOM).
//!
//! Guesses (in the README's discrepancies): the GC9A01 glass has its source lines reversed (what
//! xiaozhi's mirror in X implies).
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring};
use chips::audio::es8311::Es8311;
use chips::audio::ns4150b::Ns4150b;
use chips::display::gc9a01::GC9A01;
use chips::display::PanelSpec;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_BACKLIGHT: u8 = 3;
pub const PIN_I2C_SCL: u8 = 4;
pub const PIN_I2C_SDA: u8 = 5;
pub const PIN_LCD_DC: u8 = 7;
pub const PIN_PA: u8 = 9;
pub const PIN_I2S_OUT: u8 = 11;
pub const PIN_I2S_IN: u8 = 13;
pub const PIN_LCD_CS: u8 = 15;
pub const PIN_LCD_SCLK: u8 = 16;
pub const PIN_LCD_MOSI: u8 = 17;
pub const PIN_LCD_RST: u8 = 18;
pub const PIN_LED: u8 = 21;

/// The round glass, its source lines reversed: xiaozhi mirrors X for it.
pub const GC9A01_MOVECALL: PanelSpec = PanelSpec { name: "GC9A01-mirrored", cols_reversed: true, ..GC9A01 };

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct MojiWiring { amp: Shared<Ns4150b> }
impl Wiring for MojiWiring {
    /// GPIO 3 lights the panel, GPIO 18 resets it, GPIO 9 is the amplifier's CTRL.
    fn rails(&self, lines: &Lines) -> Rails {
        self.amp.lock().unwrap().set_ctrl(lines.driven(PIN_PA) == Some(true));
        Rails { panel_reset: lines.driven(PIN_LCD_RST) == Some(false), backlight: lines.average(PIN_BACKLIGHT, 0.0), ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_LCD_RST | 1 << PIN_BACKLIGHT | 1 << PIN_PA }
    fn load_ma(&self, r: &Rails) -> f64 { 100.0 + 60.0 * r.backlight }
}

pub fn board() -> Board {
    let (codec, amp) = (shared(Es8311::new()), shared(Ns4150b::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x18, &codec);
    let spi = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(GC9A01_MOVECALL, PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device("movecall-moji"), MojiWiring { amp: amp.clone() })
        .with_key("boot", PIN_BOOT).with_strip("led", PIN_LED, 1)
        .with_audio_chip_in(PIN_I2S_IN, &codec).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &amp)
        .with_i2c(i2c).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("movecall-moji"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
