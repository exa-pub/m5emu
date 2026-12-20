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
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring};
use chips::audio::es7210::{self, Es7210};
use chips::audio::es8311::Es8311;
use chips::audio::ns4150b::Ns4150b;
use chips::camera::gc0308::Gc0308;
use chips::camera::ov5640::{self, Ov5640, Variant as CameraVariant};
use chips::storage::sdcard::SdCard;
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

/// v3 (ESP32-S3-1.28inch-AI-legs-Bat CAM): pins from Spotpear's xiaozhi 2.1.0 source
/// (`main/boards/sp-esp32-s3-1.28-cam{,-low}/config.h`, the same file for both SKUs; the archive
/// linked from the v3 wiki) and, for the microSD, the schematic (`ESP32S3-1.28inch-AI-CAM.pdf`
/// nets SD_CS GPIO 13, SD_CLK 17, SD_MOSI 18, SD_MISO 21): the slot's CD/DAT3, CLK, CMD and DAT0,
/// which Spotpear's build drives as a one-bit SD bus through SD host slot 2 (it routes CCLK to
/// GPIO 17, CCMD to 18 and CDATA0 to 21 in the GPIO matrix).
pub mod v3 {
    pub const BATTERY: u8 = 1;
    pub const LCD_MOSI: u8 = 2;
    pub const LCD_SCLK: u8 = 4;
    pub const LCD_CS: u8 = 5;
    pub const I2S_OUT: u8 = 8;
    pub const I2S_IN: u8 = 10;
    pub const SD_D3: u8 = 13;
    pub const I2C_SCL: u8 = 14;
    pub const I2C_SDA: u8 = 15;
    pub const SD_CLK: u8 = 17;
    pub const SD_CMD: u8 = 18;
    pub const SD_D0: u8 = 21;
    /// DAT1 and DAT2 are not wired: the slot works with one data line (or in SPI mode)
    pub const SD_PINS: board_kit::SdPins = board_kit::SdPins { clk: SD_CLK, cmd: SD_CMD, data: [SD_D0, board_kit::NC, board_kit::NC, SD_D3] };
    /// USB present, through a 20k / 30k divider from the USB rail (schematic)
    pub const USB_SENSE: u8 = 41;
    pub const BACKLIGHT: u8 = 42;
    pub const LCD_DC: u8 = 47;
}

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

#[derive(emu_snap::Snap)]
struct BallV3Wiring;
impl Wiring for BallV3Wiring {
    /// The backlight's NPN lights the panel with GPIO 42 low (`DISPLAY_BACKLIGHT_OUTPUT_INVERT`);
    /// the panel resets from an RC on its RST line, not a GPIO.
    fn rails(&self, lines: &Lines) -> Rails { Rails { backlight: 1.0 - lines.average(v3::BACKLIGHT, 1.0), ..Rails::default() } }
    fn watched_pins(&self) -> u64 { 1 << v3::BACKLIGHT }
    fn load_ma(&self, r: &Rails) -> f64 { 150.0 + 40.0 * r.backlight }
    /// Guess: on USB, so the USB sense divider reads high.
    fn inputs(&self, _: &Rails, _: Option<&PanelSpec>) -> Vec<(u8, bool)> { vec![(v3::USB_SENSE, true)] }
}

/// v3 with the OV5640 and both codecs (`full`), or the 0.3 MP SKU with the GC0308, whose build
/// uses the ES8311 alone.
fn build_v3(full: bool) -> Board {
    let id = if full { "spotpear-ball-v3" } else { "spotpear-ball-v3-low" };
    let (codec, amp) = (shared(Es8311::new()), shared(Ns4150b::new()));
    let spi = SpiBus::new(v3::LCD_SCLK, v3::LCD_MOSI, None).panel(GC9A01_BALL, v3::LCD_CS, v3::LCD_DC);
    let i2c = I2cBus::new(v3::I2C_SDA, v3::I2C_SCL).chip(0x18, &codec);
    let b = Board::new(family().device(id), BallV3Wiring).with_key("boot", PIN_BOOT).with_battery_divider(v3::BATTERY, 0.5)
        .with_audio_chip_out_then(v3::I2S_OUT, &codec, &amp);
    let b = if full {
        let (adc, cam) = (shared(Es7210::new()), shared(Ov5640::new(CameraVariant::Ov5640)));
        // echo reference: the ES8311's OUTP/OUTN into the ES7210's MIC3 through R36 / R74 (0 Ω,
        // schematic); the firmware sets AUDIO_INPUT_REFERENCE
        b.with_camera(&cam, None, None).with_audio_in(v3::I2S_IN, &adc).with_audio_reference(v3::I2S_IN, v3::I2S_OUT, es7210::MIC3)
            .with_i2c(i2c.chip(0x40, &adc).chip(ov5640::ADDRESS, &cam))
    } else {
        let cam = shared(Gc0308::new());
        b.with_camera(&cam, None, None).with_audio_chip_in(v3::I2S_IN, &codec).with_i2c(i2c.chip(0x21, &cam))
    };
    b.with_spi(spi).with_sd_card(v3::SD_PINS, Some(SdCard::formatted(64))).ready()
}
pub fn board_v3() -> Board { build_v3(true) }
pub fn board_v3_low() -> Board { build_v3(false) }

pub fn devices() -> Vec<Device> {
    vec![Device { info: family().device("spotpear-ball-v1"), build: Box::new(board) },
         Device { info: family().device("spotpear-ball-v3"), build: Box::new(board_v3) },
         Device { info: family().device("spotpear-ball-v3-low"), build: Box::new(board_v3_low) }]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
