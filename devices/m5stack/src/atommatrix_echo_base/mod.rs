//! M5Stack ATOM Matrix on the Atomic Echo Base. The ATOM Matrix: an ESP32-PICO-D4 (4 MB flash, no
//! PSRAM) under a 5 × 5 matrix of WS2812C LEDs whose whole face is a key, an MPU6886 and an IR LED.
//! The Echo Base under it: an ES8311 codec, an NS4150B amplifier and a PI4IOE5V6408 expander.
//!
//! | GPIO | wired to                                | GPIO | wired to                     |
//! | ---- | --------------------------------------- | ---- | ---------------------------- |
//! | 25, 21 | I2C SDA, SCL (ES8311 0x18, PI4IOE5V6408 0x43, MPU6886 0x68) | 27 | the 25 WS2812C |
//! | 19, 33 | I2S LRCK, BCLK                         | 22, 23 | I2S data to and from the ES8311 |
//! | 39   | the face key (low = pressed)            | 12   | IR LED                       |
//!
//! Pins from xiaozhi-esp32 `main/boards/m5stack/atommatrix-echo-base` (config.h and
//! `atommatrix_echo_base.cc`: the expander's outputs un-mute the NS4150B, the 25 LEDs are a
//! circular strip on GPIO 27, the face key is the boot button) and M5Stack's ATOM Matrix pin
//! table (MPU6886 on SDA 25, SCL 21; IR on G12). The Echo Base as on the other Echo Base devices
//! (`atoms3_echo_base`): the expander's P0 drives the NS4150B's CTRL.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, Wiring};
use chips::audio::es8311::{self, Es8311};
use chips::audio::ns4150b::Ns4150b;
use chips::io_expander::pi4ioe5v6408::Pi4ioe5v6408;
use chips::io_expander::IoExpander;
use chips::motion::mpu6886::Mpu6886;
use std::sync::OnceLock;

pub const PIN_IR: u8 = 12;
pub const PIN_LRCK: u8 = 19;
pub const PIN_I2C_SCL: u8 = 21;
pub const PIN_I2S_OUT: u8 = 22;
pub const PIN_I2S_IN: u8 = 23;
pub const PIN_I2C_SDA: u8 = 25;
pub const PIN_LED: u8 = 27;
pub const PIN_KEY: u8 = 39;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct MatrixWiring { amp: Shared<Ns4150b>, io: Shared<Pi4ioe5v6408> }
impl Wiring for MatrixWiring {
    /// The expander's P0 drives the NS4150B's CTRL (pulled up while it is an input).
    fn rails(&self, lines: &Lines) -> Rails {
        let pa = self.io.lock().unwrap().output(0) != Some(false);
        self.amp.lock().unwrap().set_ctrl(pa);
        Rails { outputs: vec![("speaker", pa as u8 as f64), ("ir", lines.average(PIN_IR, 0.0))], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_IR }
}

pub fn board() -> Board {
    let imu = shared(Mpu6886::new());
    let (codec, amp, io) = (shared(Es8311::new()), shared(Ns4150b::new()), shared(Pi4ioe5v6408::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(es8311::address(false), &codec).chip(0x43, &io).chip(0x68, &imu);
    Board::new(family().device("atommatrix-echo-base"), MatrixWiring { amp: amp.clone(), io })
        .with_imu(&imu).with_key("key", PIN_KEY).with_strip("led", PIN_LED, 25)
        .with_audio_chip_in(PIN_I2S_IN, &codec).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &amp)
        .with_i2c(i2c).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("atommatrix-echo-base"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
