//! LCEDA course example EDA-TV-Pro: a mini TV around an LCKFB-ESP32S3R8N8 plug-in board (8 MB
//! flash, 8 MB octal PSRAM) with a 1.3" 240 × 240 ST7789 on SPI (its CS tied low), an INMP441
//! microphone module and a MAX98357 amplifier module on separate I2S ports, a WS2812, BOOT and two
//! more keys.
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 12, 11 | LCD SCLK, MOSI              | 5, 4, 6 | microphone SCK, WS, data         |
//! | 47, 48 | LCD D/C, reset              | 15, 16, 7 | amplifier BCLK, LRCK, data     |
//! | 38   | backlight (PWM, high = lit)   | 0, 40, 21 | BOOT, touch key, ASR key        |
//! | 2    | WS2812                        |      |                                     |
//!
//! Pins from xiaozhi-esp32 `main/boards/lceda-course-examples/eda-tv-pro/config.h` (v2.6.0), the
//! panel's set-up from `eda-tv-pro.cc` (SPI mode 2, RGB order, inverted, no offsets), the parts
//! from the course's hardware page (see the README). The firmware uses only BOOT of the keys.
//!
//! Guesses (in the README's discrepancies): the microphone and amplifier modules answer and play
//! in the left slot, as xiaozhi configures them.
use board_kit::{shared, Board, Device, Family, Lines, Rails, SpiBus, Wiring, NO_PIN};
use chips::audio::{inmp441, max98357a, Src};
use chips::display::st7789::ST7789_240X240;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_LED: u8 = 2;
pub const PIN_MIC_DATA: u8 = 6;
pub const PIN_SPK_DATA: u8 = 7;
pub const PIN_LCD_MOSI: u8 = 11;
pub const PIN_LCD_SCLK: u8 = 12;
pub const PIN_ASR_KEY: u8 = 21;
pub const PIN_BACKLIGHT: u8 = 38;
pub const PIN_TOUCH_KEY: u8 = 40;
pub const PIN_LCD_DC: u8 = 47;
pub const PIN_LCD_RST: u8 = 48;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct TvWiring;
impl Wiring for TvWiring {
    /// GPIO 38 lights the panel, GPIO 48 resets it.
    fn rails(&self, lines: &Lines) -> Rails {
        Rails { panel_reset: lines.driven(PIN_LCD_RST) == Some(false), backlight: lines.average(PIN_BACKLIGHT, 0.0), ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_LCD_RST | 1 << PIN_BACKLIGHT }
    fn load_ma(&self, r: &Rails) -> f64 { 90.0 + 50.0 * r.backlight }
}

pub fn board() -> Board {
    Board::new(family().device("eda-tv-pro"), TvWiring)
        .with_key("boot", PIN_BOOT).with_key("touch", PIN_TOUCH_KEY).with_key("asr", PIN_ASR_KEY)
        .with_strip("led", PIN_LED, 1)
        .with_audio_chip_out(PIN_SPK_DATA, &shared(max98357a::new(Src::Left)))
        .with_audio_chip_in(PIN_MIC_DATA, &shared(inmp441::new(false)))
        // the panel's CS is tied low: it takes every transfer on its bus
        .with_spi(SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(ST7789_240X240, NO_PIN, PIN_LCD_DC))
        .ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("eda-tv-pro"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }

    #[test]
    fn the_panel_resets_from_its_pin() {
        assert_eq!(board().panel().unwrap().spec().name, "ST7789-240x240");
        let mut lines = Lines::default();
        lines.out_enable = 1 << PIN_LCD_RST;
        assert!(TvWiring.rails(&lines).panel_reset);
    }
}
