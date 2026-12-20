//! Otto Robot (txp666's xiaozhi edition): a biped robot on an ESP32-S3 module with a 240 × 240
//! ST7789 on SPI, an I2S microphone and an I2S amplifier, the BOOT key and servos, built on one
//! of two boards that the firmware tells apart at start: the plain board, and the CAM board with a
//! DVP camera whose SCCB pull-ups hold GPIO 15 and 16 high (OV2640, OV3660 or GC2145, probed).
//!
//! Plain board:
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 9, 10 | LCD SCLK, MOSI               | 5, 4, 6 | microphone SCK, WS, data         |
//! | 12, 46 | LCD CS, D/C                 | 15, 16, 7 | amplifier BCLK, LRCK, data     |
//! | 11   | LCD reset                     | 3    | backlight (PWM, high = lit)         |
//! | 21   | charger status (low = charging) | 39, 17, 38, 18, 8, 12 | servos         |
//!
//! CAM board:
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 48, 45 | LCD SCLK, MOSI (no CS)      | 42, 40 | I2S BCLK, WS (microphone and amplifier) |
//! | 47, 1 | LCD D/C, reset               | 41, 39 | I2S data in (microphone), out (amplifier) |
//! | 38   | backlight (PWM, high = lit)   | 15, 16 | camera SCCB SDA, SCL (pulled up)  |
//! | 3, 10 | camera XCLK, PCLK            | 17, 18 | camera VSYNC, HREF                |
//! | 12, 14, 21, 13, 11, 9, 46, 8 | camera D0..D7 | 43, 44, 5, 6, 4, 7 | servos      |
//!
//! Pins from xiaozhi-esp32 `main/boards/otto-robot/config.h` (the two `HardwareConfig`s) and
//! `otto_robot.cc` (`DetectHardwareVersion`: GPIO 15 and 16 read with pull-downs, both high means
//! the CAM board; the camera probed at 0x30, 0x3C, 0x21, 0x60; the ST7789 in SPI mode 3, RGB
//! order, inverted; `NoAudioCodecSimplex` on the plain board, `NoAudioCodecDuplex` on the CAM
//! board), `power_manager.h` (charging while the status pin is low).
//!
//! Not modelled: the servos (their PWM goes nowhere) and the battery. Guesses (in the README's
//! discrepancies): the CAM board's camera is taken to be a GC2145 (one of the three it is sold
//! with, the one xiaozhi probes by its own method); microphone and amplifier are unnamed parts in
//! the left slot; the plain board is taken to be on USB and charging.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring, NO_PIN};
use chips::audio::i2s_amp::{I2sAmp, Variant as AmpVariant};
use chips::audio::i2s_mic::{I2sMic, Variant as MicVariant};
use chips::audio::Src;
use chips::camera::gc2145::Gc2145;
use chips::display::st7789::ST7789_240X240;
use chips::display::PanelSpec;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;

#[derive(Clone, Copy, PartialEq, Eq, Debug, emu_snap::Snap)]
pub enum Model { Plain, Cam }
impl Model {
    fn id(self) -> &'static str { match self { Model::Plain => "otto-robot", Model::Cam => "otto-robot-cam" } }
    /// (SCLK, MOSI, CS, D/C, reset, backlight)
    fn lcd(self) -> (u8, u8, u8, u8, u8, u8) { match self { Model::Plain => (9, 10, 12, 46, 11, 3), Model::Cam => (48, 45, NO_PIN, 47, 1, 38) } }
    /// (microphone data, amplifier data)
    fn audio(self) -> (u8, u8) { match self { Model::Plain => (6, 7), Model::Cam => (41, 39) } }
}

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct OttoWiring(Model);
impl Wiring for OttoWiring {
    /// The backlight pin lights the panel, the reset pin resets it.
    fn rails(&self, lines: &Lines) -> Rails {
        let (_, _, _, _, rst, bl) = self.0.lcd();
        Rails { panel_reset: lines.driven(rst) == Some(false), backlight: lines.average(bl, 0.0), ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { let (_, _, _, _, rst, bl) = self.0.lcd(); 1 << rst | 1 << bl }
    fn load_ma(&self, r: &Rails) -> f64 { 120.0 + 60.0 * r.backlight }
    /// Guess: the plain board on USB, its charger's status output saying charging (low).
    fn inputs(&self, _: &Rails, _: Option<&PanelSpec>) -> Vec<(u8, bool)> { if self.0 == Model::Plain { vec![(21, false)] } else { Vec::new() } }
}

fn build(model: Model) -> Board {
    let (sclk, mosi, cs, dc, _, _) = model.lcd();
    let (mic, spk) = model.audio();
    let spi = SpiBus::new(sclk, mosi, None).panel(ST7789_240X240, cs, dc);
    let b = Board::new(family().device(model.id()), OttoWiring(model))
        .with_key("boot", PIN_BOOT)
        .with_audio_chip_out(spk, &shared(I2sAmp::new(AmpVariant::Generic, Src::Left)))
        .with_audio_chip_in(mic, &shared(I2sMic::new(MicVariant::Generic, false)))
        .with_spi(spi);
    match model {
        Model::Plain => b.ready(),
        Model::Cam => {
            let camera = shared(Gc2145::new());
            b.with_camera(&camera, None, None).with_pull(15, true).with_pull(16, true)
                .with_i2c(I2cBus::new(15, 16).chip(0x3c, &camera)).ready()
        }
    }
}

pub fn board_plain() -> Board { build(Model::Plain) }
pub fn board_cam() -> Board { build(Model::Cam) }

pub fn devices() -> Vec<Device> {
    vec![Device { info: family().device(Model::Plain.id()), build: Box::new(board_plain) }, Device { info: family().device(Model::Cam.id()), build: Box::new(board_cam) }]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
