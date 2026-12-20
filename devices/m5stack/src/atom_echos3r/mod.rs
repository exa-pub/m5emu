//! M5Stack Atom EchoS3R (renamed Atom VoiceS3R): an ESP32-S3-PICO-1-N8R8 (8 MB flash, 8 MB octal
//! PSRAM), an ES8311 codec with an analog MEMS microphone, an NS4150B amplifier and a speaker, a
//! key and an IR LED; no display.
//!
//! Pins from the two schematics (`Sch_M5_AtomS3R_v0.4.1`, `Sch_M5_AtomEchoS3R_Audio_v1.0`) as the
//! README summarises them, equal to xiaozhi's `atom-echos3r/config.h` and M5Unified's
//! `_speaker_enabled_cb_atom_echos3r`: I2C SDA 45, SCL 0 with the ES8311 at 0x18; I2S MCLK 11,
//! BCLK 17, LRCK 3, data out 48 to the ES8311, in 4 from it; the NS4150B's CTRL on GPIO18
//! (high = on); the key on GPIO41 (low = pressed); the IR LED on GPIO47 (an output only).
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, Wiring};
use chips::audio::es8311::{self, Es8311};
use chips::audio::ns4150b::Ns4150b;
use std::sync::OnceLock;

pub const PIN_I2C_SCL: u8 = 0;
pub const PIN_I2S_IN: u8 = 4;
pub const PIN_PA: u8 = 18;
pub const PIN_KEY: u8 = 41;
pub const PIN_I2C_SDA: u8 = 45;
pub const PIN_IR: u8 = 47;
pub const PIN_I2S_OUT: u8 = 48;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct EchoS3rWiring { amp: Shared<Ns4150b> }
impl Wiring for EchoS3rWiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let pa = lines.driven(PIN_PA) == Some(true);
        self.amp.lock().unwrap().set_ctrl(pa);
        Rails { outputs: vec![("speaker", pa as u8 as f64), ("ir", lines.average(PIN_IR, 0.0))], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_PA | 1 << PIN_IR }
}

pub fn board() -> Board {
    let (codec, amp) = (shared(Es8311::new()), shared(Ns4150b::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(es8311::address(false), &codec);
    Board::new(family().device("atom-echos3r"), EchoS3rWiring { amp: amp.clone() })
        .with_key("key", PIN_KEY)
        .with_audio_chip_in(PIN_I2S_IN, &codec).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &amp)
        .with_i2c(i2c).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("atom-echos3r"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
