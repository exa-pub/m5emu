//! Seeed Studio XIAO ESP32-S3: an ESP32-S3R8 (8 MB octal PSRAM in the package) with 8 MB of flash,
//! a boot key on G0 and a user LED on G21 (lit while low). The Sense expansion board on its B2B
//! connector adds a DVP camera, a PDM microphone and a microSD slot on SPI. The camera was an
//! OV2640 on the first units, then an OV3660, now an OV5640 (Seeed wiki, "Getting started").
//!
//! Pins from the Seeed wiki's pin map and esp32-camera's `CAMERA_MODEL_XIAO_ESP32S3` (the wiki's
//! camera examples): XCLK 10, SIOD 40, SIOC 39, D7..D0 on 48, 11, 12, 14, 16, 18, 17, 15, VSYNC
//! 38, HREF 47, PCLK 13, no PWDN or reset line; the microphone's clock on 42 and data on 41; the
//! microSD's SCK 7, MISO 8, MOSI 9, CS 21 — the same pin as the LED, which therefore lights
//! while the card is selected.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring};
use chips::audio::msm261d4030h1cpm;
use chips::camera::ov2640::{self, Ov2640};
use chips::camera::ov3660;
use chips::camera::ov5640::{self, Ov5640, Variant as CameraVariant};
use chips::storage::sdcard::SdCard;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_SD_SCLK: u8 = 7;
pub const PIN_SD_MISO: u8 = 8;
pub const PIN_SD_MOSI: u8 = 9;
pub const PIN_LED: u8 = 21;
pub const PIN_SD_CS: u8 = 21;
pub const PIN_SIOC: u8 = 39;
pub const PIN_SIOD: u8 = 40;
pub const PIN_MIC_DATA: u8 = 41;

#[derive(Clone, Copy, PartialEq, Eq, Debug, emu_snap::Snap)]
pub enum Model { Plain, SenseOv2640, SenseOv3660, SenseOv5640 }

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

fn id(model: Model) -> &'static str {
    match model {
        Model::Plain => "xiao-esp32s3",
        Model::SenseOv2640 => "xiao-esp32s3-sense-ov2640",
        Model::SenseOv3660 => "xiao-esp32s3-sense-ov3660",
        Model::SenseOv5640 => "xiao-esp32s3-sense",
    }
}

#[derive(emu_snap::Snap)]
struct XiaoWiring;
impl Wiring for XiaoWiring {
    fn rails(&self, lines: &Lines) -> Rails {
        Rails { outputs: vec![("led", 1.0 - lines.average(PIN_LED, 1.0))], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_LED }
}

pub fn board(model: Model) -> Board {
    let b = Board::new(family().device(id(model)), XiaoWiring).with_key("boot", PIN_BOOT);
    if model == Model::Plain { return b.ready(); }
    let sd = SpiBus::new(PIN_SD_SCLK, PIN_SD_MOSI, Some(PIN_SD_MISO)).card(PIN_SD_CS, Some(SdCard::formatted(64)));
    let b = b.with_audio_chip_in(PIN_MIC_DATA, &shared(msm261d4030h1cpm::new(false))).with_spi(sd);
    let sccb = I2cBus::new(PIN_SIOD, PIN_SIOC);
    match model {
        Model::SenseOv2640 => { let cam = shared(Ov2640::new()); b.with_camera(&cam, None, None).with_i2c(sccb.chip(ov2640::ADDRESS, &cam)) }
        Model::SenseOv3660 => { let cam = shared(ov3660::new()); b.with_camera(&cam, None, None).with_i2c(sccb.chip(ov3660::ADDRESS, &cam)) }
        _ => { let cam = shared(Ov5640::new(CameraVariant::Ov5640)); b.with_camera(&cam, None, None).with_i2c(sccb.chip(ov5640::ADDRESS, &cam)) }
    }.ready()
}

pub fn devices() -> Vec<Device> {
    let dev = |model: Model, build: fn() -> Board| Device { info: family().device(id(model)), build: Box::new(build) };
    vec![
        dev(Model::SenseOv5640, || board(Model::SenseOv5640)),
        dev(Model::SenseOv3660, || board(Model::SenseOv3660)),
        dev(Model::SenseOv2640, || board(Model::SenseOv2640)),
        dev(Model::Plain, || board(Model::Plain)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use esp_soc::board::BoardModel;

    #[test]
    fn the_led_lights_while_g21_is_low() {
        let mut b = board(Model::SenseOv5640);
        b.gpio_output_at(0, &[(PIN_LED, false)], 1 << PIN_LED, 0);
        assert!(b.host_state().contains("\"led\":1.000"));
    }

    #[test]
    fn each_sense_board_has_its_sensor_on_the_sccb() {
        for (m, addr) in [(Model::SenseOv2640, 0x30), (Model::SenseOv3660, 0x3c), (Model::SenseOv5640, 0x3c)] {
            let mut b = board(m);
            assert!(b.i2c_devices().iter().any(|(_, a, _)| *a == addr), "{m:?}");
        }
        assert!(board(Model::Plain).i2c_devices().is_empty());
    }

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
