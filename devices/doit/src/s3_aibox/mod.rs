//! DOIT (四博智联) S3 AIBox: a screenless AI companion box around an ESP32-S3 with a PDM MEMS
//! microphone, an I2S amplifier, a common-anode LED and three keys.
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 40, 41, 42 | microphone (PDM) —, clock, data | 17, 16, 18 | amplifier BCLK, LRCK, data |
//! | 10   | BUTTON3: talk (BOOT_BUTTON)   | 15, 9 | BUTTON1 volume up, BUTTON2 down    |
//! | 45   | LED (common anode: low = lit) | 48   | driven high at start                |
//!
//! Pins and parts from xiaozhi-esp32 `main/boards/doit-s3-aibox/config.h`, its README (a PDM
//! microphone, a common-anode LED, the three keys) and `doit_s3_aibox.cc` (`NoAudioCodecSimplexPdm`
//! with the clock on GPIO 41 and the data on GPIO 42; `GpioLed` inverted on GPIO 45; GPIO 48
//! driven high with its pull-up, its purpose not said).
//!
//! Guesses (in the README's discrepancies): the microphone and the amplifier are unnamed parts; the
//! amplifier plays the left slot, as xiaozhi sends it; what GPIO 48 switches is unknown.
use board_kit::{shared, Board, Device, Family, Lines, Rails, Wiring};
use chips::audio::i2s_amp::{I2sAmp, Variant as AmpVariant};
use chips::audio::pdm_mic::{PdmMic, Variant as MicVariant};
use chips::audio::Src;
use std::sync::OnceLock;

pub const PIN_VOL_DOWN: u8 = 9;
pub const PIN_TALK: u8 = 10;
pub const PIN_VOL_UP: u8 = 15;
pub const PIN_SPK_DATA: u8 = 18;
pub const PIN_MIC_DATA: u8 = 42;
pub const PIN_LED: u8 = 45;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct AiBoxWiring;
impl Wiring for AiBoxWiring {
    /// The LED's cathode is on GPIO 45: lit while the pin is low (its PWM duty inverted).
    fn rails(&self, lines: &Lines) -> Rails { Rails { outputs: vec![("led", 1.0 - lines.average(PIN_LED, 1.0))], ..Rails::default() } }
    fn watched_pins(&self) -> u64 { 1 << PIN_LED }
    fn load_ma(&self, _: &Rails) -> f64 { 80.0 }
}

pub fn board() -> Board {
    Board::new(family().device("doit-s3-aibox"), AiBoxWiring)
        .with_key("talk", PIN_TALK).with_key("vol+", PIN_VOL_UP).with_key("vol-", PIN_VOL_DOWN)
        .with_audio_chip_out(PIN_SPK_DATA, &shared(I2sAmp::new(AmpVariant::Generic, Src::Left)))
        .with_audio_chip_in(PIN_MIC_DATA, &shared(PdmMic::new(MicVariant::Generic, false)))
        .ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("doit-s3-aibox"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }

    #[test]
    fn the_led_is_lit_low() {
        let mut lines = Lines::default();
        lines.out_enable = 1 << PIN_LED;
        assert_eq!(AiBoxWiring.rails(&lines).outputs, vec![("led", 1.0)]);
    }
}
