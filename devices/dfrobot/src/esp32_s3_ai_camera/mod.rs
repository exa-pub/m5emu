//! DFRobot ESP32-S3 AI Camera Module (DFR1154): an ESP32-S3R8 (8 MB octal PSRAM) with 16 MB of
//! flash, a camera on the DVP port with its SCCB on an I2C bus of its own, a MAX98357 amplifier on
//! I2S, a PDM microphone, an LED and BOOT; no display.
//!
//! | GPIO | wired to                         | GPIO | wired to                           |
//! | ---- | -------------------------------- | ---- | ---------------------------------- |
//! | 8, 9 | SCCB SDA, SCL (OV3660 0x3C)      | 5    | camera XCLK                        |
//! | 16, 18, 21, 17, 14, 7, 6, 4 | camera D0..D7 | 1, 2, 15 | camera VSYNC, HREF, PCLK   |
//! | 45, 46, 42 | MAX98357 BCLK, LRCK, data  | 41   | MAX98357 GAIN (not driven)         |
//! | 38, 39 | PDM microphone CLK, data       | 3    | LED (high = lit)                   |
//! | 0    | BOOT key (low = pressed)         | 47   | IR LEDs                            |
//!
//! Pins from xiaozhi-esp32 v2.6.0 `main/boards/dfrobot/df-s3-ai-cam` (config.h L9-61; the `.cc`
//! L34-104: the simplex PDM audio, the LED, the camera with its flip and mirror set). The image is
//! built for an OV3660 only (`CONFIG_CAMERA_OV3660=y`; its strings hold no other sensor driver).
//!
//! Guesses (README, known discrepancies): the sensor is an OV3660 (DFRobot's pages name a GC2145
//! too, which this image would not detect); the LTR-308 light sensor and the IR LEDs, which the
//! image does not use, are not modelled.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Wiring};
use chips::audio::pdm_mic::{PdmMic, Variant as MicVariant};
use chips::audio::{max98357a, Src};
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_LED: u8 = 3;
pub const PIN_SCCB_SDA: u8 = 8;
pub const PIN_SCCB_SCL: u8 = 9;
pub const PIN_MIC_DATA: u8 = 39;
pub const PIN_SPK_DATA: u8 = 42;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct AiCamWiring;
impl Wiring for AiCamWiring {
    fn rails(&self, lines: &Lines) -> Rails { Rails { outputs: vec![("led", lines.average(PIN_LED, 0.0))], ..Rails::default() } }
    fn watched_pins(&self) -> u64 { 1 << PIN_LED }
    fn load_ma(&self, _: &Rails) -> f64 { 140.0 }
}

pub fn board() -> Board {
    let camera = shared(chips::camera::ov3660::new());
    Board::new(family().device("dfrobot-esp32-s3-ai-camera"), AiCamWiring)
        .with_key("boot", PIN_BOOT).with_camera(&camera, None, None)
        .with_audio_chip_in(PIN_MIC_DATA, &shared(PdmMic::new(MicVariant::Generic, false)))
        .with_audio_chip_out(PIN_SPK_DATA, &shared(max98357a::new(Src::Left)))
        .with_i2c(I2cBus::new(PIN_SCCB_SDA, PIN_SCCB_SCL).chip(0x3c, &camera)).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("dfrobot-esp32-s3-ai-camera"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
