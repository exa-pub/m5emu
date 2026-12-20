//! RaspiAudio Muse Luxe: a battery speaker built around an ESP32-WROVER (4 MB flash, 8 MB PSRAM)
//! with an ES8388 codec on I2S driving a stereo amplifier and taking the microphone, an IP5306
//! power bank chip on I2C, a WS2812 light, and the Play, Volume + and Volume - keys.
//!
//! | GPIO | wired to                     | GPIO | wired to                           |
//! | ---- | ---------------------------- | ---- | ---------------------------------- |
//! | 18, 23 | I2C SDA, SCL (ES8388 0x10, IP5306 0x75) | 0, 5, 25 | I2S MCLK, BCLK, LRCK |
//! | 26   | I2S data to the ES8388       | 35   | I2S data from the ES8388           |
//! | 21   | amplifier mute (low = muted) | 22   | WS2812                             |
//! | 12   | Play key (low = pressed)     | 19, 32 | Volume +, Volume - keys          |
//! | 33   | battery voltage (ADC)        |      |                                    |
//!
//! Pins from RaspiAudio's ESPHome configuration `luxe.yaml` (github.com/RASPIAUDIO/esphomeLuxe):
//! its `dac_mute` output on GPIO 21 is inverted and turned off at boot, so the pin high lets the
//! amplifier play. No schematic is published.
//!
//! Guesses (in the README's discrepancies): the amplifier follows the ES8388's OUT1 (LOUT1 /
//! ROUT1; its part is not named); the IP5306 is the I2C variant the firmware reads; the
//! microphone is on the codec's first input pair; the headphone jack's insertion detect, the
//! microSD slot and the battery ADC are not modelled.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Wiring};
use chips::audio::es8388::{Es8388, Output};
use chips::power::ip5306::Ip5306;
use std::sync::OnceLock;

pub const PIN_PLAY: u8 = 12;
pub const PIN_I2C_SDA: u8 = 18;
pub const PIN_VOL_UP: u8 = 19;
pub const PIN_AMP: u8 = 21;
pub const PIN_LED: u8 = 22;
pub const PIN_I2C_SCL: u8 = 23;
pub const PIN_I2S_OUT: u8 = 26;
pub const PIN_VOL_DOWN: u8 = 32;
pub const PIN_I2S_IN: u8 = 35;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct LuxeWiring;
impl Wiring for LuxeWiring {
    /// The IP5306 supplies the board (the board kit asks it); GPIO 21 high unmutes the amplifier.
    fn rails(&self, lines: &Lines) -> Rails {
        let amp = lines.driven(PIN_AMP) == Some(true);
        Rails { audio_out_power: amp, outputs: vec![("speaker", amp as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_AMP }
    fn load_ma(&self, r: &Rails) -> f64 { 120.0 + if r.audio_out_power { 150.0 } else { 0.0 } }
}

pub fn board() -> Board {
    let (codec, pmic) = (shared(Es8388::new(Output::Out1)), shared(Ip5306::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x10, &codec).chip(0x75, &pmic);
    Board::new(family().device("muse-luxe"), LuxeWiring)
        .with_pmic(&pmic)
        .with_key("play", PIN_PLAY).with_key("vol+", PIN_VOL_UP).with_key("vol-", PIN_VOL_DOWN)
        .with_strip("led", PIN_LED, 1)
        .with_audio_chip_out(PIN_I2S_OUT, &codec).with_audio_chip_in(PIN_I2S_IN, &codec)
        .with_i2c(i2c).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("muse-luxe"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }

    #[test]
    fn gpio21_high_unmutes_the_amplifier() {
        let mut lines = Lines::default();
        lines.out_enable = 1 << PIN_AMP;
        assert!(!LuxeWiring.rails(&lines).audio_out_power);
        lines.out_level = 1 << PIN_AMP;
        assert!(LuxeWiring.rails(&lines).audio_out_power);
    }
}
