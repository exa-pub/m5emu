//! Bread Compact (xiaozhi's breadboard kit) on a classic ESP32 dev board (4 MB flash): an INMP441
//! I2S microphone and a MAX98357A I2S amplifier on separate ports, a WS2812, BOOT, touch and ASR
//! keys, and a 0.96" 128 × 64 or 0.91" 128 × 32 SSD1306 OLED on I2C, or a 1.3" 240 × 240 ST7789
//! with seven pins (no chip select) on SPI.
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 4, 15 | OLED SDA, SCL (0x3C)         | 26, 25, 32 | microphone SCK, WS, data      |
//! | 15, 4 | LCD SCLK, MOSI (no CS)       | 14, 27, 33 | amplifier BCLK, LRCK, data    |
//! | 21, 18 | LCD D/C, reset              | 22   | LCD backlight (PWM, high = lit)     |
//! | 0, 5, 19 | BOOT, touch, ASR keys     | 2    | WS2812                              |
//! | 18   | lamp (OLED builds)            | 16, 17 | ML307 RX, TX (4G builds)          |
//!
//! Pins from xiaozhi-esp32 `main/boards/bread-compact-esp32/config.h` (its `config.json` builds
//! the 128 × 64 and the 128 × 32 SSD1306, mirrored in both axes) and
//! `bread-compact-esp32-lcd/config.h` (`CONFIG_LCD_ST7789_240X240_7PIN`: the backlight on GPIO 22,
//! no CS, SPI mode 2, RGB order, inverted); the parts from the research README.
//!
//! Not modelled: the lamp output and the 4G module. Guesses (in the README's discrepancies): the
//! touch key's chip pulls its output low while touched; the dev board's module (and so the
//! package) depends on the builder.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring, NO_PIN};
use chips::audio::{inmp441, max98357a, Src};
use chips::display::ssd1306::{Oled, SSD1306, SSD1306_128X32};
use chips::display::st7789::ST7789_240X240;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_LED: u8 = 2;
pub const PIN_TOUCH: u8 = 5;
pub const PIN_ASR: u8 = 19;
pub const PIN_MIC_DATA: u8 = 32;
pub const PIN_SPK_DATA: u8 = 33;
pub const PIN_LCD_RST: u8 = 18;
pub const PIN_BACKLIGHT: u8 = 22;

#[derive(Clone, Copy, PartialEq, Eq, Debug, emu_snap::Snap)]
pub enum Model { Oled64, Oled32, Lcd }
impl Model {
    fn id(self) -> &'static str { match self { Model::Oled64 => "bread-compact-esp32", Model::Oled32 => "bread-compact-esp32-128x32", Model::Lcd => "bread-compact-esp32-lcd" } }
}

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct BreadWiring(Model);
impl Wiring for BreadWiring {
    /// The LCD's backlight and reset are SoC pins; an OLED has neither.
    fn rails(&self, lines: &Lines) -> Rails {
        if self.0 == Model::Lcd {
            Rails { panel_reset: lines.driven(PIN_LCD_RST) == Some(false), backlight: lines.average(PIN_BACKLIGHT, 0.0), ..Rails::default() }
        } else { Rails { backlight: 1.0, ..Rails::default() } }
    }
    fn watched_pins(&self) -> u64 { if self.0 == Model::Lcd { 1 << PIN_LCD_RST | 1 << PIN_BACKLIGHT } else { 0 } }
    fn load_ma(&self, r: &Rails) -> f64 { 110.0 + 50.0 * r.backlight }
}

fn build(model: Model) -> Board {
    let b = Board::new(family().device(model.id()), BreadWiring(model))
        .with_key("boot", PIN_BOOT).with_key("touch", PIN_TOUCH).with_key("asr", PIN_ASR).with_strip("led", PIN_LED, 1)
        .with_audio_chip_out(PIN_SPK_DATA, &shared(max98357a::new(Src::Left)))
        .with_audio_chip_in(PIN_MIC_DATA, &shared(inmp441::new(false)));
    match model {
        Model::Lcd => b.with_spi(SpiBus::new(15, 4, None).panel(ST7789_240X240, NO_PIN, 21)).ready(),
        _ => {
            let oled = shared(Oled::new(if model == Model::Oled32 { SSD1306_128X32 } else { SSD1306 }));
            b.with_display(&oled).with_i2c(I2cBus::new(4, 15).chip(0x3c, &oled)).ready()
        }
    }
}

pub fn board_oled64() -> Board { build(Model::Oled64) }
pub fn board_oled32() -> Board { build(Model::Oled32) }
pub fn board_lcd() -> Board { build(Model::Lcd) }

pub fn devices() -> Vec<Device> {
    vec![Device { info: family().device(Model::Oled64.id()), build: board_oled64 }, Device { info: family().device(Model::Oled32.id()), build: board_oled32 },
         Device { info: family().device(Model::Lcd.id()), build: board_lcd }]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
