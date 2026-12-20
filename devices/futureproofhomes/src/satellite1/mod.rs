//! FutureProofHomes Satellite1: a Core board with an ESP32-S3 (16 MB flash, octal PSRAM) under a
//! HAT with an XMOS XU316 running FutureProofHomes' voice firmware, which the ESP32 controls over
//! SPI and which drives the I2S clocks; a PCM5122 line-out DAC and a TAS2780 speaker amplifier
//! behind it, an AHT20, an LTR-303ALS, a FUSB302B and a ring of 24 WS2812.
//!
//! | GPIO | wired to                        | GPIO | wired to                            |
//! | ---- | ------------------------------- | ---- | ----------------------------------- |
//! | 12, 11, 13 | SPI CLK, MOSI, MISO (XMOS) | 10  | XMOS SPI select                     |
//! | 4    | XMOS reset (high = held)        | 5, 6 | I2C SDA, SCL                        |
//! | 7, 8, 16 | I2S LRCK, BCLK, MCLK (from the XMOS) | 9, 15 | I2S data out, data in      |
//! | 21   | LED ring (24 WS2812)            | 0    | Action key                          |
//! | 45   | status LED                      | 1    | FUSB302B IRQ                        |
//!
//! Pins from Satellite1-ESPHome v0.2.2-beta.2 (`config/common/core_board.yaml`,
//! `satellite1.base.yaml`, `speaker.yaml`, `voice_assistant.yaml`, `led_ring.yaml`,
//! `hat_sensors.yaml`; I2C: PCM5122 0x4D, TAS2780 0x3F, AHT20 0x38, LTR-303 0x29). The Up and
//! Down keys and the mute switch are inputs of the XMOS, which reports them in its SPI status
//! frame (`buttons.yaml`, `satellite1.cpp`).
//!
//! The XMOS holds the firmware the image expects (v1.1.0, `xmos_fw_version`): with another
//! version the image erases and rewrites the XMOS's flash, which is not modelled. Not modelled:
//! the FUSB302B (it does not answer), the mmWave header, the XMOS's DSP (`chips::dsp::xu316`).
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring};
use chips::audio::pcm5122::Pcm5122;
use chips::audio::tas2780::Tas2780;
use chips::audio::{AudioChip, ChipOut};
use chips::dsp::xu316::{self, Xu316};
use chips::sensor::aht20::{Aht20, Variant as AhtVariant};
use chips::sensor::ltr_303als;
use std::sync::OnceLock;

pub const PIN_ACTION: u8 = 0;
pub const PIN_XMOS_RESET: u8 = 4;
pub const PIN_I2C_SDA: u8 = 5;
pub const PIN_I2C_SCL: u8 = 6;
pub const PIN_I2S_OUT: u8 = 9;
pub const PIN_SPI_CS: u8 = 10;
pub const PIN_SPI_MOSI: u8 = 11;
pub const PIN_SPI_CLK: u8 = 12;
pub const PIN_SPI_MISO: u8 = 13;
pub const PIN_I2S_IN: u8 = 15;
pub const PIN_LEDS: u8 = 21;
pub const PIN_STATUS_LED: u8 = 45;
/// The XMOS firmware the v0.2.2-beta.2 image embeds (`satellite1.base.yaml` xmos_fw_version
/// "v1.1.0", as memory_flasher `_version_to_bytes` encodes it).
pub const XMOS_VERSION: [u8; 5] = [1, 1, 0, 0, 0];

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct Sat1Wiring { xmos: Shared<Xu316>, muted: bool }
impl Wiring for Sat1Wiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let mut x = self.xmos.lock().unwrap();
        x.set_reset(lines.driven(PIN_XMOS_RESET) == Some(true));
        x.set_mic_muted(self.muted);
        Rails { backlight: 0.0, outputs: vec![("led", (lines.driven(PIN_STATUS_LED) == Some(true)) as u8 as f64), ("mute", self.muted as u8 as f64)],
                ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_XMOS_RESET | 1 << PIN_STATUS_LED }
    /// Up and Down reach the XMOS's port in A; the mute switch is a slide switch, each press of
    /// its key moving it.
    fn key(&mut self, id: &str, down: bool) -> bool {
        let mut x = self.xmos.lock().unwrap();
        match id {
            "up" => x.set_port_key(xu316::PORT_A_UP, down),
            "down" => x.set_port_key(xu316::PORT_A_DOWN, down),
            "mute" => { if down { self.muted = !self.muted; } x.set_mic_muted(self.muted); }
            _ => return false,
        }
        true
    }
}

pub fn board() -> Board {
    let xmos = shared(Xu316::with_spi_control(XMOS_VERSION));
    let (line_out, amp) = (shared(Pcm5122::new()), shared(Tas2780::new(7)));
    let (env, light) = (shared(Aht20::new(AhtVariant::Aht20)), shared(ltr_303als::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x4d, &line_out).chip(0x3f, &amp).chip(0x38, &env).chip(0x29, &light);
    let spi = SpiBus::new(PIN_SPI_CLK, PIN_SPI_MOSI, Some(PIN_SPI_MISO)).device(&xmos, PIN_SPI_CS, None);
    Board::new(family().device("satellite1"), Sat1Wiring { xmos: xmos.clone(), muted: false })
        .with_env(&env).with_light(&light)
        .with_key("action", PIN_ACTION).with_strip("ring", PIN_LEDS, 24)
        .with_audio_chip_in(PIN_I2S_IN, &xmos)
        .with_audio_out(PIN_I2S_OUT, &shared(ChipOut::new(xmos.clone()).then(amp)))
        .with_i2c(i2c).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("satellite1"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
