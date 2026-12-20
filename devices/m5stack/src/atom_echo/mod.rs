//! M5Stack ATOM Echo (renamed Atom Voice): an ESP32-PICO-D4 (4 MB flash, no PSRAM), an NS4168
//! I2S amplifier with a speaker, an SPM1423 PDM microphone, an SK6812 LED, the top key and an IR
//! LED; no display.
//!
//! Pins from ESPHome's `m5stack-atom-echo.yaml` (pinned in the README) and the product page's
//! block diagram: I2S LRCK 33 (also the PDM microphone's clock), BCLK 19, data out 22 to the
//! NS4168, PDM data in on 23; the key on GPIO39 (low = pressed, external pull-up); the SK6812 on
//! GPIO27; the IR LED on GPIO12. The NS4168's CTRL is not on a pin: it plays whenever it is
//! clocked (guess, as the playback drivers set nothing up for it).
use board_kit::{shared, Board, Device, Family, Lines, Rails, Wiring};
use chips::audio::{ns4168, spm1423, Src};
use std::sync::OnceLock;

pub const PIN_IR: u8 = 12;
pub const PIN_I2S_OUT: u8 = 22;
pub const PIN_MIC: u8 = 23;
pub const PIN_LED: u8 = 27;
pub const PIN_KEY: u8 = 39;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct EchoWiring;
impl Wiring for EchoWiring {
    fn rails(&self, lines: &Lines) -> Rails { Rails { outputs: vec![("ir", lines.average(PIN_IR, 0.0))], ..Rails::default() } }
    fn watched_pins(&self) -> u64 { 1 << PIN_IR }
}

pub fn board() -> Board {
    Board::new(family().device("atom-echo"), EchoWiring)
        .with_key("key", PIN_KEY).with_strip("led", PIN_LED, 1)
        .with_audio_chip_out(PIN_I2S_OUT, &shared(ns4168::new(Src::Left))).with_audio_chip_in(PIN_MIC, &shared(spm1423::new(false)))
        .ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("atom-echo"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
