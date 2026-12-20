//! RaspiAudio MangaCast: an ESP32-WROVER-B (4 MB flash, 8 MB PSRAM) speaker with a 1.3" SH1106 128 ×
//! 64 OLED on I2C, a 32-bit I2S DAC (PCM5102A per a review) and an I2S microphone on one I2S port,
//! a clickable rotary encoder, a WS2812, an IR receiver and optical and line outputs.
//!
//! | GPIO | wired to                         | GPIO | wired to                           |
//! | ---- | -------------------------------- | ---- | ---------------------------------- |
//! | 18, 23 | I2C SDA, SCL (SH1106 0x3C)     | 21   | DAC mute (low = muted)             |
//! | 25, 5 | I2S LRCK, BCLK                  | 26, 35 | I2S data to the DAC, from the microphone (right slot) |
//! | 19, 32 | encoder A, B                   | 0    | the encoder's push (low = pressed) |
//! | 22   | WS2812                           |      |                                    |
//!
//! Pins from RaspiAudio's ESPHome configuration (github.com/RASPIAUDIO/esphomeMangaCast
//! `manga_microWW.yaml` at 1fadc2aa: L100-125 the quad PSRAM, the bus and the SH1106, L130-136 the
//! inverted `dac_mute`, L214-230 the encoder, L258 the key, L278 the LED, L296-321 the I2S port).
//!
//! Guesses (README, known discrepancies): the DAC is a PCM5102A (RaspiAudio says only "32 bit 384
//! kHz DAC"); the microphone's part (a generic I2S microphone in the right slot); the IR receiver
//! and the standby key are not modelled.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Wiring};
use chips::audio::i2s_mic::{I2sMic, Variant as MicVariant};
use chips::display::ssd1306::{Oled, SH1106};
use std::sync::OnceLock;

pub const PIN_KEY: u8 = 0;
pub const PIN_I2C_SDA: u8 = 18;
pub const PIN_ENC_A: u8 = 19;
pub const PIN_DAC_MUTE: u8 = 21;
pub const PIN_LED: u8 = 22;
pub const PIN_I2C_SCL: u8 = 23;
pub const PIN_I2S_OUT: u8 = 26;
pub const PIN_ENC_B: u8 = 32;
pub const PIN_I2S_IN: u8 = 35;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct MangaWiring;
impl Wiring for MangaWiring {
    /// GPIO 21 high unmutes the DAC; an OLED makes its own light.
    fn rails(&self, lines: &Lines) -> Rails {
        let amp = lines.driven(PIN_DAC_MUTE) == Some(true);
        Rails { backlight: 1.0, audio_out_power: amp, outputs: vec![("speaker", amp as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_DAC_MUTE }
    fn load_ma(&self, r: &Rails) -> f64 { 120.0 + if r.audio_out_power { 100.0 } else { 0.0 } }
}

pub fn board() -> Board {
    let oled = shared(Oled::new(SH1106));
    Board::new(family().device("mangacast"), MangaWiring)
        .with_encoder("volume", PIN_ENC_A, PIN_ENC_B).with_key("press", PIN_KEY).with_strip("led", PIN_LED, 1)
        .with_audio_chip_out(PIN_I2S_OUT, &shared(chips::audio::pcm5102a::new()))
        .with_audio_chip_in(PIN_I2S_IN, &shared(I2sMic::new(MicVariant::Generic, true)))
        .with_display(&oled).with_i2c(I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x3c, &oled)).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("mangacast"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
