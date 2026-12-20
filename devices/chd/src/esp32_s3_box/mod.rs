//! CHD ESP32-S3-BOX (虫洞): an ESP32-S3-WROOM-1 (16 MB flash, 8 MB octal PSRAM) in a box, a 2.8"
//! 320 × 240 ST7789 (or, in the 3.5" edition, a 480 × 320 ST7796) on SPI with a capacitive touch
//! panel, and on one I2C bus an ES8311 codec with an amplifier, an ES7210 and the touch controller;
//! a camera port, BOOT, a battery; an ML307 modem in the 4G edition.
//!
//! | GPIO | wired to                         | GPIO | wired to                           |
//! | ---- | -------------------------------- | ---- | ---------------------------------- |
//! | 8, 18 | I2C SDA, SCL (ES8311 0x18, ES7210 0x40, FT5x06 0x38) | 46 | amplifier enable (high = on) |
//! | 2, 17, 45 | I2S MCLK, BCLK, LRCK        | 15, 16 | I2S data to the ES8311, from the ES7210 |
//! | 7, 6 | LCD SCLK, MOSI                   | 5, 4 | LCD CS, D/C                        |
//! | 47   | backlight (high = lit)           | 0    | BOOT key (low = pressed)           |
//! | 39, 14, 42, 41 | camera XCLK, PCLK, VSYNC, HREF | 12, 10, 9, 11, 13, 21, 38, 40 | camera D0..D7 |
//! | 48   | charging (low)                   | 44, 43 | ML307 RX, TX (4G edition)        |
//!
//! Pins from xiaozhi-esp32 v2.6.0 `main/boards/chd/chd-esp32s3-box` (config.h L11-134: the 2.8"
//! ST7789 not inverted, RGB, X and Y exchanged and X mirrored; the 3.5" ST7796 inverted, BGR, X
//! and Y exchanged; the `.cc` L336-810: the FT5x06 probed at 0x38, a GT911 at 0x5D the fallback).
//!
//! Guesses (README, known discrepancies): the camera's sensor is not named (esp32-camera detects
//! it), so the port is left empty; the amplifier is taken as an NS4150B-like enable; the touch
//! controller is the FT5x06 the image tries first; the ML307 has no model, so the 4G edition is not
//! modelled; the battery is not modelled.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring};
use chips::audio::es7210::Es7210;
use chips::audio::es8311::Es8311;
use chips::audio::ns4150b::Ns4150b;
use chips::display::st7789::ST7789;
use chips::display::st7796::ST7796;
use chips::display::PanelSpec;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_LCD_DC: u8 = 4;
pub const PIN_LCD_CS: u8 = 5;
pub const PIN_LCD_MOSI: u8 = 6;
pub const PIN_LCD_SCLK: u8 = 7;
pub const PIN_I2C_SDA: u8 = 8;
pub const PIN_I2S_OUT: u8 = 15;
pub const PIN_I2S_IN: u8 = 16;
pub const PIN_I2C_SCL: u8 = 18;
pub const PIN_PA: u8 = 46;
pub const PIN_BACKLIGHT: u8 = 47;
pub const PIN_CHARGING: u8 = 48;

/// The 2.8" glass: the ST7789's 240 × 320 mounted landscape, not IPS (xiaozhi exchanges X and Y
/// and mirrors X, inversion off).
pub const ST7789_CHD_2_8: PanelSpec = PanelSpec { ips: false, swap_xy: true, rows_reversed: true, ..ST7789.glass("ST7789-320x240-CHD", 240, 320, 0, 0) };
/// The 3.5" glass: the ST7796's 320 × 480 mounted landscape, IPS with a BGR filter (xiaozhi
/// exchanges X and Y, inverts, BGR).
pub const ST7796_CHD_3_5: PanelSpec = PanelSpec { name: "ST7796-480x320-CHD", ips: true, bgr_glass: true, swap_xy: true, ..ST7796 };

#[derive(Clone, Copy, PartialEq, Eq, Debug, emu_snap::Snap)]
pub enum Model { Lcd28, Lcd35 }
impl Model {
    fn id(self) -> &'static str { match self { Model::Lcd28 => "chd-esp32-s3-box", Model::Lcd35 => "chd-esp32-s3-box-lcd35" } }
    fn panel(self) -> (PanelSpec, u16, u16) { match self { Model::Lcd28 => (ST7789_CHD_2_8, 320, 240), Model::Lcd35 => (ST7796_CHD_3_5, 480, 320) } }
}

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct ChdWiring { pa: Shared<Ns4150b> }
impl Wiring for ChdWiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let pa = lines.driven(PIN_PA) == Some(true);
        self.pa.lock().unwrap().set_ctrl(pa);
        Rails { backlight: lines.average(PIN_BACKLIGHT, 0.0), outputs: vec![("speaker", pa as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_PA | 1 << PIN_BACKLIGHT }
    fn load_ma(&self, r: &Rails) -> f64 { 130.0 + 90.0 * r.backlight }
    /// Guess: on USB the charger says charging (low).
    fn inputs(&self, _: &Rails, _: Option<&PanelSpec>) -> Vec<(u8, bool)> { vec![(PIN_CHARGING, false)] }
}

fn build(model: Model) -> Board {
    let (codec, adc, pa, touch) = (shared(Es8311::new()), shared(Es7210::new()), shared(Ns4150b::new()), shared(chips::touch::ft5x06::new()));
    let (panel, w, h) = model.panel();
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x18, &codec).chip(0x40, &adc).chip(chips::touch::ft5x06::ADDRESS, &touch);
    let lcd = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(panel, PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device(model.id()), ChdWiring { pa: pa.clone() })
        .with_key("boot", PIN_BOOT).with_touch(&touch, None, w, h)
        // echo reference: xiaozhi's chd/chd-esp32s3-box/config.h sets AUDIO_INPUT_REFERENCE
        // (BoxAudioCodec takes the reference from TDM slot 1, the ES7210's MIC3); no schematic is
        // published: unverified
        .with_audio_in(PIN_I2S_IN, &adc).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &pa).with_audio_reference(PIN_I2S_IN, PIN_I2S_OUT, chips::audio::es7210::MIC3)
        .with_i2c(i2c).with_spi(lcd).ready()
}

pub fn devices() -> Vec<Device> {
    vec![Device { info: family().device(Model::Lcd28.id()), build: Box::new(|| build(Model::Lcd28)) }, Device { info: family().device(Model::Lcd35.id()), build: Box::new(|| build(Model::Lcd35)) }]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
