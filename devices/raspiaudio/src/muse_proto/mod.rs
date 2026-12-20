//! RaspiAudio Muse Proto: a prototyping board around an ESP32-WROVER with a MAX98357A amplifier
//! and an I2S MEMS microphone on one I2S port, a WS2812, a button, a microSD slot (SPI) and an
//! 18650 holder.
//!
//! | GPIO | wired to                          | GPIO | wired to                     |
//! | ---- | --------------------------------- | ---- | ---------------------------- |
//! | 5, 25 | I2S BCLK, LRCK                   | 26   | I2S data to the MAX98357A    |
//! | 35   | I2S data from the microphone      | 21   | amplifier mute (low = muted) |
//! | 22   | WS2812                            | 0    | button (low = pressed)       |
//! | 33   | battery voltage (ADC)             | 34   | microSD card detect          |
//!
//! Pins from RaspiAudio's ESPHome configuration `proto_microWW.yaml`
//! (github.com/RASPIAUDIO/esphomeProto): its `dac_mute` output on GPIO 21 is inverted, the
//! microphone is read in the right slot.
//!
//! Guesses (in the README's discrepancies): the microphone's part (taken as a generic I2S MEMS
//! microphone with L/R tied high); the MAX98357A playing the mix of both slots; 8 MB of PSRAM
//! (the WROVER variant is not stated); the microSD slot (its SPI pins are not in the
//! configuration) and the battery ADC are not modelled.
use board_kit::{shared, Board, Device, Family, Lines, Rails, Wiring};
use chips::audio::i2s_mic::{I2sMic, Variant as MicVariant};
use chips::audio::{max98357a, Src};
use std::sync::OnceLock;

pub const PIN_BUTTON: u8 = 0;
pub const PIN_AMP: u8 = 21;
pub const PIN_LED: u8 = 22;
pub const PIN_I2S_OUT: u8 = 26;
pub const PIN_I2S_IN: u8 = 35;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct ProtoWiring;
impl Wiring for ProtoWiring {
    /// USB or the 18650 supplies the board; GPIO 21 high lets the amplifier play.
    fn rails(&self, lines: &Lines) -> Rails {
        let amp = lines.driven(PIN_AMP) == Some(true);
        Rails { audio_out_power: amp, outputs: vec![("speaker", amp as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_AMP }
    fn load_ma(&self, r: &Rails) -> f64 { 90.0 + if r.audio_out_power { 120.0 } else { 0.0 } }
}

pub fn board() -> Board {
    Board::new(family().device("muse-proto"), ProtoWiring)
        .with_key("button", PIN_BUTTON).with_strip("led", PIN_LED, 1)
        .with_audio_chip_out(PIN_I2S_OUT, &shared(max98357a::new(Src::Mix)))
        .with_audio_chip_in(PIN_I2S_IN, &shared(I2sMic::new(MicVariant::Generic, true)))
        .ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("muse-proto"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }

    #[test]
    fn gpio21_high_unmutes_the_amplifier() {
        let mut lines = Lines::default();
        lines.out_enable = 1 << PIN_AMP;
        assert!(!ProtoWiring.rails(&lines).audio_out_power);
        lines.out_level = 1 << PIN_AMP;
        assert!(ProtoWiring.rails(&lines).audio_out_power);
    }
}
