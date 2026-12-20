//! Du ChatX Wi-Fi (嘟嘟开发板): an ESP32-S3 with a 128 × 160 TFT on SPI that xiaozhi drives with
//! its ST7789 driver at offsets (2, 1), an I2S microphone and an I2S amplifier on separate ports,
//! a WS2812, the BOOT key, a charger whose status reaches GPIO 6 and a power latch on GPIO 1.
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 17, 18 | LCD SCLK, MOSI              | 38, 39, 7 | microphone SCK, WS, data       |
//! | 16, 8 | LCD CS, D/C                  | 42, 2, 40 | amplifier BCLK, LRCK, data     |
//! | 20   | LCD reset                     | 0    | BOOT key                            |
//! | 9    | backlight (PWM, high = lit)   | 48   | WS2812                              |
//! | 6    | charger status (high = charging) | 1 | power latch (high = hold on)      |
//!
//! Pins from xiaozhi-esp32 `main/boards/du-chatx/config.h` and `du-chatx-wifi.cc` (the panel in
//! SPI mode 0, RGB order, not inverted, mirrored in both axes; `PowerManager` on GPIO 6, the
//! battery on ADC1 channel 5; GPIO 1 held high through the RTC domain until shutdown).
//!
//! Guesses (in the README's discrepancies): the panel's controller is taken to be an ST7735S
//! (132 × 162 of RAM: the offsets (2, 1) are those of the ST7735S 128 × 160 glasses; the ST7789
//! driver's commands are common to both), mounted half a turn round (xiaozhi mirrors both axes);
//! the board is taken to be on USB and charging (GPIO 6 high), so the latch does not switch it
//! off; microphone and amplifier are unnamed parts in the left slot.
use board_kit::{shared, Board, Device, Family, Lines, Rails, SpiBus, Wiring};
use chips::audio::i2s_amp::{I2sAmp, Variant as AmpVariant};
use chips::audio::i2s_mic::{I2sMic, Variant as MicVariant};
use chips::audio::Src;
use chips::display::PanelSpec;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_CHARGING: u8 = 6;
pub const PIN_MIC_DATA: u8 = 7;
pub const PIN_LCD_DC: u8 = 8;
pub const PIN_BACKLIGHT: u8 = 9;
pub const PIN_LCD_CS: u8 = 16;
pub const PIN_LCD_SCLK: u8 = 17;
pub const PIN_LCD_MOSI: u8 = 18;
pub const PIN_LCD_RST: u8 = 20;
pub const PIN_SPK_DATA: u8 = 40;
pub const PIN_LED: u8 = 48;

/// Guess: an ST7735S (RAM 132 × 162) behind a 128 × 160 glass at (2, 1), turned half round.
pub const ST7735S_128X160: PanelSpec = PanelSpec { upside_down: true, ..PanelSpec::dcs("ST7735S", 132, 162, [0x7c, 0x89, 0xf0]).glass("ST7735S-128x160", 128, 160, 2, 1) };

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct ChatXWiring;
impl Wiring for ChatXWiring {
    /// GPIO 9 lights the panel, GPIO 20 resets it.
    fn rails(&self, lines: &Lines) -> Rails {
        Rails { panel_reset: lines.driven(PIN_LCD_RST) == Some(false), backlight: lines.average(PIN_BACKLIGHT, 0.0), ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_LCD_RST | 1 << PIN_BACKLIGHT }
    fn load_ma(&self, r: &Rails) -> f64 { 90.0 + 40.0 * r.backlight }
    /// Guess: on USB the charger's status output says charging.
    fn inputs(&self, _: &Rails, _: Option<&PanelSpec>) -> Vec<(u8, bool)> { vec![(PIN_CHARGING, true)] }
}

pub fn board() -> Board {
    let spi = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(ST7735S_128X160, PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device("du-chatx"), ChatXWiring)
        .with_key("boot", PIN_BOOT).with_strip("led", PIN_LED, 1)
        .with_audio_chip_out(PIN_SPK_DATA, &shared(I2sAmp::new(AmpVariant::Generic, Src::Left)))
        .with_audio_chip_in(PIN_MIC_DATA, &shared(I2sMic::new(MicVariant::Generic, false)))
        .with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("du-chatx"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
