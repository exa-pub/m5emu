//! MagiClick C3: the ESP32-C3 build of MakerM0's keycap-shaped MagiClick — a 128 × 128 panel under
//! the key cap, an ES8311 codec with a speaker amplifier on its PA line, a microphone, a WS2812 and
//! the key. Two revisions: the C3 with an NV3023 panel, the C3 V2 with a GC9107 (and the panel's
//! SPI data and clock lines swapped).
//!
//! | GPIO | wired to                       | GPIO | wired to                            |
//! | ---- | ------------------------------ | ---- | ----------------------------------- |
//! | 3, 4 | I2C SDA, SCL (ES8311 0x18)     | 5    | I2S MCLK                            |
//! | 8, 6 | I2S LRCK, BCLK                 | 10, 7 | I2S data to and from the ES8311    |
//! | 11   | the amplifier's enable (PA)    | 2    | the key (low = pressed)             |
//! | 0    | WS2812                         | 1    | battery voltage                     |
//! | 12, 13 | C3: LCD MOSI, SCLK; V2: SCLK, MOSI | 20, 21 | LCD CS, D/C (no reset line) |
//! | 9    | backlight (PWM, low = lit)     |      |                                     |
//!
//! Pins from xiaozhi-esp32 `main/boards/magiclick/c3/config.h` and `c3-v2/config.h` (the
//! `DISPLAY_SDA_PIN`/`SCL_PIN` swapped between them; the C3 mirrors Y, the V2 does not; neither
//! inverts) and their `.cc` (the NV3023 through `esp_lcd_nv3023`, the GC9107 through the GC9A01
//! driver with a GC9107 init table; the codec probed at 0x18).
//!
//! The C3's NV3023 is the 0.85" glass of the MagiClick 2.4 (xiaozhi mirrors Y and sets BGR on
//! both), the V2's GC9107 the 2.5A's.
//!
//! Guesses (README, known discrepancies): no schematic or vendor page of a C3 MagiClick exists, so
//! the amplifier is taken as switched by the PA line with no part of its own, the battery's divider
//! is not modelled, and the flash size is xiaozhi's 16 MB partition table's.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring};
use chips::audio::es8311::{self, Es8311};
use chips::display::gc9107::GC9107;
use chips::display::nv3023::NV3023;
use chips::display::PanelSpec;
use std::sync::OnceLock;

pub const PIN_LED: u8 = 0;
pub const PIN_KEY: u8 = 2;
pub const PIN_I2C_SDA: u8 = 3;
pub const PIN_I2C_SCL: u8 = 4;
pub const PIN_I2S_IN: u8 = 7;
pub const PIN_BACKLIGHT: u8 = 9;
pub const PIN_I2S_OUT: u8 = 10;
pub const PIN_PA: u8 = 11;
pub const PIN_LCD_CS: u8 = 20;
pub const PIN_LCD_DC: u8 = 21;

/// The 0.85" glass: gate lines bottom to top, a BGR filter (xiaozhi sets MY and BGR).
pub const NV3023_MAGICLICK: PanelSpec = PanelSpec { name: "NV3023-0.85", rows_reversed: true, bgr_glass: true, ..NV3023 };
/// The 2.5A's glass: 128 × 128 at the top of the GC9107's 128 × 160 RAM (xiaozhi's zero offsets).
pub const GC9107_MAGICLICK: PanelSpec = GC9107.glass("GC9107-128x128-0.85", 128, 128, 0, 0);

#[derive(Clone, Copy, PartialEq, Eq, Debug, emu_snap::Snap)]
pub enum Rev { C3, V2 }
impl Rev {
    fn id(self) -> &'static str { match self { Rev::C3 => "magiclick-c3", Rev::V2 => "magiclick-c3-v2" } }
    fn panel(self) -> PanelSpec { match self { Rev::C3 => NV3023_MAGICLICK, Rev::V2 => GC9107_MAGICLICK } }
    /// (SCLK, MOSI)
    fn lcd_pins(self) -> (u8, u8) { match self { Rev::C3 => (13, 12), Rev::V2 => (12, 13) } }
}

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct C3Wiring;
impl Wiring for C3Wiring {
    /// GPIO 9 lights the panel while low; GPIO 11 enables the speaker.
    fn rails(&self, lines: &Lines) -> Rails {
        let pa = lines.driven(PIN_PA) == Some(true);
        Rails { backlight: 1.0 - lines.average(PIN_BACKLIGHT, 1.0), audio_out_power: pa, outputs: vec![("speaker", pa as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_BACKLIGHT | 1 << PIN_PA }
    fn load_ma(&self, r: &Rails) -> f64 { 70.0 + 40.0 * r.backlight }
}

fn build(rev: Rev) -> Board {
    let codec = shared(Es8311::new());
    let (sclk, mosi) = rev.lcd_pins();
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(es8311::address(false), &codec);
    let spi = SpiBus::new(sclk, mosi, None).panel(rev.panel(), PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device(rev.id()), C3Wiring)
        .with_key("key", PIN_KEY).with_strip("led", PIN_LED, 1)
        .with_audio_chip_out(PIN_I2S_OUT, &codec).with_audio_chip_in(PIN_I2S_IN, &codec)
        .with_i2c(i2c).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> {
    vec![Device { info: family().device(Rev::C3.id()), build: Box::new(|| build(Rev::C3)) }, Device { info: family().device(Rev::V2.id()), build: Box::new(|| build(Rev::V2)) }]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
