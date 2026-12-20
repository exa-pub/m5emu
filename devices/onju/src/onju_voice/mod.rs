//! Onju Voice, a drop-in PCB for the Google Nest Mini (2nd gen): an ESP32-S3R8 (16 MB flash), a
//! MAX98357A amplifier and two SPH0645LM4H-B microphones on one I2S bus, six SK6812 LEDs, the
//! Nest Mini's three touch pads (the S3's touch sensor) and its mute slide switch.
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 18, 13 | I2S BCLK, LRCK (shared)     | 12   | I2S data to the MAX98357A           |
//! | 17   | I2S data from both microphones | 21  | MAX98357A SD_MODE (high = playing)  |
//! | 11   | SK6812 × 6                    | 38   | mute switch (high = muted)          |
//! | 2, 3, 4 | touch pads: volume up, centre, volume down | 0 | BOOT                       |
//!
//! Pins from the schematic (justLV's `onju-voice/images/Schematic.pdf`) and tetele's ESPHome
//! configuration (`esphome/onju-voice.yaml`: the shared I2S bus, `mute_pin` GPIO 21 inverted, the
//! microphone on GPIO 17 in standard I2S, six SK6812 in GRB order; the switch's binary sensor, with a
//! pull-up and not inverted, is on — "Disable wake word" — while GPIO 38 is high).
//!
//! Not modelled: the touch pads (m5emu's ESP32-S3 has no touch sensor). Guesses (in the README's
//! discrepancies): the mute slide switch pulls GPIO 38 low in its microphone-on position and lets
//! it rise in the muted one (what the configuration's reading of it implies; the page's `mute` key
//! flips it, starting unmuted); the second microphone (SELECT high) hears what the first does; the
//! gain of the MAX98357A is not looked at.
use board_kit::{shared, Board, Device, Family, Lines, Rails, Shared, Wiring};
use chips::audio::i2s_amp::{I2sAmp, Variant as AmpVariant};
use chips::audio::i2s_mic::{I2sMic, Variant as MicVariant};
use chips::audio::Src;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_LEDS: u8 = 11;
pub const PIN_SPK_DATA: u8 = 12;
pub const PIN_MIC_DATA: u8 = 17;
pub const PIN_AMP_SD: u8 = 21;
pub const PIN_MUTE: u8 = 38;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct OnjuWiring { amp: Shared<I2sAmp>, muted: bool }
impl Wiring for OnjuWiring {
    /// The mute slide switch: each press of the page's key moves it.
    fn key(&mut self, id: &str, down: bool) -> bool {
        if id != "mute" { return false; }
        if down { self.muted = !self.muted; }
        true
    }
    fn inputs(&self, _: &Rails, _: Option<&chips::display::PanelSpec>) -> Vec<(u8, bool)> { if self.muted { vec![] } else { vec![(PIN_MUTE, false)] } }
    /// GPIO 21 is the amplifier's SD_MODE: low shuts it down.
    fn rails(&self, lines: &Lines) -> Rails {
        let on = lines.driven(PIN_AMP_SD) == Some(true);
        self.amp.lock().unwrap().set_enable(on);
        Rails { outputs: vec![("speaker", on as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_AMP_SD }
    fn load_ma(&self, _: &Rails) -> f64 { 120.0 }
}

pub fn board() -> Board {
    let amp = shared(I2sAmp::new(AmpVariant::Max98357a, Src::Left));
    Board::new(family().device("onju-voice"), OnjuWiring { amp: amp.clone(), muted: false })
        .with_key("boot", PIN_BOOT).with_strip("leds", PIN_LEDS, 6)
        .with_audio_chip_out(PIN_SPK_DATA, &amp)
        .with_audio_chip_in(PIN_MIC_DATA, &shared(I2sMic::new(MicVariant::Sph0645lm4hB, false)))
        .ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("onju-voice"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
