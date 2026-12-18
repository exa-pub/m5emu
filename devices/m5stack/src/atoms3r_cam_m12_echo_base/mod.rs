//! M5Stack AtomS3R-CAM and AtomS3R-M12 on the Atomic Echo Base. The controllers: an
//! ESP32-S3-PICO-1-N8R8 (8 MB flash, 8 MB octal PSRAM) with a camera instead of the AtomS3R's
//! screen — a GC0308 on the AtomS3R-CAM, an OV3660 behind an M12 lens on the AtomS3R-M12 — a
//! BMI270 and an IR LED. The Echo Base under it: an ES8311 codec, an NS4150B amplifier and a
//! PI4IOE5V6408 expander on the Grove I2C, as on the other Echo Base devices.
//!
//! | GPIO | wired to                         | GPIO | wired to                           |
//! | ---- | -------------------------------- | ---- | ---------------------------------- |
//! | 12, 9 | camera SCCB SDA, SCL (and the CAM's BMI270, 0x68) | 21 | camera XCLK (20 MHz) |
//! | 45, 0 | the M12's BMI270 (0x68): SDA, SCL |    |                                    |
//! | 10, 14, 40 | camera VSYNC, HREF, PCLK  | 3, 42, 46, 48, 4, 17, 11, 13 | camera D0..D7 |
//! | 18   | camera power (low = on)          | 41   | BOOT key (xiaozhi's button)         |
//! | 38, 39 | Echo Base I2C SDA, SCL (ES8311 0x18, PI4IOE5V6408 0x43) | 47 | IR LED   |
//! | 6, 8 | I2S LRCK, BCLK                   | 5, 7 | I2S data to and from the ES8311     |
//!
//! Pins from xiaozhi-esp32 `main/boards/m5stack/atoms3r-cam-m12-echo-base` (config.h and
//! `atoms3r_cam_m12_echo_base.cc`: the expander's P0 un-mutes the NS4150B, GPIO 18 is driven low
//! to power the camera, the GC0308 and the OV3660 told apart by their product ID) and the
//! AtomS3R-CAM main board schematic (`main_board_schematic.pdf`, as the README summarises it;
//! camera enable GPIO 18 low also lights an LED).
//!
//! The M12's BMI270 is on an I2C bus of its own, SDA 45 and SCL 0 (M5Stack's ESPHome example for
//! it, `esphome-yaml` 2026.3.0 `examples/camera/atoms3r-m12-example.yaml`: `i2c` `BMi270`).
//!
//! Guesses (README, known discrepancies): the AtomS3R-CAM's BMI270 shares the camera's SCCB
//! lines, as on its schematic as read; the BMM150 behind the BMI270's auxiliary bus and the
//! PMS150G helper MCU are not modelled.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, Wiring};
use chips::audio::es8311::{self, Es8311};
use chips::audio::ns4150b::Ns4150b;
use chips::camera::gc0308::{self, Gc0308};
use chips::camera::ov3660;
use chips::io_expander::pi4ioe5v6408::Pi4ioe5v6408;
use chips::io_expander::IoExpander;
use chips::motion::bmi270::Bmi270;
use std::sync::OnceLock;

pub const PIN_I2S_OUT: u8 = 5;
pub const PIN_I2S_IN: u8 = 7;
pub const PIN_SIOC: u8 = 9;
pub const PIN_SIOD: u8 = 12;
pub const PIN_CAM_POWER: u8 = 18;
pub const PIN_I2C_SDA: u8 = 38;
pub const PIN_I2C_SCL: u8 = 39;
/// the M12's IMU bus
pub const PIN_IMU_SDA: u8 = 45;
pub const PIN_IMU_SCL: u8 = 0;
pub const PIN_KEY: u8 = 41;
pub const PIN_IR: u8 = 47;

/// Which controller sits on the base.
#[derive(Clone, Copy, PartialEq, Eq, Debug, emu_snap::Snap)]
pub enum Model { Cam, M12 }
impl Model {
    fn id(self) -> &'static str { match self { Model::Cam => "atoms3r-cam-echo-base", Model::M12 => "atoms3r-m12-echo-base" } }
}

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct CamWiring { amp: Shared<Ns4150b>, io: Shared<Pi4ioe5v6408> }
impl Wiring for CamWiring {
    /// The expander's P0 drives the NS4150B's CTRL (pulled up while it is an input).
    fn rails(&self, lines: &Lines) -> Rails {
        let pa = self.io.lock().unwrap().output(0) != Some(false);
        self.amp.lock().unwrap().set_ctrl(pa);
        Rails { outputs: vec![("speaker", pa as u8 as f64), ("camera", (lines.driven(PIN_CAM_POWER) == Some(false)) as u8 as f64), ("ir", lines.average(PIN_IR, 0.0))],
                ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_CAM_POWER | 1 << PIN_IR }
}

pub fn board(model: Model) -> Board {
    let imu = shared(Bmi270::new());
    let (codec, amp, io) = (shared(Es8311::new()), shared(Ns4150b::new()), shared(Pi4ioe5v6408::new()));
    let base = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(es8311::address(false), &codec).chip(0x43, &io);
    let sccb = I2cBus::new(PIN_SIOD, PIN_SIOC);
    let b = Board::new(family().device(model.id()), CamWiring { amp: amp.clone(), io })
        .with_imu(&imu).with_key("key", PIN_KEY)
        .with_audio_chip_in(PIN_I2S_IN, &codec).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &amp)
        .with_i2c(base);
    // GPIO 18 high cuts the camera's supply: the sensor is powered down
    match model {
        Model::Cam => { let cam = shared(Gc0308::new()); b.with_camera(&cam, Some(PIN_CAM_POWER), None).with_i2c(sccb.chip(gc0308::ADDRESS, &cam).chip(0x68, &imu)) }
        Model::M12 => {
            let cam = shared(ov3660::new());
            b.with_camera(&cam, Some(PIN_CAM_POWER), None).with_i2c(sccb.chip(ov3660::ADDRESS, &cam)).with_i2c(I2cBus::new(PIN_IMU_SDA, PIN_IMU_SCL).chip(0x68, &imu))
        }
    }.ready()
}

pub fn devices() -> Vec<Device> {
    vec![Device { info: family().device(Model::Cam.id()), build: || board(Model::Cam) },
         Device { info: family().device(Model::M12.id()), build: || board(Model::M12) }]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
