//! Kevin Yuying 3.13" LCD (鱼鹰科技, OSPTEK devkit-313): an ESP32-S3-WROOM-1-N16R8 (16 MB flash, 8 MB
//! octal PSRAM) behind a 3.13" 376 × 960 bar panel with a GC9503 on the SoC's RGB interface (set
//! up over 3-wire SPI), an ES8311 codec with an amplifier, BOOT and a power switch.
//!
//! | GPIO | wired to                         | GPIO | wired to                           |
//! | ---- | -------------------------------- | ---- | ---------------------------------- |
//! | 1, 2 | I2C SDA, SCL (ES8311 0x18)       | 45   | amplifier enable (high = on)       |
//! | 42, 41, 39 | I2S MCLK, BCLK, LRCK       | 38, 40 | I2S data to and from the ES8311  |
//! | 6, 5, 15, 7 | RGB HSYNC, VSYNC, DE, PCLK | 4   | backlight (high = lit)             |
//! | 47, 21, 14, 13, 12 | RGB B0..B4         | 11, 10, 9, 46, 3, 20 | RGB G0..G5          |
//! | 19, 8, 18, 17, 16 | RGB R0..R4          | 48, 17, 16 | panel set-up CS, SCL, SDA (3-wire) |
//! | 0    | BOOT key (low = pressed)         |      |                                    |
//!
//! Pins from xiaozhi-esp32 v2.6.0 `main/boards/kevin/yuying-313lcd` (config.h L9-32, `pin_config.h`,
//! the `.cc` L25-104: the GC9503 set up over 3-wire SPI on pins shared with R3 and R4, whose IO is
//! deleted afterwards, the 16 MHz RGB565 stream; `esp_lcd_gc9503.h` L82-139).
//!
//! Guesses (README, known discrepancies): the amplifier is taken as an NS4150B-like enable; the
//! controller is the GC9503 model with a 376 × 960 picture (the GC9503CV the OSPTEK docs name is
//! specified to 480 × 864); the battery is not modelled.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring, NO_PIN};
use chips::audio::es8311::Es8311;
use chips::audio::ns4150b::Ns4150b;
use chips::display::gc9503::GC9503;
use chips::display::PanelSpec;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_I2C_SDA: u8 = 1;
pub const PIN_I2C_SCL: u8 = 2;
pub const PIN_BACKLIGHT: u8 = 4;
pub const PIN_LCD_SDA: u8 = 16;
pub const PIN_LCD_SCL: u8 = 17;
pub const PIN_I2S_OUT: u8 = 38;
pub const PIN_I2S_IN: u8 = 40;
pub const PIN_PA: u8 = 45;
pub const PIN_LCD_CS: u8 = 48;

/// The 376 × 960 bar glass behind the GC9503, drawn by the RGB stream.
pub const GC9503_376X960: PanelSpec = PanelSpec { name: "GC9503-376x960", mem_width: 376, mem_height: 960, width: 376, height: 960, ..GC9503 };

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct Lcd313Wiring { pa: Shared<Ns4150b> }
impl Wiring for Lcd313Wiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let pa = lines.driven(PIN_PA) == Some(true);
        self.pa.lock().unwrap().set_ctrl(pa);
        Rails { backlight: lines.average(PIN_BACKLIGHT, 0.0), outputs: vec![("speaker", pa as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_PA | 1 << PIN_BACKLIGHT }
    fn load_ma(&self, r: &Rails) -> f64 { 150.0 + 150.0 * r.backlight }
}

pub fn board() -> Board {
    let (codec, pa) = (shared(Es8311::new()), shared(Ns4150b::new()));
    let spi = SpiBus::new(PIN_LCD_SCL, PIN_LCD_SDA, None).panel(GC9503_376X960, PIN_LCD_CS, NO_PIN);
    Board::new(family().device("kevin-yuying-313lcd"), Lcd313Wiring { pa: pa.clone() })
        .with_key("boot", PIN_BOOT)
        .with_audio_chip_in(PIN_I2S_IN, &codec).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &pa)
        .with_i2c(I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x18, &codec)).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("kevin-yuying-313lcd"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
