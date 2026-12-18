//! Spotpear "Ball" v1: a 1.28" round 240 × 240 GC9A01 IPS panel on an ESP32-S3 (N16R8) in a half
//! sphere, a breadboard-style xiaozhi build: an I2S microphone and an I2S amplifier on ports of
//! their own, BOOT. (v2 is Spotpear's ESP32-S3 AI driver board, emulated as
//! `sp-esp32-s3-1.28-box` in `esp32_s3_ai_driver_board`; v3 adds a camera and is not modelled.)
//!
//! | GPIO | wired to                         | GPIO | wired to                           |
//! | ---- | -------------------------------- | ---- | ---------------------------------- |
//! | 14, 17 | LCD SCLK, MOSI                 | 13, 10, 18 | LCD CS, D/C, reset (low)     |
//! | 3    | backlight (high = lit)           | 0    | BOOT key (low = pressed)           |
//! | 4, 5, 6 | microphone WS, SCK, data      | 16, 15, 7 | amplifier LRCK, BCLK, data    |
//!
//! Pins from RealDeco's `ball_v1_hw.yaml` (github.com/RealDeco/xiaozhi-esphome); the vendor image is
//! xiaozhi's `bread-compact-wifi` build with a GC9A01 (its config: mirrored in X, BGR, inverted,
//! the backlight not inverted).
//!
//! Guesses (README, known discrepancies): the microphone's and the amplifier's parts (generic I2S
//! parts).
use board_kit::{shared, Board, Device, Family, Lines, Rails, SpiBus, Wiring};
use chips::audio::i2s_amp::{I2sAmp, Variant as AmpVariant};
use chips::audio::i2s_mic::{I2sMic, Variant as MicVariant};
use chips::audio::Src;
use chips::display::gc9a01::GC9A01;
use chips::display::PanelSpec;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_BACKLIGHT: u8 = 3;
pub const PIN_MIC_DATA: u8 = 6;
pub const PIN_SPK_DATA: u8 = 7;
pub const PIN_LCD_DC: u8 = 10;
pub const PIN_LCD_CS: u8 = 13;
pub const PIN_LCD_SCLK: u8 = 14;
pub const PIN_LCD_MOSI: u8 = 17;
pub const PIN_LCD_RESET: u8 = 18;

/// The round glass, its sources the other way than the GC9A01's columns: the image mirrors X
/// (MADCTL 48h) for an upright picture, as on the driver board's 1.28" Box.
pub const GC9A01_BALL: PanelSpec = PanelSpec { name: "GC9A01-ball", cols_reversed: true, ..GC9A01 };

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct BallWiring;
impl Wiring for BallWiring {
    fn rails(&self, lines: &Lines) -> Rails {
        Rails { panel_reset: lines.driven(PIN_LCD_RESET) == Some(false), backlight: lines.average(PIN_BACKLIGHT, 0.0), ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_LCD_RESET | 1 << PIN_BACKLIGHT }
    fn load_ma(&self, r: &Rails) -> f64 { 100.0 + 40.0 * r.backlight }
}

pub fn board() -> Board {
    let spi = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(GC9A01_BALL, PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device("spotpear-ball-v1"), BallWiring)
        .with_key("boot", PIN_BOOT)
        .with_audio_chip_in(PIN_MIC_DATA, &shared(I2sMic::new(MicVariant::Generic, false)))
        .with_audio_chip_out(PIN_SPK_DATA, &shared(I2sAmp::new(AmpVariant::Generic, Src::Left)))
        .with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("spotpear-ball-v1"), build: board }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
