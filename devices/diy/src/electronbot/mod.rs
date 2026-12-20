//! ElectronBot (稚晖君's open desk robot, the xiaozhi edition by txp666): an ESP32-S3 in an
//! EVE-like body with a 1.28" 240 × 240 GC9A01 as its face, an I2S microphone and an I2S
//! amplifier on separate ports, the BOOT key, six servos and a charger whose status reaches
//! GPIO 14.
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 11, 10 | LCD SCLK, MOSI              | 42, 40, 41 | microphone SCK, WS, data      |
//! | 12, 13 | LCD CS, D/C                 | 18, 8, 17 | amplifier BCLK, LRCK, data     |
//! | 9    | LCD reset                     | 0    | BOOT key                            |
//! | 46   | backlight (PWM, high = lit)   | 14   | charger status (low = charging)     |
//! | 5, 4, 7, 15 | servos right pitch, roll, left pitch, roll | 6, 16 | servos body, head |
//!
//! Pins and parts from xiaozhi-esp32 `main/boards/electron-bot/config.h`, `electron_bot.cc` (the
//! GC9A01 in BGR order, inverted, mirrored in Y) and `power_manager.h` (charging while GPIO 14 is
//! low; the battery on ADC1 channel 2).
//!
//! Not modelled: the servos (their PWM goes nowhere) and the battery's ADC. Guesses (in the
//! README's discrepancies): the board is taken to be on USB and charging (GPIO 14 low); the glass's
//! gate lines run as xiaozhi's mirror in Y implies; microphone and amplifier are unnamed parts in
//! the left slot.
use board_kit::{shared, Board, Device, Family, Lines, Rails, SpiBus, Wiring};
use chips::audio::i2s_amp::{I2sAmp, Variant as AmpVariant};
use chips::audio::i2s_mic::{I2sMic, Variant as MicVariant};
use chips::audio::Src;
use chips::display::gc9a01::GC9A01;
use chips::display::PanelSpec;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_LCD_RST: u8 = 9;
pub const PIN_LCD_MOSI: u8 = 10;
pub const PIN_LCD_SCLK: u8 = 11;
pub const PIN_LCD_CS: u8 = 12;
pub const PIN_LCD_DC: u8 = 13;
pub const PIN_CHARGING: u8 = 14;
pub const PIN_SPK_DATA: u8 = 17;
pub const PIN_MIC_DATA: u8 = 41;
pub const PIN_BACKLIGHT: u8 = 46;

/// The face: its gate lines bottom to top (xiaozhi mirrors Y for it).
pub const GC9A01_ELECTRONBOT: PanelSpec = PanelSpec { name: "GC9A01-flipped", rows_reversed: true, ..GC9A01 };

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct BotWiring;
impl Wiring for BotWiring {
    /// GPIO 46 lights the face, GPIO 9 resets it.
    fn rails(&self, lines: &Lines) -> Rails {
        Rails { panel_reset: lines.driven(PIN_LCD_RST) == Some(false), backlight: lines.average(PIN_BACKLIGHT, 0.0), ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_LCD_RST | 1 << PIN_BACKLIGHT }
    fn load_ma(&self, r: &Rails) -> f64 { 120.0 + 60.0 * r.backlight }
    /// Guess: on USB the charger's status output says charging (low).
    fn inputs(&self, _: &Rails, _: Option<&PanelSpec>) -> Vec<(u8, bool)> { vec![(PIN_CHARGING, false)] }
}

pub fn board() -> Board {
    let spi = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(GC9A01_ELECTRONBOT, PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device("electron-bot"), BotWiring)
        .with_key("boot", PIN_BOOT)
        .with_audio_chip_out(PIN_SPK_DATA, &shared(I2sAmp::new(AmpVariant::Generic, Src::Left)))
        .with_audio_chip_in(PIN_MIC_DATA, &shared(I2sMic::new(MicVariant::Generic, false)))
        .with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("electron-bot"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
